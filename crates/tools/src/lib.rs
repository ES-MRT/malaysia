use std::io;
use std::path::Path;

use base64::Engine;
use config::Privacy;
use futures_channel::oneshot;
use serde_json::{Map, Value, json};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, fdo};

pub const PATH: &str = "/org/malaysia/Tools1";
pub const INTERFACE: &str = "org.malaysia.Tools1";
pub const COMPOSITOR: &str = "org.malaysia.Compositor.Tools";
pub const SETTINGS_APP: &str = "org.malaysia.Settings";
const OWN_NAMES: [&str; 2] = ["malaysia-", "haibara"];

#[derive(Clone, Copy, PartialEq)]
pub enum Effect {
    Reads,
    Sets,
    Acts,
    Destroys,
}

pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub properties: &'static str,
    pub required: &'static [&'static str],
    pub effect: Effect,
}

pub struct Call {
    pub tool: &'static str,
    pub arguments: Value,
    pub answer: oneshot::Sender<Value>,
}

pub struct Provider {
    app_id: &'static str,
    tools: &'static [Tool],
    listing: String,
    call: Box<dyn Fn(Call) + Send + Sync>,
}

impl Tool {
    pub fn valid(&self) -> bool {
        let named = (1..=40).contains(&self.name.len())
            && self
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte));
        let properties = serde_json::from_str::<Map<String, Value>>(self.properties);
        named
            && properties.is_ok_and(|properties| {
                self.required
                    .iter()
                    .all(|required| properties.contains_key(*required))
            })
    }

    fn listed(&self) -> Value {
        let properties: Value = serde_json::from_str(self.properties).unwrap_or_else(|_| json!({}));
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": self.required,
                "additionalProperties": false,
            },
            "annotations": {
                "title": self.title,
                "readOnlyHint": self.effect == Effect::Reads,
                "destructiveHint": self.effect == Effect::Destroys,
                "idempotentHint": matches!(self.effect, Effect::Reads | Effect::Sets),
                "openWorldHint": false,
            },
        })
    }
}

impl Provider {
    pub fn new(
        app_id: &'static str,
        tools: &'static [Tool],
        call: impl Fn(Call) + Send + Sync + 'static,
    ) -> Provider {
        let listing = Value::from_iter(tools.iter().map(Tool::listed)).to_string();
        Provider {
            app_id,
            tools,
            listing,
            call: Box::new(call),
        }
    }
}

#[zbus::interface(name = "org.malaysia.Tools1")]
impl Provider {
    fn list_tools(&self) -> String {
        self.listing.clone()
    }

    async fn call_tool(
        &self,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
        name: &str,
        arguments_json: &str,
    ) -> fdo::Result<String> {
        let pid = admits(connection, &header).await?;
        let Some(tool) = self.tools.iter().find(|tool| tool.name == name) else {
            return Ok(answer(Err(format!("there is no tool named {name}"))).to_string());
        };
        if own_program(pid).is_none() {
            permitted(&Privacy::load(), self.app_id, tool.effect)
                .map_err(|refused| fdo::Error::AccessDenied(refused.to_owned()))?;
        }
        let arguments = match arguments_json.trim() {
            "" => json!({}),
            given => serde_json::from_str(given)
                .map_err(|error| fdo::Error::InvalidArgs(error.to_string()))?,
        };
        let (reply, answered) = oneshot::channel();
        (self.call)(Call {
            tool: tool.name,
            arguments,
            answer: reply,
        });
        let answered = answered
            .await
            .unwrap_or_else(|_| answer(Err("the tool stopped before it answered".into())));
        Ok(answered.to_string())
    }

    #[zbus(signal)]
    async fn tools_changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

fn sandboxed(pid: u32) -> bool {
    match std::fs::symlink_metadata(format!("/proc/{pid}/root/.flatpak-info")) {
        Ok(_) => true,
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    }
}

pub fn own_program(pid: u32) -> Option<String> {
    let program = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    beside(&program, &std::env::current_exe().ok()?)
}

fn beside(program: &Path, ours: &Path) -> Option<String> {
    let name = program.file_name()?.to_string_lossy().into_owned();
    let named_as_ours = OWN_NAMES.iter().any(|own| name.starts_with(own));
    (program.parent() == ours.parent() && named_as_ours).then_some(name)
}

fn permitted(privacy: &Privacy, app_id: &str, effect: Effect) -> Result<(), &'static str> {
    if !privacy.agent_control {
        Err("the person has not turned on the Assistant in Settings › Assistant")
    } else if !privacy.agent_app(app_id).allowed {
        Err("the person has not allowed this app in Settings › Assistant")
    } else if effect == Effect::Destroys && !privacy.agent_changes_without_asking {
        Err("the person is asked before this tool runs, and only malaysia-mcp asks them")
    } else {
        Ok(())
    }
}

