use std::sync::mpsc;
use std::time::{Duration, Instant};

use bk::search::{MetadataItem, MetadataQuery, Update};
use futures_channel::mpsc::UnboundedSender;
use malaysia_config::Haibara;
use malaysia_tools::{Call, Effect, Provider, Tool, answer, text};
use serde_json::{Value, json};

use super::actions::{self, Action};
use super::hits::{self, Hit, Target};
use super::rank::History;
use crate::apps::App as DesktopApp;

const APP_ID: &str = "org.malaysia.Haibara";
const SEARCH: &str = "search";
const KINDS: [&str; 4] = ["apps", "files", "actions", "settings"];
const DEFAULT_LIMIT: u64 = 20;
const MOST_RESULTS: u64 = 100;
const FILE_SEARCH_WAIT: Duration = Duration::from_secs(3);

const TOOLS: &[Tool] = &[
    Tool {
        name: SEARCH,
        title: "Search",
        description: "Searches like Spotlight: installed apps, files and folders indexed by haibarad (by name and by content), Settings panes and actions (toggles such as dark mode, Wi-Fi and Bluetooth, Lock Screen, Sleep, Restart, Shut Down, Log Out, and the actions apps declare), plus a calculator answer when the query is arithmetic. Results are ranked as Haibara ranks them. An empty query lists every app, Settings pane and action of the kinds asked, and no files. Each action and setting has an id for run_action; each file has its absolute path. Kinds the person turned off in the Spotlight settings are never found. Changes nothing; files are searched for at most 3 seconds.",
        properties: r#"{"query": {"type": "string", "description": "Words to look for; every word must match a name or, for files, the content."}, "kinds": {"type": "array", "items": {"type": "string", "enum": ["apps", "files", "actions", "settings"]}, "description": "Only these kinds of results; all when left out."}, "limit": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Most results to return, 20 when left out."}}"#,
        required: &["query"],
        effect: Effect::Reads,
    },
    Tool {
        name: "run_action",
        title: "Run an action",
        description: "Runs one action or opens one Settings pane by the id search gave it, as choosing it in Haibara does: it toggles dark mode, Wi-Fi or Bluetooth, opens a pane of Settings, runs an app's declared action, locks the screen or puts the computer to sleep. Restart, Shut Down and Log Out do not happen at once: they show the person a 60-second alert, which they can cancel. Malaysia asks the person before each run unless they chose Always Allow for Haibara. Returns as soon as the action starts.",
        properties: r#"{"id": {"type": "string", "description": "The id of an action or setting from search."}}"#,
        required: &["id"],
        effect: Effect::Destroys,
    },
];

pub fn provider(performs: UnboundedSender<Action>) -> Provider {
    Provider::new(APP_ID, TOOLS, move |call: Call| {
        let performs = performs.clone();
        std::thread::spawn(move || {
            let privacy = malaysia_config::Privacy::load();
            let result = match call.tool {
                _ if !(privacy.agent_control && privacy.agent_app(APP_ID).allowed) => {
                    Err("The person has not allowed AI apps to use Haibara.".to_owned())
                }
                SEARCH => search(&call.arguments),
                _ => run(&performs, &call.arguments),
            };
            let _ = call.answer.send(answer(result));
        });
    })
}

fn run(performs: &UnboundedSender<Action>, arguments: &Value) -> Result<Value, String> {
    let id = text(arguments, "id")?;
    let action = actions::find(id)
        .ok_or_else(|| format!("There is no action {id}; search for it first."))?;
    performs
        .unbounded_send(action)
        .map_err(|_| "Haibara is closing".to_owned())?;
    Ok(json!({"started": id}))
}

fn search(arguments: &Value) -> Result<Value, String> {
    let text = arguments["query"].as_str().unwrap_or_default().trim();
    let kinds: Vec<&str> = arguments["kinds"]
        .as_array()
        .map(|kinds| kinds.iter().filter_map(Value::as_str).collect())
        .unwrap_or_else(|| KINDS.to_vec());
    let limit = arguments["limit"]
        .as_u64()
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MOST_RESULTS) as usize;
    let apps = DesktopApp::installed();
    let settings = Haibara::load();
    let hits = match text.is_empty() {
        true => apps
            .iter()
            .map(|app| Hit {
                title: app.name.clone(),
                subtitle: String::new(),
                target: Target::App(Box::new(app.clone())),
            })
            .chain(actions::all(&apps))
            .filter(|hit| hit.target.wanted(&settings))
            .collect(),
        false => {
            let files = match kinds.contains(&"files") && (settings.files || settings.folders) {
                true => files(text)?,
                false => Vec::new(),
            };
            let all_actions = actions::all(&apps);
            let history = History::load();
            hits::gather(&apps, &all_actions, &files, text, true, &history, &settings)
        }
    };
    let every_kind = kinds.len() == KINDS.len();
    let results: Vec<Value> = hits
        .iter()
        .filter_map(result)
        .filter(|(kind, _)| kind.map_or(every_kind, |kind| kinds.contains(&kind)))
        .map(|(_, found)| found)
        .take(limit)
        .collect();
    Ok(json!({"results": results}))
}

fn result(hit: &Hit) -> Option<(Option<&'static str>, Value)> {
    let (title, subtitle) = (&hit.title, &hit.subtitle);
    Some(match &hit.target {
        Target::App(app) => (
            Some("apps"),
            json!({"kind": "app", "title": title, "id": app.id}),
        ),
        Target::File { path, folder } => (
            Some("files"),
            json!({"kind": if *folder { "folder" } else { "file" }, "title": title, "subtitle": subtitle, "path": path}),
        ),
        Target::Action(action @ Action::Pane(_)) => (
            Some("settings"),
            json!({"kind": "setting", "title": title, "app": subtitle, "id": actions::id(action)}),
        ),
        Target::Action(action) => (
            Some("actions"),
            json!({"kind": "action", "title": title, "group": subtitle, "id": actions::id(action)}),
        ),
        Target::Answer(answer) => (
            None,
            json!({"kind": "answer", "title": answer, "query": subtitle}),
        ),
        Target::Fushi(_) => return None,
    })
}

fn files(text: &str) -> Result<Vec<MetadataItem>, String> {
    let Some(query) = hits::file_query(text, &[], None) else {
        return Ok(Vec::new());
    };
    let (sender, updates) = mpsc::channel();
    let _running = MetadataQuery::start(&query, move |update| {
        let _ = sender.send(update);
    });
    let deadline = Instant::now() + FILE_SEARCH_WAIT;
    let mut found = Vec::new();
    while let Ok(update) = updates.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        match update {
            Update::Added(items) => found.extend(items),
            Update::Gathered { .. } => break,
            Update::Failed(reason) => {
                return Err(format!("The file index did not answer: {reason}"));
            }
            Update::Changed(_) | Update::Removed(_) => {}
        }
    }
    Ok(found)
}
