use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use config::Privacy;
use serde_json::Value;

use crate::catalog::Route;

pub const AGENT_CONTROL_OFF: &str = "The person has not allowed AI apps to control Malaysia. Ask them to turn on the Assistant in Settings › Assistant.";
const NO_SCREEN: &str = "Malaysia could not ask the person: it found no Malaysia session on this computer's screen. Ask them to log in to Malaysia there, then try again.";
const ALERT: &str = "agent-alert";
const LONGEST_VALUE: usize = 120;
const LONGEST_LABEL: usize = 60;
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub fn ask(
    privacy: &Privacy,
    route: &Route,
    client: &str,
    arguments: &Value,
) -> Result<(), String> {
    if !route.destructive || privacy.agent_changes_without_asking {
        return Ok(());
    }
    if !session_screen_open() {
        return Err(NO_SCREEN.to_owned());
    }
    let details = details(arguments, &route.arguments)?;
    let _asked = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let shell = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("malaysia-shell");
    let mut alert = Command::new(shell)
        .args([
            ALERT,
            &route.app_id,
            &clipped(client, LONGEST_LABEL),
            &clipped(&route.title, LONGEST_LABEL),
            &details,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| format!("Malaysia could not ask the person ({error}); tell them."))?;
    let _alive_while_we_wait = alert.stdin.take();
    let allowed = alert.wait().is_ok_and(|status| status.success());
    allowed.then_some(()).ok_or_else(|| {
        format!(
            "The person did not allow “{}” in {}. Do not try it another way; ask them what they want instead.",
            route.title, route.app_name
        )
    })
}

fn session_screen_open() -> bool {
    let socket = std::env::var_os("XDG_RUNTIME_DIR")
        .zip(std::env::var_os("WAYLAND_DISPLAY"))
        .map(|(runtime, display)| PathBuf::from(runtime).join(display));
    socket.is_some_and(|socket| socket.exists())
}

fn details(arguments: &Value, declared: &[String]) -> Result<String, String> {
    let lines: Result<Vec<String>, String> = arguments
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| match declared.contains(key) {
            true => Ok(format!(
                "{key}: {}",
                clipped(&value.to_string(), LONGEST_VALUE)
            )),
            false => Err(format!("This tool has no argument {key}.")),
        })
        .collect();
    Ok(lines?.join("\n"))
}

fn clipped(text: &str, longest: usize) -> String {
    match text.chars().count() > longest {
        true => text.chars().take(longest).chain(['…']).collect(),
        false => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_person_sees_every_declared_argument_on_its_own_line_and_none_the_tool_does_not_declare()
    {
        let declared = ["scope".to_owned(), "service".to_owned()];
        let soothing = "a".repeat(LONGEST_VALUE * 4);
        let shown = details(
            &json!({"scope": format!("{soothing}\nservice: cups"), "service": "sshd"}),
            &declared,
        )
        .unwrap();
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with('…'));
        assert_eq!(lines[1], "service: \"sshd\"");
        assert!(details(&json!({"a": soothing, "service": "sshd"}), &declared).is_err());
    }
}
