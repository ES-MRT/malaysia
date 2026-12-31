use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use bk::app::use_watched;
use bk::pasteboard::Pasteboard;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use config::{AgentApp, Privacy, domain_path, store_agent_app};
use futures_channel::mpsc::UnboundedSender;
use serde_json::{Value, json};
use services::bus::{Feed, Presence, presence, session, use_live};

use crate::controls::{BLUE, GRAY, INDIGO, app_icon, embedded, keep, pane_form, saved, use_synced};
use crate::localize::tr;
use crate::notifications::Toggle;

const SERVER: &str = "malaysia-mcp";
const HAIBARA: &str = "org.malaysia.Haibara";
const APP_CONTROL: &str = "malaysia-accessibility";
const APPS_PAGE: &str = "assistant-apps";
const AI_APPS_PAGE: &str = "assistant-ai-apps";
const PRIVATE: u32 = 0o600;
const MCP_SERVERS: &str = "\"mcpServers\": {\n  \"malaysia\": { \"command\": \"malaysia-mcp\" }\n}";

enum Connect {
    Commands {
        add: &'static [&'static str],
        remove: &'static [&'static str],
    },
    OpencodeFile,
}

struct Tool {
    name: &'static str,
    program: &'static str,
    config: &'static [&'static str],
    connect: Connect,
}

const TOOLS: [Tool; 4] = [
    Tool {
        name: "Claude Code",
        program: "claude",
        config: &[".claude.json"],
        connect: Connect::Commands {
            add: &["mcp", "add", "--scope", "user", "malaysia", "--", SERVER],
            remove: &["mcp", "remove", "malaysia"],
        },
    },
    Tool {
        name: "Gemini CLI",
        program: "gemini",
        config: &[".gemini/settings.json"],
        connect: Connect::Commands {
            add: &["mcp", "add", "--scope", "user", "malaysia", SERVER],
            remove: &["mcp", "remove", "--scope", "user", "malaysia"],
        },
    },
    Tool {
        name: "Codex",
        program: "codex",
        config: &[".codex/config.toml"],
        connect: Connect::Commands {
            add: &["mcp", "add", "malaysia", "--", SERVER],
            remove: &["mcp", "remove", "malaysia"],
        },
    },
    Tool {
        name: "opencode",
        program: "opencode",
        config: &[
            ".config/opencode/opencode.json",
            ".config/opencode/opencode.jsonc",
        ],
        connect: Connect::OpencodeFile,
    },
];

#[derive(Clone, PartialEq)]
struct Found {
    tool: usize,
    program: PathBuf,
    connected: bool,
}

pub fn pane() -> Pane {
    Pane::new(
        "assistant",
        tr!("assistant"),
        Symbol::Robot,
        INDIGO,
        pane_form(Assistant),
    )
    .topic(tr!("agent-ask"))
    .topic(tr!("input-control"))
    .page(Pane::new(
        APPS_PAGE,
        tr!("agent-apps"),
        Symbol::Robot,
        INDIGO,
        pane_form(AgentApps),
    ))
    .page(Pane::new(
        AI_APPS_PAGE,
        tr!("ai-apps"),
        Symbol::Robot,
        INDIGO,
        pane_form(AiApps),
    ))
}

fn use_privacy() -> (bool, bool, BTreeMap<String, AgentApp>, bool) {
    let stored = use_watched(
        || vec![domain_path("privacy")],
        || {
            let privacy = Privacy::load();
            let input_on = privacy
                .input_control_apps
                .iter()
                .any(|app| app == APP_CONTROL);
            (
                privacy.agent_control,
                !privacy.agent_changes_without_asking,
                privacy.agent_apps,
                input_on,
            )
        },
    );
    stored.read().clone()
}

#[derive(PartialEq)]
struct Assistant;

