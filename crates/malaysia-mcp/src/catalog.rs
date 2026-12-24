use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use ctappearance::desktop_entry::DesktopEntry;
use ctappearance::icon_theme::{self, Icons};
use ctappearance::xdg;
use malaysia_config::{Privacy, store_agent_app};
use serde_json::{Value, json};
use zbus::blocking::Connection;

use crate::desktop;

pub const INTERFACE: &str = "org.malaysia.Tools1";
pub const PROVIDERS: &str = "malaysia/tool-providers";
const GROUP: &str = "Tool Provider";
const VERSION: &str = "1";
const LONGEST_PREFIX: usize = 9;
const LONGEST_TOOL: usize = 40;
const LONGEST_NAME: usize = 50;
const _: () = assert!(LONGEST_PREFIX + 1 + LONGEST_TOOL <= LONGEST_NAME);
const ICON_PIXELS: u32 = 256;

pub struct Provider {
    pub app_id: String,
    pub prefix: String,
    pub entry: DesktopEntry,
    bus_name: String,
    object_path: String,
}

#[derive(Clone)]
pub struct Route {
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub destructive: bool,
    pub arguments: Vec<String>,
    bus_name: String,
    object_path: String,
    tool: String,
}

#[derive(Default)]
pub struct Catalog {
    pub providers: Vec<Provider>,
    routes: HashMap<String, Route>,
}

struct Offered {
    route: Route,
    name: String,
    tool: Value,
    opens: Vec<String>,
}

impl Catalog {
    pub fn gather(bus: &Connection, privacy: &Privacy) -> (Catalog, Vec<Value>) {
        let installed = desktop::installed();
        let providers = providers();
        record_new(&providers, privacy);
        let mut offered: Vec<Offered> = match privacy.agent_control {
            true => listed_by_allowed(bus, privacy, &providers),
            false => Vec::new(),
        };
        let mut seen: HashSet<String> = [desktop::LIST_APPS, desktop::DESCRIBE_DESKTOP]
            .map(str::to_owned)
            .into();
        offered.retain(|each| seen.insert(each.name.clone()));
        prefer_defaults(&mut offered, &desktop::defaults(&installed));
        let routes = offered
            .iter()
            .map(|each| (each.name.clone(), each.route.clone()))
            .collect();
        let tools = desktop::core_tools()
            .into_iter()
            .chain(offered.into_iter().map(|each| each.tool))
            .collect();
        (Catalog { providers, routes }, tools)
    }

    pub fn route(&self, name: &str) -> Option<Route> {
        self.routes.get(name).cloned()
    }
}

impl Route {
    pub fn permitted(&self, privacy: &Privacy) -> Result<(), String> {
        match privacy.agent_app(&self.app_id).allowed {
            true => Ok(()),
            false => Err(format!(
                "{} is not allowed to be controlled by AI apps. Ask the person to turn it on in Settings › Assistant.",
                self.app_name
            )),
        }
    }

    pub fn call(&self, bus: &Connection, arguments: &Value) -> Result<Value, String> {
        let arguments = match arguments {
            Value::Null => json!({}),
            given => given.clone(),
        };
        let reply: String = bus
            .call_method(
                Some(self.bus_name.as_str()),
                self.object_path.as_str(),
                Some(INTERFACE),
                "CallTool",
                &(&self.tool, arguments.to_string()),
            )
            .and_then(|reply| reply.body().deserialize())
            .map_err(|error| format!("{} did not answer: {error}", self.app_name))?;
        serde_json::from_str(&reply)
            .map_err(|error| format!("{} answered with invalid JSON: {error}", self.app_name))
    }
}

pub fn provider_files() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    desktop::data_dirs()
        .into_iter()
        .flat_map(|dir| {
            let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(PROVIDERS))
                .into_iter()
                .flatten()
                .flatten()
                .map(|file| file.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|extension| extension == "provider")
                })
                .collect();
            files.sort();
            files
        })
        .filter(|path| seen.insert(path.file_name().map(ToOwned::to_owned)))
        .collect()
}

fn providers() -> Vec<Provider> {
    let mut found: Vec<Provider> = Vec::new();
    for path in provider_files() {
        let Some(provider) = provider(&path) else {
            eprintln!(
                "{} is not a version {VERSION} tool provider of an installed app",
                path.display()
            );
            continue;
        };
        let prefix = unique_prefix(&provider.prefix, &found);
        found.push(Provider { prefix, ..provider });
    }
    found
}

