use std::io::{self, BufRead, Write};

use serde_json::{Value, json};
use zbus::blocking::Connection;

const HAIBARA: &str = "org.malaysia.Haibara";
const PATH: &str = "/org/malaysia/Haibara";
const PROTOCOL: &str = "2025-06-18";

type Failure = (i64, String);

fn main() -> io::Result<()> {
    let bus = Connection::session().map_err(io::Error::other)?;
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let Ok(request) = serde_json::from_str::<Value>(&line?) else {
            continue;
        };
        let Some(id) = request.get("id") else {
            continue;
        };
        let reply = match answer(&bus, &request) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}

fn answer(bus: &Connection, request: &Value) -> Result<Value, Failure> {
    let params = &request["params"];
    match request["method"].as_str() {
        Some("initialize") => Ok(json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": env!("CARGO_PKG_NAME"), "version": env!("CARGO_PKG_VERSION")},
        })),
        Some("ping") => Ok(json!({})),
        Some("tools/list") => Ok(json!({"tools": tools()})),
        Some("tools/call") => call(bus, &params["name"], &params["arguments"]),
        _ => Err((-32601, "method not found".to_owned())),
    }
}

fn tools() -> Value {
    json!([
        {
            "name": "list_actions",
            "description": "Lists what the Malaysia desktop can do: its toggles, power actions, Settings panes and the actions installed apps declare. Each has the id run_action takes.",
            "inputSchema": {"type": "object", "properties": {}},
        },
        {
            "name": "run_action",
            "description": "Runs one action of list_actions by its id. Restart, shut down and log out still ask the person on screen.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"],
            },
        },
    ])
}

fn call(bus: &Connection, tool: &Value, arguments: &Value) -> Result<Value, Failure> {
    let reply = match tool.as_str() {
        Some("list_actions") => list(bus),
        Some("run_action") => {
            let id = arguments["id"].as_str().unwrap_or_default();
            bus.call_method(Some(HAIBARA), PATH, Some(HAIBARA), "Perform", &id)
                .map(|_| format!("ran {id}"))
        }
        _ => return Err((-32602, "unknown tool".to_owned())),
    };
    let (text, failed) = match reply {
        Ok(text) => (text, false),
        Err(error) => (error.to_string(), true),
    };
    Ok(json!({"content": [{"type": "text", "text": text}], "isError": failed}))
}

fn list(bus: &Connection) -> zbus::Result<String> {
    let actions: Vec<(String, String, String)> = bus
        .call_method(Some(HAIBARA), PATH, Some(HAIBARA), "Actions", &())?
        .body()
        .deserialize()?;
    let listed: Vec<Value> = actions
        .into_iter()
        .map(|(id, title, group)| json!({"id": id, "title": title, "group": group}))
        .collect();
    Ok(Value::from(listed).to_string())
}