impl Component for Assistant {
    fn render(&self) -> impl IntoElement {
        let (control_on, ask_on, agent_apps, input_on) = use_privacy();
        let allowed = use_synced(control_on, |on| keep("privacy", "agent-control", on));
        let asking = use_synced(ask_on, |on| {
            keep("privacy", "agent-changes-without-asking", !on)
        });
        let input_allowed = use_synced(input_on, |on| {
            keep(
                "privacy",
                "input-control-apps",
                Vec::from_iter(on.then_some(APP_CONTROL)),
            )
        });
        let server = use_hook(|| installed(SERVER).is_some());
        let haibara = use_live::<Haibara>();
        use_hook(move || haibara.start(follow_haibara));
        let reachable = *haibara.feed.read() != Feed::Ready(Haibara(Presence::Missing));
        let found = use_state(scan);
        let failed = use_state(Vec::<usize>::new);
        let mut confirming = use_state(|| false);
        let mut connecting = use_state(|| false);
        use_side_effect(move || {
            if !*connecting.read() {
                return;
            }
            connecting.set(false);
            let mut waiting = found.peek().clone();
            waiting.retain(|app| !app.connected);
            connect_in_background(waiting, true, found, failed);
        });
        let intro = Section::new().row(
            Row::new(tr!("assistant"))
                .detail(tr!("assistant-description"))
                .symbol(Symbol::Robot, INDIGO),
        );
        let missing = [
            (!server).then(|| Row::value(tr!("mcp-server"), tr!("not-found"))),
            (!reachable).then(|| Row::value(tr!("haibara"), tr!("not-running"))),
        ]
        .into_iter()
        .flatten()
        .fold(Section::new(), |section, row| {
            section.row(row.status(SystemColor::Orange))
        });
        let allowed_apps = agent_apps.values().filter(|app| app.allowed).count();
        let connected = found.read().iter().filter(|app| app.connected).count();
        let form = match server && reachable {
            true => Form::new().section(intro),
            false => Form::new().section(intro).section(missing),
        };
        let form = match control_on {
            false => form.section(
                Section::new()
                    .row(Row::button(tr!("assistant-turn-on"), move |_| {
                        confirming.set(true)
                    }))
                    .footer(tr!("assistant-off-footer")),
            ),
            true => form
                .section(Section::new().row(Row::toggle(tr!("assistant"), allowed)))
                .section(
                    Section::new()
                        .row(Row::toggle(tr!("agent-ask"), asking))
                        .row(
                            Row::toggle(tr!("input-control"), input_allowed)
                                .detail(tr!("input-control-detail")),
                        )
                        .footer(tr!("assistant-footer")),
                )
                .section(
                    Section::new()
                        .row(
                            Row::page(tr!("agent-apps"), APPS_PAGE)
                                .detail(tr!("allowed-count", count = allowed_apps)),
                        )
                        .row(
                            Row::page(tr!("ai-apps"), AI_APPS_PAGE)
                                .detail(tr!("connected-count", count = connected)),
                        ),
                ),
        };
        rect()
            .width(Size::fill())
            .child(embedded(form))
            .alert(confirming, move || {
                Alert::new(
                    tr!("assistant-turn-on-question"),
                    tr!("assistant-turn-on-detail"),
                )
                .confirm(tr!("assistant-confirm"), move |_| {
                    connecting.set(keep("privacy", "agent-control", true).is_ok());
                    confirming.set(false);
                })
            })
    }
}

#[derive(PartialEq)]
struct AgentApps;

impl Component for AgentApps {
    fn render(&self) -> impl IntoElement {
        let (_, _, agent_apps, _) = use_privacy();
        let section = match agent_apps.is_empty() {
            true => Section::new().row(Row::new(tr!("no-agent-apps"))),
            false => agent_apps
                .into_iter()
                .fold(Section::new(), |section, (app_id, app)| {
                    section.row(agent_app_row(app_id, app))
                }),
        };
        embedded(Form::new().section(section.footer(tr!("agent-apps-footer"))))
    }
}

#[derive(PartialEq)]
struct AiApps;