fn provider(path: &Path) -> Option<Provider> {
    let app_id = path.file_stem()?.to_str()?.to_owned();
    let text = std::fs::read_to_string(path).ok()?;
    let groups = xdg::key_file(&text);
    let group = xdg::group(&groups, GROUP)?;
    if group.get("Version") != Some(VERSION) {
        return None;
    }
    let entry = desktop::entry(group.get("DesktopId")?)?;
    Some(Provider {
        prefix: Some(short_name(group.get("Prefix").unwrap_or(&app_id)))
            .filter(|prefix| !prefix.is_empty())?,
        bus_name: group.get("BusName")?.to_owned(),
        object_path: group.get("ObjectPath")?.to_owned(),
        app_id,
        entry,
    })
}

fn short_name(app_id: &str) -> String {
    app_id
        .rsplit('.')
        .next()
        .unwrap_or(app_id)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|character| character.to_ascii_lowercase())
        .take(LONGEST_PREFIX)
        .collect()
}

fn unique_prefix(wanted: &str, taken: &[Provider]) -> String {
    let free = |prefix: &str| taken.iter().all(|provider| provider.prefix != prefix);
    let base: String = wanted.chars().take(LONGEST_PREFIX - 1).collect();
    std::iter::once(wanted.to_owned())
        .chain((2..).map(|number| format!("{base}{number}")))
        .find(|prefix| free(prefix))
        .unwrap_or_default()
}

fn valid_tool_name(name: &str) -> bool {
    (1..=LONGEST_TOOL).contains(&name.len())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_-".contains(character))
}

fn destructive(tool: &Value) -> bool {
    let hints = &tool["annotations"];
    hints["readOnlyHint"] != true && hints["destructiveHint"] != false
}

fn listed_by_allowed(bus: &Connection, privacy: &Privacy, providers: &[Provider]) -> Vec<Offered> {
    std::thread::scope(|scope| {
        let asking: Vec<_> = providers
            .iter()
            .filter(|provider| privacy.agent_app(&provider.app_id).allowed)
            .map(|provider| scope.spawn(|| offered(bus, provider)))
            .collect();
        asking
            .into_iter()
            .flat_map(|answer| answer.join().unwrap_or_default())
            .collect()
    })
}

fn offered(bus: &Connection, provider: &Provider) -> Vec<Offered> {
    let listed = bus
        .call_method(
            Some(provider.bus_name.as_str()),
            provider.object_path.as_str(),
            Some(INTERFACE),
            "ListTools",
            &(),
        )
        .and_then(|reply| reply.body().deserialize::<String>());
    let tools = match listed.map(|text| serde_json::from_str::<Vec<Value>>(&text)) {
        Ok(Ok(tools)) => tools,
        Ok(Err(error)) => {
            eprintln!("{} listed invalid JSON: {error}", provider.app_id);
            return Vec::new();
        }
        Err(error) => {
            eprintln!("{} did not list its tools: {error}", provider.app_id);
            return Vec::new();
        }
    };
    tools
        .into_iter()
        .filter_map(|tool| aggregated(provider, tool))
        .collect()
}

fn aggregated(provider: &Provider, mut tool: Value) -> Option<Offered> {
    let own = tool["name"]
        .as_str()
        .filter(|name| valid_tool_name(name))?
        .to_owned();
    let app = &provider.entry.name;
    let name = format!("{}_{}", provider.prefix, own.replace('-', "_"));
    let title = tool["title"].as_str().unwrap_or(&own).to_owned();
    let description = tool["description"].as_str().unwrap_or_default().to_owned();
    tool["name"] = name.clone().into();
    tool["title"] = format!("{app}: {title}").into();
    tool["description"] = format!("[{app}] {description}").into();
    Some(Offered {
        route: Route {
            app_id: provider.app_id.clone(),
            app_name: app.clone(),
            destructive: destructive(&tool),
            arguments: tool["inputSchema"]["properties"]
                .as_object()
                .into_iter()
                .flat_map(|properties| properties.keys().cloned())
                .collect(),
            title,
            bus_name: provider.bus_name.clone(),
            object_path: provider.object_path.clone(),
            tool: own,
        },
        name,
        tool,
        opens: provider.entry.mime_types.clone(),
    })
}

