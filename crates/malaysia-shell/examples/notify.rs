use std::collections::HashMap;

use futures_util::StreamExt;
use zbus::message::Type;
use zbus::zvariant::Value;
use zbus::{Connection, MatchRule, MessageStream};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

fn main() -> zbus::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let value = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
            .and_then(|value| value.parse::<i32>().ok())
    };
    let word = |at: usize| args.get(at).map_or("", String::as_str);
    let mut actions = Vec::new();
    if !flag("--no-default") {
        actions.extend(["default".to_owned(), String::new()]);
    }
    for index in 1..=value("--actions").unwrap_or(0) {
        actions.extend([format!("action-{index}"), format!("Action {index}")]);
    }
    if flag("--reply") {
        actions.extend(["inline-reply".to_owned(), String::new()]);
    }
    let mut hints: HashMap<&str, Value> = HashMap::new();
    if flag("--critical") {
        hints.insert("urgency", Value::U8(2));
    }
    if flag("--resident") {
        hints.insert("resident", Value::Bool(true));
    }
    if flag("--picture") {
        let pixels: Vec<u8> = (0..64 * 64u32)
            .flat_map(|at| [(at % 64 * 4) as u8, (at / 64 * 4) as u8, 160])
            .collect();
        let picture = (64i32, 64i32, 192i32, false, 8i32, 3i32, pixels);
        hints.insert("image-data", Value::from(picture));
    }
    if let Some(at) = args.iter().position(|arg| arg == "--app") {
        hints.insert("desktop-entry", Value::from(word(at + 1)));
    }
    let timeout = value("--timeout").unwrap_or(-1);
    async_io::block_on(async {
        let connection = Connection::session().await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(NAME)?
            .build();
        let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
        let body = (word(0), 0u32, "", word(1), word(2), actions, hints, timeout);
        let posted = connection
            .call_method(Some(NAME), PATH, Some(NAME), "Notify", &body)
            .await?;
        let id: u32 = posted.body().deserialize()?;
        println!("posted {id}");
        while let Some(Ok(signal)) = signals.next().await {
            let member = signal.header().member().map(|member| member.to_string());
            match member.as_deref() {
                Some("NotificationClosed") => {
                    let (closed, reason): (u32, u32) = signal.body().deserialize()?;
                    if closed == id {
                        println!("closed {reason}");
                        break;
                    }
                }
                Some(member @ ("ActionInvoked" | "NotificationReplied")) => {
                    let (target, text): (u32, String) = signal.body().deserialize()?;
                    if target == id {
                        println!("{member} {text}");
                    }
                }
                _ => {}
            }
        }
        Ok(())
    })
}
