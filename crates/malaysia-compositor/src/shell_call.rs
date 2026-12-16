use std::sync::mpsc::{Sender, channel};

#[derive(Debug, PartialEq)]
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

const SYSTEM_MENU_NAME: &str = "org.malaysia.SystemMenu";
const SYSTEM_MENU_PATH: &str = "/org/malaysia/SystemMenu";

pub const FORCE_QUIT: ShellCall = system_menu("ForceQuit");
pub const LOCK_SCREEN: ShellCall = system_menu("LockScreen");
pub const LOG_OUT: ShellCall = system_menu("LogOut");
pub const LOG_OUT_NOW: ShellCall = system_menu("LogOutNow");
pub const SEARCH_HELP: ShellCall = system_menu("SearchHelp");

const fn system_menu(member: &'static str) -> ShellCall {
    ShellCall {
        name: SYSTEM_MENU_NAME,
        path: SYSTEM_MENU_PATH,
        member,
    }
}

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
