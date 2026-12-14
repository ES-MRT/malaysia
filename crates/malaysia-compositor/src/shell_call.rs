use std::sync::mpsc::{Sender, channel};

pub struct ShellCall {
    name: &'static str,
    path: &'static str,
    member: &'static str,
}

pub const TOGGLE_SEARCH: ShellCall = ShellCall {
    name: "org.malaysia.Haibara",
    path: "/org/malaysia/Haibara",
    member: "Toggle",
};

pub const FOCUS_DOCK: ShellCall = ShellCall {
    name: "org.malaysia.Dock",
    path: "/org/malaysia/Dock",
    member: "Focus",
};

pub fn spawn() -> Sender<&'static ShellCall> {
    let (calls, wanted) = channel::<&'static ShellCall>();
    std::thread::spawn(move || {
        let mut bus = None;
        for call in wanted {
            if bus.is_none() {
                bus = zbus::blocking::Connection::session()
                    .inspect_err(|error| tracing::warn!(%error, call.name, "no session bus"))
                    .ok();
            }
            let Some(connection) = &bus else {
                continue;
            };
            if let Err(error) = message(call).and_then(|message| connection.send(&message)) {
                tracing::warn!(%error, call.name, call.member, "the shell call did not arrive");
                bus = None;
            }
        }
    });
    calls
}

fn message(call: &ShellCall) -> zbus::Result<zbus::Message> {
    zbus::Message::method_call(call.path, call.member)?
        .destination(call.name)?
        .interface(call.name)?
        .with_flags(zbus::message::Flags::NoReplyExpected)?
        .build(&())
}