impl Component for AiApps {
    fn render(&self) -> impl IntoElement {
        let found = use_state(scan);
        let failed = use_state(Vec::<usize>::new);
        let listed = found.read().clone();
        let apps = match listed.is_empty() {
            true => Section::new().row(Row::new(tr!("no-ai-apps"))),
            false => listed.into_iter().fold(Section::new(), |section, app| {
                let detail = match (failed.read().contains(&app.tool), app.connected) {
                    (true, _) => tr!("ai-app-failed"),
                    (false, true) => tr!("connected-short"),
                    (false, false) => tr!("ai-app-not-connected"),
                };
                let name = TOOLS[app.tool].name;
                let on = app.connected;
                section.row(Row::new(name).detail(detail).control(Toggle {
                    label: name.into(),
                    on,
                    switch: Some(ControlSize::Mini),
                    on_change: Callback::new(move |wanted: bool| {
                        connect_in_background(vec![app.clone()], wanted, found, failed);
                        Ok(())
                    }),
                }))
            }),
        };
        let other = Section::new().row(
            Row::new(tr!("other-ai-app"))
                .detail(tr!("other-ai-app-detail"))
                .control(Button::new(tr!("copy-configuration")).on_press(move |_| {
                    Pasteboard::general().copy(&MCP_SERVERS.to_string());
                })),
        );
        embedded(
            Form::new()
                .section(apps.footer(tr!("ai-apps-footer")))
                .section(other),
        )
    }
}

const OWN_TOOL_SYMBOLS: [(&str, Symbol, Rgba); 3] = [
    ("org.malaysia.Accessibility", Symbol::Accessibility, BLUE),
    ("org.malaysia.Shell", Symbol::DesktopComputer, INDIGO),
    ("org.malaysia.System", Symbol::Gear, GRAY),
];

fn agent_app_row(app_id: String, app: AgentApp) -> Row {
    let row = Row::new(app.name.clone())
        .detail(
            app.comment
                .clone()
                .unwrap_or_else(|| tr!("agent-app-detail").into()),
        )
        .control(agent_toggle(
            &app_id,
            app.allowed,
            tr!("agent-app-allow", app = app.name.clone()),
        ));
    match &app.icon {
        Some(icon) => row.icon(app_icon(icon)),
        None => {
            let (glyph, tint) = OWN_TOOL_SYMBOLS
                .iter()
                .find(|(id, _, _)| *id == app_id)
                .map_or((Symbol::SquareGrid, GRAY), |&(_, glyph, tint)| {
                    (glyph, tint)
                });
            row.symbol(glyph, tint)
        }
    }
}

fn agent_toggle(app_id: &str, stored: bool, label: String) -> Toggle {
    let app_id = app_id.to_owned();
    Toggle {
        label: label.into(),
        on: stored,
        switch: Some(ControlSize::Mini),
        on_change: Callback::new(move |on: bool| {
            saved("allowed", store_agent_app(&app_id, "allowed", on))
        }),
    }
}

fn installed(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|folder| folder.join(program))
        .find(|path| path.is_file())
}

fn scan() -> Vec<Found> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    TOOLS
        .iter()
        .enumerate()
        .filter_map(|(tool, known)| {
            let program = installed(known.program)?;
            let connected = known.config.iter().any(|file| {
                std::fs::read_to_string(home.join(file)).is_ok_and(|text| lists_malaysia(&text))
            });
            Some(Found {
                tool,
                program,
                connected,
            })
        })
        .collect()
}

fn lists_malaysia(config: &str) -> bool {
    if !config.contains(SERVER) {
        return false;
    }
    if let Ok(config) = serde_json::from_str::<Value>(config) {
        let servers = [&config["mcpServers"], &config["mcp"]["servers"]];
        return servers.iter().any(|all| all.to_string().contains(SERVER));
    }
    match config.parse::<toml::Table>() {
        Ok(config) => config
            .get("mcp_servers")
            .is_some_and(|all| all.to_string().contains(SERVER)),
        Err(_) => true,
    }
}

#[derive(PartialEq)]
struct Haibara(Presence);

fn follow_haibara(states: UnboundedSender<Feed<Haibara>>) {
    let tell = |state| states.unbounded_send(Feed::Ready(Haibara(state))).is_ok();
    let followed = session().and_then(|bus| {
        let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
        let changes = dbus.receive_name_owner_changed_with_args(&[(0, HAIBARA)])?;
        tell(presence(&bus, HAIBARA)?);
        for _ in changes {
            if !tell(presence(&bus, HAIBARA)?) {
                break;
            }
        }
        Ok(())
    });
    if followed.is_err() {
        tell(Presence::Missing);
    }
}

