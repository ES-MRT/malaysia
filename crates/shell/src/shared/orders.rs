use std::collections::HashMap;

use bk::extension::connection;
use futures_util::StreamExt;
use zbus::zvariant::{DynamicType, Value};
use zbus::{MatchRule, MessageStream};

use crate::shared::base::bus::session;

pub const ABOUT: &str = "org.malaysia.About";
pub const GREETINGS: &str = "org.malaysia.Greetings";
pub const PRINT_CENTER: &str = "print-center";
pub const RECORDER: &str = "malaysia-record";

pub const CAPTURE: Part = Part {
    name: "org.malaysia.Capture",
    path: "/org/malaysia/Capture",
    interface: "org.malaysia.Capture1",
};
pub const FREEDESKTOP_NOTIFICATIONS: Part = Part::new(
    "org.freedesktop.Notifications",
    "/org/freedesktop/Notifications",
);
pub const HAIBARA: Part = Part::new("org.malaysia.Haibara", "/org/malaysia/Haibara");
pub const NOTIFICATIONS: Part =
    Part::new("org.malaysia.Notifications", "/org/malaysia/Notifications");
pub const SCREENSHOT: Part = Part::new("org.malaysia.Screenshot", "/org/malaysia/Screenshot");
pub const SPACES: Part = Part {
    name: "org.malaysia.Spaces",
    path: "/org/malaysia/Spaces",
    interface: "org.malaysia.Spaces1",
};
pub const SYSTEM_MENU: Part = Part::new("org.malaysia.SystemMenu", "/org/malaysia/SystemMenu");
pub const WIDGETS: Part = Part::new("org.malaysia.Widgets", "/org/malaysia/Widgets");

pub type Listed = (u32, String, String, String, String, u64);
pub type Recorded = (u32, u64, bool);

pub struct Part {
    pub name: &'static str,
    pub path: &'static str,
    pub interface: &'static str,
}

impl Part {
    const fn new(name: &'static str, path: &'static str) -> Self {
        Self {
            name,
            path,
            interface: name,
        }
    }

    pub fn call<B>(&self, member: &str, body: &B) -> zbus::Result<zbus::Message>
    where
        B: serde::Serialize + DynamicType,
    {
        session()?.call_method(
            Some(self.name),
            self.path,
            Some(self.interface),
            member,
            body,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Editing {
    Off,
    Desktop,
    NotificationCenter,
}

pub fn edit_widgets(editing: Editing) -> zbus::Result<()> {
    let member = match editing {
        Editing::Off => "StopEditing",
        Editing::Desktop => "Edit",
        Editing::NotificationCenter => "EditNotificationCenter",
    };
    WIDGETS.call(member, &()).map(drop)
}

pub fn ask_widgets(editing: Editing) {
    std::thread::spawn(move || {
        if let Err(error) = edit_widgets(editing) {
            eprintln!("the widgets do not answer: {error}");
        }
    });
}

pub fn close_panels() {
    std::thread::spawn(|| {
        if let Err(error) = SYSTEM_MENU.call("ClosePanels", &()) {
            eprintln!("The menu bar's panels did not close: {error}");
        }
    });
}

pub fn notify(app: &str, icon: &str, summary: &str, body: &str) -> zbus::Result<u32> {
    let hints = HashMap::<&str, Value>::new();
    let actions = Vec::<&str>::new();
    FREEDESKTOP_NOTIFICATIONS
        .call(
            "Notify",
            &(app, 0u32, icon, summary, body, actions, hints, -1i32),
        )?
        .body()
        .deserialize()
}

pub fn follow_replay(kept: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let followed = async_io::block_on(async {
            let told = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(SCREENSHOT.name)?
                .interface(SCREENSHOT.interface)?
                .member("ReplayKept")?
                .build();
            let mut told = MessageStream::for_match_rule(told, &connection().await?, None).await?;
            while let Some(message) = told.next().await {
                if let Ok(recording) = message?.body().deserialize::<bool>() {
                    kept(recording);
                }
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = followed {
            eprintln!("the replay is not followed: {error}");
        }
    });
}
