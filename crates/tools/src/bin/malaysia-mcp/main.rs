mod activity;
mod catalog;
mod consent;
mod desktop;
mod watch;

use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use config::Privacy;
use serde_json::{Value, json};
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

use catalog::Catalog;

const PROTOCOLS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const INSTRUCTIONS: &str = include_str!("instructions.txt");
const METHOD_TIMEOUT: Duration = Duration::from_secs(60);
const UNNAMED_CLIENT: &str = "An AI app";
const NO_SESSION_BUS: &str = "Malaysia's session bus is not reachable: log in to Malaysia on this computer, then start the AI app as the same person.";
const SESSION_MANAGER: &str = "org.freedesktop.systemd1";
const SESSION_MANAGER_PATH: &str = "/org/freedesktop/systemd1";
const SESSION_MANAGER_INTERFACE: &str = "org.freedesktop.systemd1.Manager";
const SERVER_ERROR: i64 = -32000;

type Failure = (i64, String);

struct Server {
    bus: Connection,
    out: Mutex<io::Stdout>,
    client: OnceLock<String>,
    catalog: Mutex<Catalog>,
    initialized: AtomicBool,
}

impl Server {
    fn send(&self, message: &Value) {
        let mut out = self.out.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(out, "{message}").and_then(|()| out.flush());
    }

    fn tools_changed(&self) {
        if self.initialized.load(Ordering::Relaxed) {
            self.send(&json!({"jsonrpc": "2.0", "method": "notifications/tools/list_changed"}));
        }
    }

    fn catalog(&self) -> MutexGuard<'_, Catalog> {
        self.catalog.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn refresh(&self, privacy: &Privacy) -> Vec<Value> {
        let (catalog, tools) = Catalog::gather(&self.bus, privacy);
        *self.catalog() = catalog;
        tools
    }
}

fn turned_away(reason: &str, error: &zbus::Error) -> ExitCode {
    eprintln!("{}: {reason} ({error})", env!("CARGO_BIN_NAME"));
    let input = io::stdin();
    let asked = (!input.is_terminal())
        .then(|| {
            input.lock().lines().map_while(Result::ok).find_map(|line| {
                serde_json::from_str::<Value>(&line)
                    .ok()?
                    .get("id")
                    .cloned()
            })
        })
        .flatten();
    if let Some(id) = asked {
        println!(
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": SERVER_ERROR, "message": reason}})
        );
    }
    ExitCode::FAILURE
}

fn session_environment(bus: &Connection) -> Vec<String> {
    bus.call_method(
        Some(SESSION_MANAGER),
        SESSION_MANAGER_PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(SESSION_MANAGER_INTERFACE, "Environment"),
    )
    .and_then(|reply| reply.body().deserialize::<OwnedValue>())
    .ok()
    .and_then(|environment| Vec::<String>::try_from(environment).ok())
    .unwrap_or_default()
}

fn lacking(session: &[String], set: impl Fn(&str) -> bool) -> Vec<(&str, &str)> {
    session
        .iter()
        .filter_map(|variable| variable.split_once('='))
        .filter(|(name, _)| !name.is_empty() && !set(name))
        .collect()
}

fn join_session(bus: &Connection) {
    let session = session_environment(bus);
    let lacking = lacking(&session, |name| std::env::var_os(name).is_some());
    let Some(program) = std::env::current_exe().ok().filter(|_| !lacking.is_empty()) else {
        return;
    };
    let error = Command::new(program)
        .args(std::env::args_os().skip(1))
        .envs(lacking)
        .exec();
    eprintln!("the session's environment was not adopted: {error}");
}