fn prefer_defaults(offered: &mut [Offered], defaults: &HashMap<String, Vec<String>>) {
    let mut alike: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, each) in offered.iter().enumerate() {
        alike.entry(&each.route.tool).or_default().push(index);
    }
    let mut notes: Vec<(usize, String)> = Vec::new();
    for indices in alike.values().filter(|indices| indices.len() > 1) {
        for &preferred in indices {
            let chosen = &offered[preferred];
            let Some(default_types) = defaults.get(&format!("{}.desktop", chosen.route.app_id))
            else {
                continue;
            };
            let opens_a_default = |other: usize| {
                offered[other]
                    .opens
                    .iter()
                    .any(|mime_type| default_types.contains(mime_type))
            };
            let rivals: Vec<usize> = indices
                .iter()
                .copied()
                .filter(|&other| other != preferred && opens_a_default(other))
                .collect();
            let shared: Vec<&str> = default_types
                .iter()
                .filter(|mime_type| {
                    rivals
                        .iter()
                        .any(|&rival| offered[rival].opens.contains(mime_type))
                })
                .map(String::as_str)
                .collect();
            if shared.is_empty() {
                continue;
            }
            let (app, shared) = (&chosen.route.app_name, shared.join(", "));
            notes.push((
                preferred,
                format!(" Preferred: {app} is the person's default app for {shared}."),
            ));
            notes.extend(rivals.into_iter().map(|rival| {
                let note = format!(
                    " {app} does the same with {} and is the person's default app for {shared}; use this one only when the person names {}.",
                    chosen.name, offered[rival].route.app_name
                );
                (rival, note)
            }));
        }
    }
    for (index, note) in notes {
        let description = offered[index].tool["description"]
            .as_str()
            .unwrap_or_default();
        offered[index].tool["description"] = format!("{description}{note}").into();
    }
}

fn record_new(providers: &[Provider], privacy: &Privacy) {
    let mut icons = Icons::new(icon_theme::base_dirs());
    let theme = icon_theme::user_theme();
    for provider in providers {
        let recorded = privacy.agent_apps.get(&provider.app_id);
        if recorded.is_some_and(|app| app.comment == provider.entry.comment) {
            continue;
        }
        let icon = provider
            .entry
            .icon
            .as_deref()
            .and_then(|name| icons.find(&[name], ICON_PIXELS, 1, theme.as_deref()));
        let stored = store_agent_app(&provider.app_id, "name", provider.entry.name.as_str())
            .and_then(|()| match icon {
                Some(icon) => {
                    store_agent_app(&provider.app_id, "icon", icon.to_string_lossy().as_ref())
                }
                None => Ok(()),
            })
            .and_then(|()| match &provider.entry.comment {
                Some(comment) => store_agent_app(&provider.app_id, "comment", comment.as_str()),
                None => Ok(()),
            });
        if let Err(error) = stored {
            eprintln!(
                "{} was not recorded in privacy.domain: {error}",
                provider.app_id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(prefix: &str) -> Provider {
        Provider {
            app_id: String::new(),
            prefix: prefix.to_owned(),
            entry: DesktopEntry::default(),
            bus_name: String::new(),
            object_path: String::new(),
        }
    }

    #[test]
    fn a_tool_name_fits_gemini_clis_budget_with_a_short_unique_app_prefix() {
        assert_eq!(short_name("org.malaysia.Haibara"), "haibara");
        assert_eq!(short_name("org.example.Very-Long_Name"), "verylongn");
        let taken = [provider("fushi"), provider("fushi2")];
        assert_eq!(unique_prefix("fushi", &taken), "fushi3");
        assert_eq!(
            unique_prefix("verylongn", &[provider("verylongn")]),
            "verylong2"
        );
        assert!(valid_tool_name(&"a".repeat(LONGEST_TOOL)));
        assert!(!valid_tool_name(&"a".repeat(LONGEST_TOOL + 1)));
        assert!(!valid_tool_name("move.to.trash"));
    }

    fn offered(app: &str, opens: &[&str]) -> Offered {
        Offered {
            route: Route {
                app_id: format!("org.lab.{app}"),
                app_name: app.to_owned(),
                title: String::new(),
                destructive: false,
                arguments: Vec::new(),
                bus_name: String::new(),
                object_path: String::new(),
                tool: "search".to_owned(),
            },
            name: format!("{}_search", app.to_lowercase()),
            tool: json!({"description": app}),
            opens: opens.iter().map(|each| (*each).to_owned()).collect(),
        }
    }

    #[test]
    fn of_two_apps_that_open_a_type_the_default_one_is_preferred_and_others_are_left_alone() {
        let mut tools = [
            offered("Files", &["inode/directory"]),
            offered("Finder", &["inode/directory"]),
            offered("Search", &[]),
        ];
        let defaults = HashMap::from([(
            "org.lab.Finder.desktop".to_owned(),
            vec!["inode/directory".to_owned()],
        )]);
        prefer_defaults(&mut tools, &defaults);
        let description = |index: usize| {
            tools[index].tool["description"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert!(
            description(1)
                .contains("Preferred: Finder is the person's default app for inode/directory.")
        );
        assert!(description(0).contains("use this one only when the person names Files"));
        assert_eq!(description(2), "Search");
    }

    #[test]
    fn a_tool_asks_first_unless_it_says_it_only_reads_or_never_destroys() {
        assert!(destructive(&json!({})));
        assert!(destructive(
            &json!({"annotations": {"destructiveHint": true}})
        ));
        assert!(!destructive(
            &json!({"annotations": {"readOnlyHint": true}})
        ));
        assert!(!destructive(
            &json!({"annotations": {"destructiveHint": false}})
        ));
    }
}