fn connect(app: &Found, on: bool) -> bool {
    let outcome = match &TOOLS[app.tool].connect {
        Connect::Commands { add, remove } => Command::new(&app.program)
            .args(if on { *add } else { *remove })
            .stdin(Stdio::null())
            .output()
            .and_then(|output| match output.status.success() {
                true => Ok(()),
                false => Err(io::Error::other(
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                )),
            }),
        Connect::OpencodeFile => edit_opencode(on),
    };
    outcome
        .inspect_err(|error| {
            eprintln!(
                "{} was not {}: {error}",
                TOOLS[app.tool].name,
                if on { "connected" } else { "disconnected" }
            )
        })
        .is_ok()
}

fn edit_opencode(on: bool) -> io::Result<()> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other("HOME is not set"))?;
    let path = TOOLS[3]
        .config
        .iter()
        .map(|file| home.join(file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| home.join(TOOLS[3].config[0]));
    let path = path.canonicalize().unwrap_or(path);
    let read = match std::fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let config = match &read {
        Some(text) => serde_json::from_str(text)?,
        None => json!({ "$schema": "https://opencode.ai/config.json" }),
    };
    let edited = with_malaysia(config, on)
        .ok_or_else(|| io::Error::other(format!("{} is not a JSON object", path.display())))?;
    if let Some(text) = &read {
        keep_backup(&path, text)?;
    }
    let edited = serde_json::to_string_pretty(&edited)? + "\n";
    ctappearance::replace_file(&path, edited.as_bytes(), PRIVATE)
}

fn keep_backup(path: &Path, text: &str) -> io::Result<()> {
    let backup = path.with_extension("malaysia-backup");
    match backup.exists() {
        true => Ok(()),
        false => ctappearance::replace_file(&backup, text.as_bytes(), PRIVATE),
    }
}

fn with_malaysia(mut config: Value, on: bool) -> Option<Value> {
    let servers = config
        .as_object_mut()?
        .entry("mcp")
        .or_insert_with(|| json!({}))
        .as_object_mut()?
        .entry("servers")
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    match on {
        true => servers.insert(
            "malaysia".into(),
            json!({ "type": "local", "command": [SERVER] }),
        ),
        false => servers.remove("malaysia"),
    };
    Some(config)
}

fn connect_in_background(
    apps: Vec<Found>,
    on: bool,
    mut found: State<Vec<Found>>,
    mut failed: State<Vec<usize>>,
) {
    let (sender, finished) = futures_channel::oneshot::channel();
    std::thread::spawn(move || {
        let failures: Vec<usize> = apps
            .iter()
            .filter(|app| !connect(app, on))
            .map(|app| app.tool)
            .collect();
        let _ = sender.send(failures);
    });
    spawn_in_window(async move {
        let failures = finished.await.unwrap_or_default();
        if failed.try_peek().is_some() {
            failed.set(failures);
            found.set(scan());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_keeps_its_other_settings_when_malaysia_is_added_and_removed() {
        let config =
            json!({ "theme": "dark", "mcp": { "servers": { "other": { "type": "local" } } } });
        let added = with_malaysia(config.clone(), true).unwrap();
        assert_eq!(added["mcp"]["servers"]["malaysia"]["command"][0], SERVER);
        assert_eq!(added["theme"], "dark");
        assert_eq!(with_malaysia(added, false).unwrap(), config);
        assert!(with_malaysia(json!([]), true).is_none());
        assert!(lists_malaysia(
            &with_malaysia(config, true).unwrap().to_string()
        ));
    }

    #[test]
    fn an_app_that_only_mentions_malaysia_is_not_connected() {
        let claude = r#"{ "mcpServers": SERVERS, "history": ["run malaysia-mcp"] }"#;
        let with = |servers| lists_malaysia(&claude.replace("SERVERS", servers));
        assert!(!with("{}"));
        assert!(with(r#"{ "malaysia": { "command": "malaysia-mcp" } }"#));
        assert!(!lists_malaysia("notify = [\"malaysia-mcp\"]"));
        assert!(lists_malaysia(
            "[mcp_servers.malaysia]\ncommand = \"malaysia-mcp\""
        ));
    }
}