fn main() -> ExitCode {
    let connected = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.method_timeout(METHOD_TIMEOUT).build());
    let bus = match connected {
        Ok(bus) => bus,
        Err(error) => return turned_away(NO_SESSION_BUS, &error),
    };
    join_session(&bus);
    if let Err(error) = activity::serve(&bus) {
        eprintln!("the activity indicator is not served: {error}");
    }
    let server = Arc::new(Server {
        bus,
        out: Mutex::new(io::stdout()),
        client: OnceLock::new(),
        catalog: Mutex::new(Catalog::default()),
        initialized: AtomicBool::new(false),
    });
    watch::start(&server);
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = request.get("id").cloned() else {
            if request["method"] == "notifications/initialized" {
                server.initialized.store(true, Ordering::Relaxed);
            }
            continue;
        };
        let threaded = matches!(
            request["method"].as_str(),
            Some("tools/call" | "tools/list")
        );
        let server = Arc::clone(&server);
        let respond = move || {
            let reply = match answer(&server, &request) {
                Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                Err((code, message)) => {
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
                }
            };
            server.send(&reply);
        };
        match threaded {
            true => drop(std::thread::spawn(respond)),
            false => respond(),
        }
    }
    ExitCode::SUCCESS
}

fn answer(server: &Server, request: &Value) -> Result<Value, Failure> {
    let params = &request["params"];
    match request["method"].as_str() {
        Some("initialize") => {
            let client = &params["clientInfo"];
            let named = client["title"].as_str().or(client["name"].as_str());
            let _ = server
                .client
                .set(named.unwrap_or(UNNAMED_CLIENT).to_owned());
            Ok(json!({
                "protocolVersion": supported(params["protocolVersion"].as_str()),
                "capabilities": {"tools": {"listChanged": true}},
                "serverInfo": {"name": env!("CARGO_BIN_NAME"), "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            }))
        }
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({"tools": server.refresh(&Privacy::load())})),
        Some("tools/call") => {
            let name = params["name"].as_str().unwrap_or_default();
            Ok(call(server, name, &params["arguments"]).unwrap_or_else(|text| failed(&text)))
        }
        _ => Err((-32601, "method not found".to_owned())),
    }
}

fn call(server: &Server, name: &str, arguments: &Value) -> Result<Value, String> {
    let privacy = Privacy::load();
    if !privacy.agent_control {
        return Err(consent::AGENT_CONTROL_OFF.to_owned());
    }
    match name {
        desktop::LIST_APPS | desktop::DESCRIBE_DESKTOP => {
            server.refresh(&privacy);
            let catalog = server.catalog();
            Ok(structured(match name {
                desktop::LIST_APPS => desktop::list_apps(&catalog, &privacy),
                _ => desktop::describe(&catalog, &privacy),
            }))
        }
        _ => {
            let known = server.catalog().route(name);
            let route = match known {
                Some(route) => route,
                None => {
                    server.refresh(&privacy);
                    let catalog = server.catalog();
                    catalog
                        .route(name)
                        .ok_or_else(|| catalog.missing(name, &privacy))?
                }
            };
            route.permitted(&privacy)?;
            let client = server.client.get().map_or(UNNAMED_CLIENT, String::as_str);
            consent::ask(&privacy, &route, client, arguments)?;
            activity::record(&server.bus, client, &route.app_id);
            route.call(&server.bus, arguments)
        }
    }
}

fn supported(requested: Option<&str>) -> &str {
    PROTOCOLS
        .into_iter()
        .find(|version| Some(*version) == requested)
        .unwrap_or(PROTOCOLS[0])
}

fn structured(value: Value) -> Value {
    json!({
        "content": [{"type": "text", "text": value.to_string()}],
        "structuredContent": value,
        "isError": false,
    })
}

fn failed(text: &str) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_session_has_and_this_process_lacks_is_adopted() {
        let session = ["WAYLAND_DISPLAY=wayland-1", "LANG=es", "=odd", "plain"].map(str::to_owned);
        assert_eq!(
            lacking(&session, |name| name == "LANG"),
            [("WAYLAND_DISPLAY", "wayland-1")]
        );
    }
}
