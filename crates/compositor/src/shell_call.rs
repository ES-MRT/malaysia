use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::{Sender, channel};

use crate::protocols::sibling::INSTALL_DIR;
use crate::xwayland::start_afresh;

#[derive(Debug, PartialEq)]
pub struct ShellCall {
    name: &'static str,
    path: &'static str,
    member: &'static str,
}

impl ShellCall {
    pub async fn accepted(&self, bus: &zbus::Connection) -> bool {
        bus.call_method(
            Some(self.name),
            self.path,
            Some(self.name),
            self.member,
            &(),
        )
        .await
        .and_then(|reply| reply.body().deserialize())
        .inspect_err(|error| tracing::warn!(%error, self.member, "the shell did not answer"))
        .unwrap_or(false)
    }
}

pub const TOGGLE_SEARCH: ShellCall = ShellCall {
    name: "org.malaysia.Haibara",
    path: "/org/malaysia/Haibara",
    member: "Toggle",
};

pub const SHOW_APPS: ShellCall = ShellCall {
    member: "ShowApps",
    ..TOGGLE_SEARCH
};

pub const FOCUS_DOCK: ShellCall = ShellCall {
    name: "org.malaysia.Dock",
    path: "/org/malaysia/Dock",
    member: "Focus",
};

pub const TOGGLE_DOCK_HIDING: ShellCall = ShellCall {
    member: "ToggleHiding",
    ..FOCUS_DOCK
};

pub const OPEN_EXPANSION: ShellCall = ShellCall {
    member: "ExpansionOpened",
    ..FOCUS_DOCK
};

pub const CLOSE_EXPANSION: ShellCall = ShellCall {
    member: "ExpansionClosed",
    ..FOCUS_DOCK
};

pub const ASK_ATTENTION: ShellCall = ShellCall {
    member: "AskAttention",
    ..FOCUS_DOCK
};

pub const OPEN_APP: ShellCall = ShellCall {
    member: "OpenApp",
    ..FOCUS_DOCK
};

pub const TOGGLE_NOTIFICATION_CENTER: ShellCall = ShellCall {
    name: "org.malaysia.Notifications",
    path: "/org/malaysia/Notifications",
    member: "Toggle",
};

pub const OPEN_SCREENSHOT: ShellCall = ShellCall {
    name: "org.malaysia.Screenshot",
    path: "/org/malaysia/Screenshot",
    member: "Open",
};

pub const SAVE_REPLAY: ShellCall = ShellCall {
    member: "SaveReplay",
    ..OPEN_SCREENSHOT
};

pub const PLAY_SHUTTER: ShellCall = ShellCall {
    member: "PlayShutter",
    ..OPEN_SCREENSHOT
};

pub const NEXT_APP: ShellCall = switcher("Next");
pub const PREVIOUS_APP: ShellCall = switcher("Previous");
pub const ACTIVATE_APP: ShellCall = switcher("Activate");
pub const CANCEL_SWITCH: ShellCall = switcher("Cancel");
pub const QUIT_APP: ShellCall = switcher("Quit");
pub const HIDE_APP: ShellCall = switcher("Hide");

const fn switcher(member: &'static str) -> ShellCall {
    ShellCall {
        name: "org.malaysia.Switcher",
        path: "/org/malaysia/Switcher",
        member,
    }
}

const SYSTEM_MENU_NAME: &str = "org.malaysia.SystemMenu";
const SYSTEM_MENU_PATH: &str = "/org/malaysia/SystemMenu";

pub const SEARCH_HELP: ShellCall = system_menu("SearchHelp");
pub const HIDE_FRONT_APP: ShellCall = system_menu("HideApp");
pub const HIDE_OTHER_APPS: ShellCall = system_menu("HideOthers");
pub const QUIT_FRONT_APP: ShellCall = system_menu("QuitApp");

const fn system_menu(member: &'static str) -> ShellCall {
    ShellCall {
        name: SYSTEM_MENU_NAME,
        path: SYSTEM_MENU_PATH,
        member,
    }
}

pub const BRIGHTNESS_DOWN: ShellCall = media_key("BrightnessDown");
pub const BRIGHTNESS_UP: ShellCall = media_key("BrightnessUp");
pub const KEYBOARD_BRIGHTNESS_DOWN: ShellCall = media_key("KeyboardBrightnessDown");
pub const KEYBOARD_BRIGHTNESS_UP: ShellCall = media_key("KeyboardBrightnessUp");
pub const PREVIOUS_TRACK: ShellCall = media_key("PreviousTrack");
pub const PLAY_PAUSE: ShellCall = media_key("PlayPause");
pub const NEXT_TRACK: ShellCall = media_key("NextTrack");
pub const MUTE: ShellCall = media_key("Mute");
pub const VOLUME_DOWN: ShellCall = media_key("VolumeDown");
pub const VOLUME_UP: ShellCall = media_key("VolumeUp");
pub const DO_NOT_DISTURB: ShellCall = media_key("DoNotDisturb");

const fn media_key(member: &'static str) -> ShellCall {
    ShellCall {
        name: "org.malaysia.MediaKeys",
        path: "/org/malaysia/MediaKeys",
        member,
    }
}

pub const FORCE_QUIT: ShellProgram = &["force-quit"];
pub const LOG_OUT: ShellProgram = &["power", "log-out"];
pub const ACCESSIBILITY_SHORTCUTS: ShellProgram = &["accessibility-shortcuts"];
pub const STAGE_MANAGER: ShellProgram = &["stage-manager"];
pub const OFFER_DICTATION: ShellProgram = &["dictation-alert", "offer"];
pub const ASK_FOR_MICROPHONE: ShellProgram = &["dictation-alert", "microphone"];

pub type ShellProgram = &'static [&'static str];

pub fn shell_program(socket: &OsStr, args: ShellProgram) -> Option<Command> {
    let mut program = Command::new(INSTALL_DIR.as_deref()?.join("malaysia-shell"));
    program
        .args(args)
        .env("WAYLAND_DISPLAY", socket)
        .env_remove("DISPLAY");
    unsafe { program.pre_exec(start_afresh) };
    Some(program)
}

pub fn open(socket: OsString, args: ShellProgram) {
    std::thread::spawn(move || {
        let opened = shell_program(&socket, args).map(|mut program| program.status());
        if let Some(Err(error)) = opened {
            tracing::error!(%error, ?args, "the shell program did not start");
        }
    });
}

pub type Call = (&'static ShellCall, Option<String>);

pub fn spawn() -> Sender<Call> {
    let (calls, wanted) = channel::<Call>();
    std::thread::spawn(move || {
        let mut bus = None;
        for (call, app_id) in wanted {
            if bus.is_none() {
                bus = zbus::blocking::Connection::session()
                    .inspect_err(|error| tracing::warn!(%error, call.name, "no session bus"))
                    .ok();
            }
            let Some(connection) = &bus else {
                continue;
            };
            if let Err(error) = message(call, app_id).and_then(|message| connection.send(&message))
            {
                tracing::warn!(%error, call.name, call.member, "the shell call did not arrive");
                bus = None;
            }
        }
    });
    calls
}

fn message(call: &ShellCall, app_id: Option<String>) -> zbus::Result<zbus::Message> {
    let message = zbus::Message::method_call(call.path, call.member)?
        .destination(call.name)?
        .interface(call.name)?
        .with_flags(zbus::message::Flags::NoReplyExpected)?;
    match app_id {
        Some(app_id) => message.build(&(app_id,)),
        None => message.build(&()),
    }
}
