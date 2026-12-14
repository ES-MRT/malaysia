use std::sync::mpsc::{Sender, channel};

pub fn spawn() -> Sender<()> {
    let (toggles, wanted) = channel();
    std::thread::spawn(move || {
        let mut bus = None;
        for () in wanted {
            if bus.is_none() {
                bus = zbus::blocking::Connection::session()
                    .inspect_err(|error| tracing::warn!(%error, "⌘Space has no session bus"))
                    .ok();
            }
            let Some(connection) = &bus else {
                continue;
            };
            if let Err(error) = toggle().and_then(|message| connection.send(&message)) {
                tracing::warn!(%error, "⌘Space did not reach Haibara");
                bus = None;
            }
        }
    });
    toggles
}

fn toggle() -> zbus::Result<zbus::Message> {
    zbus::Message::method_call("/org/malaysia/Haibara", "Toggle")?
        .destination("org.malaysia.Haibara")?
        .interface("org.malaysia.Haibara")?
        .with_flags(zbus::message::Flags::NoReplyExpected)?
        .build(&())
}