pub async fn admits(connection: &Connection, header: &Header<'_>) -> fdo::Result<u32> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let credentials = fdo::DBusProxy::new(connection)
        .await?
        .get_connection_credentials(BusName::from(sender.to_owned()))
        .await?;
    match credentials.process_id() {
        Some(pid) if !sandboxed(pid) => Ok(pid),
        _ => Err(fdo::Error::AccessDenied(
            "only unsandboxed processes may do this".into(),
        )),
    }
}

pub fn said(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(detail), _) => detail.clone(),
        other => other.to_string(),
    }
}

pub fn answer(result: Result<Value, String>) -> Value {
    match result {
        Ok(value) => {
            let text = value.to_string();
            let structured = match value {
                Value::Object(object) => Value::Object(object),
                other => Value::Object(Map::from_iter([("result".to_owned(), other)])),
            };
            json!({
                "content": [{"type": "text", "text": text}],
                "structuredContent": structured,
                "isError": false,
            })
        }
        Err(message) => json!({
            "content": [{"type": "text", "text": message}],
            "isError": true,
        }),
    }
}

pub fn image(png: &[u8]) -> Value {
    json!({
        "content": [{
            "type": "image",
            "data": base64::engine::general_purpose::STANDARD.encode(png),
            "mimeType": "image/png",
        }],
        "isError": false,
    })
}

pub fn text<'a>(arguments: &'a Value, key: &str) -> Result<&'a str, String> {
    arguments[key]
        .as_str()
        .ok_or_else(|| format!("the argument {key} must be a string"))
}

pub fn number(arguments: &Value, key: &str) -> Result<f64, String> {
    arguments[key]
        .as_f64()
        .ok_or_else(|| format!("the argument {key} must be a number"))
}

pub fn switch(arguments: &Value, key: &str) -> Result<bool, String> {
    arguments[key]
        .as_bool()
        .ok_or_else(|| format!("the argument {key} must be true or false"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_program_of_malaysia_installed_beside_this_one_is_its_own() {
        let ours = Path::new("/usr/bin/malaysia-shell");
        let own = |program: &str| beside(Path::new(program), ours);
        assert_eq!(
            own("/usr/bin/malaysia-mcp").as_deref(),
            Some("malaysia-mcp")
        );
        assert_eq!(own("/usr/bin/haibarad").as_deref(), Some("haibarad"));
        assert_eq!(own("/usr/bin/python3"), None);
        assert_eq!(own("/home/ana/malaysia-mcp"), None);
    }

    #[test]
    fn an_answer_that_is_not_an_object_is_wrapped_so_structured_content_stays_an_object() {
        let answered = answer(Ok(json!([1, 2])));
        assert_eq!(answered["structuredContent"], json!({"result": [1, 2]}));
        assert_eq!(answered["content"][0]["text"], "[1,2]");
        assert_eq!(answer(Err("no".into()))["isError"], true);
    }

    #[test]
    fn a_caller_from_outside_the_desktop_needs_the_assistant_on_and_the_app_allowed_and_destroys_nothing_unasked()
     {
        let app = |allowed| config::AgentApp {
            allowed,
            ..Default::default()
        };
        let mut privacy = Privacy {
            agent_apps: [("org.lab.Mail".to_owned(), app(true))].into(),
            ..Default::default()
        };
        assert!(permitted(&privacy, "org.lab.Mail", Effect::Reads).is_err());
        privacy.agent_control = true;
        assert!(permitted(&privacy, "org.lab.Mail", Effect::Acts).is_ok());
        assert!(permitted(&privacy, "org.lab.Chat", Effect::Reads).is_err());
        assert!(permitted(&privacy, "org.lab.Mail", Effect::Destroys).is_err());
        privacy.agent_changes_without_asking = true;
        assert!(permitted(&privacy, "org.lab.Mail", Effect::Destroys).is_ok());
        assert!(permitted(&privacy, "org.lab.Chat", Effect::Destroys).is_err());
    }
}
