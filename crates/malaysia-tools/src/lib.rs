use std::io;

use base64::Engine;
use futures_channel::oneshot;
use serde_json::{Map, Value, json};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, fdo};

pub const PATH: &str = "/org/malaysia/Tools1";
pub const INTERFACE: &str = "org.malaysia.Tools1";
pub const COMPOSITOR: &str = "org.malaysia.Compositor.Tools";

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
    pub fn new(tools: &'static [Tool], call: impl Fn(Call) + Send + Sync + 'static) -> Provider {
        let listing = Value::from_iter(tools.iter().map(Tool::listed)).to_string();
        Provider {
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
        admits(connection, &header).await?;
        let Some(tool) = self.tools.iter().find(|tool| tool.name == name) else {
            return Ok(answer(Err(format!("there is no tool named {name}"))).to_string());
        };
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

pub async fn admits(connection: &Connection, header: &Header<'_>) -> fdo::Result<()> {
    let sender = header
        .sender()
        .ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let credentials = fdo::DBusProxy::new(connection)
        .await?
        .get_connection_credentials(BusName::from(sender.to_owned()))
        .await?;
    match credentials.process_id() {
        Some(pid) if !sandboxed(pid) => Ok(()),
        _ => Err(fdo::Error::AccessDenied(
            "only unsandboxed processes may do this".into(),
        )),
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
    fn an_answer_that_is_not_an_object_is_wrapped_so_structured_content_stays_an_object() {
        let answered = answer(Ok(json!([1, 2])));
        assert_eq!(answered["structuredContent"], json!({"result": [1, 2]}));
        assert_eq!(answered["content"][0]["text"], "[1,2]");
        assert_eq!(answer(Err("no".into()))["isError"], true);
    }
}
