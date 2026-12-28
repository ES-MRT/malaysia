mod atspi;
mod input;
mod keys;
mod tools;
mod tree;

use std::sync::mpsc::{Sender, channel};

use ::tools::{Call, Provider, answer};

use crate::input::Order;

const NAME: &str = "org.malaysia.Accessibility";

struct Agent {
    atspi: Option<atspi::Atspi>,
    input: Sender<Order>,
    bus: zbus::blocking::Connection,
}

fn main() -> zbus::Result<()> {
    config::follow_logs_setting();
    let (calls, received) = channel::<Call>();
    let bus = zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(
            ::tools::PATH,
            Provider::new(NAME, tools::TOOLS, move |call| {
                let _ = calls.send(call);
            }),
        )?
        .build()?;
    atspi::turn_on(&bus);
    let mut agent = Agent {
        atspi: None,
        input: input::spawn(),
        bus,
    };
    for call in received {
        let result = agent.call(call.tool, &call.arguments);
        let _ = call.answer.send(answer(result));
    }
    Ok(())
}

fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}
