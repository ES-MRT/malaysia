use std::path::PathBuf;
use std::process::{Command, Stdio};

use bk::app::use_watched;
use bk::pasteboard::Pasteboard;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{AgentApp, Privacy, domain_path, store_agent_app};

use crate::controls::{BLUE, GRAY, INDIGO, app_icon, embedded, keep, pane_form, saved, use_synced};
use crate::localize::tr;
use crate::notifications::Toggle;

const SERVER: &str = "malaysia-mcp";
const HAIBARA: &str = "org.malaysia.Haibara";
const APP_CONTROL: &str = "malaysia-accessibility";
const OPENCODE: &str = "\"mcp\": {\n  \"servers\": {\n    \"malaysia\": { \"type\": \"local\", \"command\": [\"malaysia-mcp\"] }\n  }\n}";
const MCP_SERVERS: &str = "\"mcpServers\": {\n  \"malaysia\": { \"command\": \"malaysia-mcp\" }\n}";

enum Connect {
    Commands {
        add: &'static [&'static str],
        remove: &'static [&'static str],
    },
    Paste(&'static str),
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
        connect: Connect::Paste(OPENCODE),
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
}

#[derive(PartialEq)]
struct Assistant;

impl Component for Assistant {
    fn render(&self) -> impl IntoElement {
        let stored = use_watched(
            || vec![domain_path("privacy")],
            || {
                let privacy = Privacy::load();
                let input_on = privacy
                    .input_control_apps
                    .iter()
                    .any(|app| app == APP_CONTROL);
                (privacy.agent_control, privacy.agent_apps, input_on)
            },
        );
        let (control_on, agent_apps, input_on) = stored.read().clone();
        let allowed = use_synced(control_on, |on| keep("privacy", "agent-control", on));
        let input_allowed = use_synced(input_on, |on| {
            keep(
                "privacy",
                "input-control-apps",
                Vec::from_iter(on.then_some(APP_CONTROL)),
            )
        });
        let server = use_hook(|| installed(SERVER).is_some());
        let running = use_hook(haibara_running);
        let found = use_state(scan);
        let failed = use_state(|| None::<usize>);
        let mut copied = use_state(|| None::<usize>);
        let control = Section::new()
            .row(
                Row::new(tr!("agent-control"))
                    .detail(tr!("agent-control-detail"))
                    .control(Switch::new(tr!("agent-control"), allowed).size(ControlSize::Mini)),
            )
            .row(
                Row::new(tr!("input-control"))
                    .detail(tr!("input-control-detail"))
                    .control(
                        Switch::new(tr!("input-control"), input_allowed).size(ControlSize::Mini),
                    ),
            );
        let controlled = match agent_apps.is_empty() {
            true => Section::titled(tr!("agent-apps")).row(Row::new(tr!("no-agent-apps"))),
            false => agent_apps.into_iter().fold(
                Section::titled(tr!("agent-apps")),
                |section, (app_id, app)| agent_app_rows(section, app_id, app),
            ),
        };
        let requirements = Section::titled(tr!("requirements"))
            .row(state_row(
                tr!("mcp-server"),
                server,
                tr!("installed"),
                tr!("not-found"),
            ))
            .row(state_row(
                tr!("haibara"),
                running,
                tr!("running"),
                tr!("not-running"),
            ));
        let listed = found.read().clone();
        let apps = match listed.is_empty() {
            true => Section::titled(tr!("ai-apps")).row(Row::new(tr!("no-ai-apps"))),
            false => listed
                .into_iter()
                .fold(Section::titled(tr!("ai-apps")), |section, app| {
                    let tool = &TOOLS[app.tool];
                    let detail = match (*failed.read(), *copied.read()) {
                        (Some(index), _) if index == app.tool => tr!("ai-app-failed"),
                        (_, Some(index)) if index == app.tool => tr!("copied"),
                        _ if app.connected => tr!("connected-short"),
                        _ => tr!("ai-app-not-connected"),
                    };
                    let button = match &tool.connect {
                        Connect::Commands { add, remove } => {
                            let (label, args) = match app.connected {
                                true => (tr!("ai-app-remove"), *remove),
                                false => (tr!("connect"), *add),
                            };
                            let program = app.program.clone();
                            Button::new(label).on_press(move |_| {
                                run(program.clone(), args, app.tool, found, failed)
                            })
                        }
                        Connect::Paste(text) => {
                            Button::new(tr!("copy-configuration")).on_press(move |_| {
                                if Pasteboard::general().copy(&text.to_string()) {
                                    copied.set(Some(app.tool));
                                }
                            })
                        }
                    };
                    section.row(Row::new(tool.name).detail(detail).control(button))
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
                .section(control)
                .section(controlled)
                .section(requirements)
                .section(apps)
                .section(other),
        )
    }
}

const OWN_TOOL_SYMBOLS: [(&str, Symbol, Rgba); 3] = [
    ("org.malaysia.Accessibility", Symbol::Accessibility, BLUE),
    ("org.malaysia.Shell", Symbol::DesktopComputer, INDIGO),
    ("org.malaysia.System", Symbol::Gear, GRAY),
];

fn agent_app_rows(section: Section, app_id: String, app: AgentApp) -> Section {
    let app_row = Row::new(app.name.clone())
        .detail(
            app.comment
                .clone()
                .unwrap_or_else(|| tr!("agent-app-detail").into()),
        )
        .control(agent_toggle(
            &app_id,
            "allowed",
            app.allowed,
            tr!("agent-app-allow", app = app.name.clone()),
        ));
    let app_row = match &app.icon {
        Some(icon) => app_row.icon(app_icon(icon)),
        None => {
            let (glyph, tint) = OWN_TOOL_SYMBOLS
                .iter()
                .find(|(id, _, _)| *id == app_id)
                .map_or((Symbol::SquareGrid, GRAY), |&(_, glyph, tint)| {
                    (glyph, tint)
                });
            app_row.symbol(glyph, tint)
        }
    };
    let section = section.row(app_row);
    match app.allowed {
        true => section.row(Row::new(tr!("agent-app-ask")).control(agent_toggle(
            &app_id,
            "always-allow",
            app.always_allow,
            tr!("agent-app-ask-for", app = app.name.clone()),
        ))),
        false => section,
    }
}

fn agent_toggle(app_id: &str, key: &'static str, stored: bool, label: String) -> Toggle {
    let app_id = app_id.to_owned();
    let inverted = key == "always-allow";
    Toggle {
        label: label.into(),
        on: stored != inverted,
        checkbox: false,
        on_change: Callback::new(move |on: bool| {
            saved(key, store_agent_app(&app_id, key, on != inverted))
        }),
    }
}

fn state_row(title: &'static str, ready: bool, yes: &'static str, no: &'static str) -> Row {
    match ready {
        true => Row::new(title).detail(yes).status(SystemColor::Green),
        false => Row::new(title).detail(no).status(SystemColor::Red),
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
                std::fs::read_to_string(home.join(file)).is_ok_and(|text| text.contains(SERVER))
            });
            Some(Found {
                tool,
                program,
                connected,
            })
        })
        .collect()
}

fn haibara_running() -> bool {
    zbus::blocking::Connection::session()
        .and_then(|bus| {
            bus.call_method(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                Some("org.freedesktop.DBus"),
                "NameHasOwner",
                &HAIBARA,
            )?
            .body()
            .deserialize::<bool>()
        })
        .unwrap_or(false)
}

fn run(
    program: PathBuf,
    args: &'static [&'static str],
    tool: usize,
    mut found: State<Vec<Found>>,
    mut failed: State<Option<usize>>,
) {
    let (sender, finished) = futures_channel::oneshot::channel();
    std::thread::spawn(move || {
        let output = Command::new(&program)
            .args(args)
            .stdin(Stdio::null())
            .output();
        let succeeded = match output {
            Ok(output) if output.status.success() => true,
            Ok(output) => {
                eprintln!(
                    "{} {args:?} failed: {}",
                    program.display(),
                    String::from_utf8_lossy(&output.stderr)
                );
                false
            }
            Err(error) => {
                eprintln!("{} did not start: {error}", program.display());
                false
            }
        };
        let _ = sender.send(succeeded);
    });
    spawn_in_window(async move {
        let succeeded = finished.await.unwrap_or(false);
        failed.set((!succeeded).then_some(tool));
        found.set(scan());
    });
}
