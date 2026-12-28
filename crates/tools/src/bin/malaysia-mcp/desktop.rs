use std::collections::HashMap;
use std::path::PathBuf;

use config::Privacy;
use ctappearance::desktop_entry::{self, DesktopEntry};
use ctappearance::{language, xdg};
use serde_json::{Value, json};

use crate::INSTRUCTIONS;
use crate::catalog::{Catalog, Provider};

pub const LIST_APPS: &str = "list_apps";
pub const DESCRIBE_DESKTOP: &str = "describe_desktop";
const DEFAULTS_GROUP: &str = "Default Applications";
const COMMON_TYPES: [(&str, &str); 6] = [
    ("folders", "inode/directory"),
    ("web", "x-scheme-handler/https"),
    ("mail", "x-scheme-handler/mailto"),
    ("text", "text/plain"),
    ("pdf", "application/pdf"),
    ("images", "image/png"),
];

pub fn core_tools() -> Vec<Value> {
    let read_only = json!({"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false});
    let no_arguments = json!({"type": "object", "properties": {}});
    vec![
        json!({
            "name": LIST_APPS,
            "title": "List apps",
            "description": "Lists every app installed in Malaysia: its desktop id, name, description, categories and search keywords, the file and link types it is the person's default app for, and, when it offers tools to AI apps, the prefix of its tool names, whether the person allowed it in Settings › Assistant and, when it did not answer, the problem and what to do. Changes nothing.",
            "inputSchema": no_arguments,
            "annotations": read_only,
        }),
        json!({
            "name": DESCRIBE_DESKTOP,
            "title": "Describe the desktop",
            "description": "Explains Malaysia, a Linux desktop modeled on macOS: a glossary of its parts (Haibara, Fushi, Expansion, the Dock, the menu bar, Control Center, Settings, .domain files) and its current state: light or dark appearance, the default apps for folders, the web, mail, text, PDF and images, and which apps offer tools, whether each is allowed and, when one did not answer, the problem and what to do. Call it when tools you expect are missing. Changes nothing.",
            "inputSchema": no_arguments,
            "annotations": read_only,
        }),
    ]
}

pub fn installed() -> Vec<DesktopEntry> {
    desktop_entry::installed(&data_dirs(), &languages(), &current_desktops())
}

pub fn entry(desktop_id: &str) -> Option<DesktopEntry> {
    let found = data_dirs().into_iter().find_map(|dir| {
        let path = dir.join("applications").join(desktop_id);
        let text = std::fs::read_to_string(&path).ok()?;
        Some(DesktopEntry::parse(
            desktop_id.to_owned(),
            path,
            &text,
            &languages(),
        ))
    })??;
    (!found.hidden).then_some(found)
}

fn languages() -> Vec<String> {
    language::requested_languages(None, language::locale_languages)
}

pub fn data_dirs() -> Vec<PathBuf> {
    xdg::data_home()
        .into_iter()
        .chain(xdg::data_dirs())
        .collect()
}

fn current_desktops() -> Vec<String> {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|desktop| !desktop.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn defaults(installed: &[DesktopEntry]) -> HashMap<String, Vec<String>> {
    let lists: Vec<String> = current_desktops()
        .iter()
        .map(|desktop| format!("{}-mimeapps.list", desktop.to_ascii_lowercase()))
        .chain(["mimeapps.list".to_owned()])
        .collect();
    let applications = data_dirs().into_iter().map(|dir| dir.join("applications"));
    let mut chosen: HashMap<String, String> = HashMap::new();
    for dir in xdg::config_home()
        .into_iter()
        .chain(xdg::config_dirs())
        .chain(applications)
    {
        for list in &lists {
            let text = std::fs::read_to_string(dir.join(list)).unwrap_or_default();
            let groups = xdg::key_file(&text);
            let Some(group) = xdg::group(&groups, DEFAULTS_GROUP) else {
                continue;
            };
            for (mime_type, apps) in &group.entries {
                let found = xdg::list(apps, ';')
                    .into_iter()
                    .find(|app| installed.iter().any(|entry| &entry.id == app));
                if let Some(app) = found {
                    chosen.entry(mime_type.clone()).or_insert(app);
                }
            }
        }
    }
    let mut by_app: HashMap<String, Vec<String>> = HashMap::new();
    for (mime_type, app) in chosen {
        by_app.entry(app).or_default().push(mime_type);
    }
    by_app.values_mut().for_each(|types| types.sort());
    by_app
}

pub fn list_apps(catalog: &Catalog, privacy: &Privacy) -> Value {
    let installed = installed();
    let defaults = defaults(&installed);
    let apps: Vec<Value> = installed
        .iter()
        .map(|entry| {
            let app_id = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
            let tools = catalog
                .providers
                .iter()
                .find(|provider| provider.app_id == app_id)
                .map(|provider| offer(catalog, privacy, provider));
            json!({
                "id": app_id,
                "name": entry.name,
                "description": entry.comment,
                "categories": entry.categories,
                "keywords": entry.keywords,
                "default_for": defaults.get(&entry.id).cloned().unwrap_or_default(),
                "tools": tools,
            })
        })
        .collect();
    json!({"apps": apps})
}

fn offer(catalog: &Catalog, privacy: &Privacy, provider: &Provider) -> Value {
    json!({
        "prefix": format!("{}_", provider.prefix),
        "allowed": privacy.agent_app(&provider.app_id).allowed,
        "problem": catalog.problems.get(&provider.app_id),
    })
}

pub fn describe(catalog: &Catalog, privacy: &Privacy) -> Value {
    let installed = installed();
    let defaults = defaults(&installed);
    let default_apps: serde_json::Map<String, Value> = COMMON_TYPES
        .iter()
        .map(|(kind, mime_type)| {
            let app = defaults
                .iter()
                .find(|(_, types)| types.iter().any(|each| each == mime_type))
                .and_then(|(id, _)| installed.iter().find(|entry| &entry.id == id))
                .map(|entry| entry.name.clone());
            ((*kind).to_owned(), app.into())
        })
        .collect();
    let providers: Vec<Value> = catalog
        .providers
        .iter()
        .map(|provider| {
            let mut offer = offer(catalog, privacy, provider);
            offer["app"] = provider.entry.name.as_str().into();
            offer
        })
        .collect();
    let appearance = match config::appearance().scheme.is_dark() {
        true => "dark",
        false => "light",
    };
    json!({
        "glossary": INSTRUCTIONS,
        "state": {
            "appearance": appearance,
            "default_apps": default_apps,
            "apps_with_tools": providers,
            "installed_apps": installed.len(),
        },
    })
}
