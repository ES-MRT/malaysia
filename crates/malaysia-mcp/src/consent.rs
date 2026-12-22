use std::process::{Command, Stdio};

use malaysia_config::Privacy;
use serde_json::Value;

use crate::catalog::Route;

pub const AGENT_CONTROL_OFF: &str = "The person has not allowed AI apps to control Malaysia. Ask them to turn on “Allow AI Apps to Control Malaysia” in Settings › Assistant.";
const ALERT: &str = "agent-alert";
const LONGEST_DETAILS: usize = 400;
const LONGEST_LABEL: usize = 60;

pub fn ask(
    privacy: &Privacy,
    route: &Route,
    client: &str,
    arguments: &Value,
) -> Result<(), String> {
    if !route.destructive || privacy.agent_app(&route.app_id).always_allow {
        return Ok(());
    }
    let shell = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("malaysia-shell");
    let mut alert = Command::new(shell)
        .args([
            ALERT,
            &route.app_id,
            &clipped(client, LONGEST_LABEL),
            &clipped(&route.title, LONGEST_LABEL),
            &details(arguments),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let _alive_while_we_wait = alert.stdin.take();
    let allowed = alert.wait().is_ok_and(|status| status.success());
    allowed.then_some(()).ok_or_else(|| {
        format!(
            "The person did not allow “{}” in {}. Do not try it another way; ask them what they want instead.",
            route.title, route.app_name
        )
    })
}

fn details(arguments: &Value) -> String {
    let lines: Vec<String> = arguments
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| match value {
            Value::String(text) => format!("{key}: {text}"),
            other => format!("{key}: {other}"),
        })
        .collect();
    clipped(&lines.join("\n"), LONGEST_DETAILS)
}

fn clipped(text: &str, longest: usize) -> String {
    match text.chars().count() > longest {
        true => text.chars().take(longest).chain(['…']).collect(),
        false => text.to_owned(),
    }
}
