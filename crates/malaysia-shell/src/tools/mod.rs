use std::collections::HashMap;
use std::path::PathBuf;

use ctappearance::accent;
use ctdesign::{ACCENTS, Rgba};
use cursetools::bus::{Feed, system};
use cursetools::nm::Link;
use cursetools::{bluez, nm, power};
use malaysia_config::{Displays, local_minute};
use malaysia_tools::{COMPOSITOR, Effect, INTERFACE, Provider, Tool, answer, number, switch, text};
use serde_json::{Value, json};
use zbus::zvariant;

use crate::apps::App;
use crate::localize::tr;
use crate::menubar::bus::session;
use crate::menubar::system_menu::{SYSTEM_MENU, SYSTEM_MENU_PATH};
use crate::menubar::{battery, control_center, do_not_disturb, sound};
use crate::notifications::{FDO_NAME, FDO_PATH, Listed, NAME as CENTER, PATH as CENTER_PATH};

mod devices;
mod system;
mod units;

const NAME: &str = "org.malaysia.Shell.Tools";
const APPEARANCE: &str = "appearance";
const MULTICOLOR: &str = "multicolor";

const TOOLS: &[Tool] = &[
    Tool {
        name: "list_apps",
        title: "List apps",
        description: "Lists the apps installed on this Malaysia desktop, as its Applications folder shows them. Each has: app (the id the other tools take), name, description, keywords, categories, opens (the file types it can open, as MIME types) and running (it has a window open). Read here to find the app for a task before launch_app.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "launch_app",
        title: "Open an app",
        description: "Opens an app, or brings it forward when it is already running, as a click on its Dock icon does. Give files, absolute paths, to have the app open them. The app's window appears a moment later; the compositor's list_windows shows it.",
        properties: r#"{"app": {"type": "string", "description": "The app's id, as list_apps gives it."}, "files": {"type": "array", "items": {"type": "string"}, "description": "Absolute paths of files for the app to open."}}"#,
        required: &["app"],
        effect: Effect::Acts,
    },
    Tool {
        name: "quit_app",
        title: "Quit an app",
        description: "Asks every window of an app to close, like its close buttons: the app decides, and may first ask the person on screen to save, so windows can stay open. Nothing is killed, but unsaved work in an app that does not ask is lost. Returns how many windows were asked.",
        properties: r#"{"app": {"type": "string", "description": "The app's id, as list_apps gives it."}}"#,
        required: &["app"],
        effect: Effect::Destroys,
    },
    Tool {
        name: "get_modes",
        title: "Read the desktop's modes",
        description: "Reads the modes of the Malaysia desktop: appearance (light, dark or auto, which follows the hour), accent (the color of buttons and selections: multicolor, wallpaper, custom, or a name of accents), accents (the names set_mode takes), do_not_disturb (notifications stay silent), low_power (the computer saves energy), night_shift (the screen turns warmer), reduce_motion and reduce_transparency. A mode that this computer cannot read is null.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_mode",
        title: "Change a mode",
        description: "Changes one mode of the Malaysia desktop, as Control Center and System Settings do, and returns every mode as get_modes does. value is light, dark or auto for appearance; multicolor or a name of get_modes' accents for accent; true or false for do_not_disturb, low_power, night_shift, reduce_motion and reduce_transparency. Night Shift turned on or off by hand lasts until its schedule's next change.",
        properties: r#"{"mode": {"type": "string", "enum": ["appearance", "accent", "do_not_disturb", "low_power", "night_shift", "reduce_motion", "reduce_transparency"]}, "value": {"type": ["string", "boolean"]}}"#,
        required: &["mode", "value"],
        effect: Effect::Sets,
    },
    Tool {
        name: "get_services",
        title: "Read Wi-Fi, Bluetooth, sound and brightness",
        description: "Reads the computer's services: wifi (on, and the network it is connected to), bluetooth (on, and the names of the devices connected), volume (from 0 to 1), muted and brightness (of the built-in display, from 0 to 1). A service this computer lacks is null.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_service",
        title: "Change Wi-Fi, Bluetooth, sound or brightness",
        description: "Changes one of the computer's services, as Control Center does, and returns them all as get_services does. value is true or false for wifi, bluetooth and muted, and a number from 0 to 1 for volume and brightness. Turning Wi-Fi or Bluetooth off disconnects the network or the devices: the person may be using them. Joining a network or pairing a device is done in System Settings.",
        properties: r#"{"service": {"type": "string", "enum": ["wifi", "bluetooth", "volume", "muted", "brightness"]}, "value": {"type": ["boolean", "number"]}}"#,
        required: &["service", "value"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_notifications",
        title: "List notifications",
        description: "Lists the notifications that Notification Center holds, newest first. Each has: id, app (its id, as list_apps gives it, when the app is known), app_name, title, body and posted (Unix time in seconds).",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "dismiss_notification",
        title: "Dismiss a notification",
        description: "Removes a notification from Notification Center, as its close button does; the app learns it was dismissed. It cannot be brought back. Returns the notifications left.",
        properties: r#"{"id": {"type": "integer", "description": "The notification's id, as list_notifications gives it."}}"#,
        required: &["id"],
        effect: Effect::Destroys,
    },
    Tool {
        name: "post_notification",
        title: "Post a notification",
        description: "Shows a notification to the person on screen, from an AI app, as apps post theirs: a banner, then a place in Notification Center. Do Not Disturb keeps the banner silent. Returns its id.",
        properties: r#"{"title": {"type": "string"}, "body": {"type": "string"}}"#,
        required: &["title", "body"],
        effect: Effect::Acts,
    },
    Tool {
        name: "open_control_center",
        title: "Open Control Center",
        description: "Opens Control Center below the menu bar's top-right corner, to show the person on screen its switches and sliders.",
        properties: "{}",
        required: &[],
        effect: Effect::Acts,
    },
    Tool {
        name: "open_notification_center",
        title: "Open Notification Center",
        description: "Opens Notification Center at the right edge of the screen, to show the person on screen their notifications and widgets.",
        properties: "{}",
        required: &[],
        effect: Effect::Acts,
    },
];

pub fn run() -> zbus::Result<()> {
    let provider = Provider::new(TOOLS, |call| {
        std::thread::spawn(move || {
            let _ = call.answer.send(answer(called(call.tool, &call.arguments)));
        });
    });
    let _connection = zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(malaysia_tools::PATH, provider)?
        .build()?;
    let _system = zbus::blocking::connection::Builder::session()?
        .name(system::NAME)?
        .serve_at(malaysia_tools::PATH, system::provider())?
        .build()?;
    loop {
        std::thread::park();
    }
}

fn called(tool: &str, arguments: &Value) -> Result<Value, String> {
    match tool {
        "list_apps" => Ok(apps()),
        "launch_app" => launch(arguments),
        "quit_app" => quit(text(arguments, "app")?),
        "get_modes" => Ok(modes()),
        "set_mode" => set_mode(text(arguments, "mode")?, arguments).map(|()| modes()),
        "get_services" => Ok(services()),
        "set_service" => set_service(text(arguments, "service")?, arguments).map(|()| services()),
        "list_notifications" => notifications(),
        "dismiss_notification" => dismiss(arguments),
        "post_notification" => post(text(arguments, "title")?, text(arguments, "body")?),
        "open_control_center" => {
            call(SYSTEM_MENU, SYSTEM_MENU_PATH, "OpenControls", &())?;
            Ok(json!({"opened": true}))
        }
        "open_notification_center" => {
            call(CENTER, CENTER_PATH, "Open", &())?;
            Ok(json!({"opened": true}))
        }
        other => Err(format!("there is no tool named {other}")),
    }
}

fn told<T>(result: zbus::Result<T>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

fn call(
    name: &str,
    path: &str,
    member: &str,
    body: &(impl serde::Serialize + zvariant::DynamicType),
) -> Result<zbus::Message, String> {
    told(session().and_then(|bus| bus.call_method(Some(name), path, Some(name), member, body)))
}

fn compositor(tool: &str, arguments: Value) -> Result<Value, String> {
    let reply: String = told(session().and_then(|bus| {
        bus.call_method(
            Some(COMPOSITOR),
            malaysia_tools::PATH,
            Some(INTERFACE),
            "CallTool",
            &(tool, arguments.to_string()),
        )?
        .body()
        .deserialize()
    }))?;
    let mut result: Value = serde_json::from_str(&reply).map_err(|error| error.to_string())?;
    match result["isError"] == true {
        true => Err(result["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned()),
        false => Ok(result["structuredContent"].take()),
    }
}

fn windows() -> Result<Vec<Value>, String> {
    let mut listed = compositor("list_windows", json!({}))?;
    Ok(match listed["windows"].take() {
        Value::Array(windows) => windows,
        _ => Vec::new(),
    })
}

fn apps() -> Value {
    let windows = windows().unwrap_or_default();
    let apps: Vec<Value> = App::installed()
        .into_iter()
        .map(|app| {
            let running = windows.iter().any(|window| window["app_id"] == app.id);
            json!({
                "app": app.id,
                "name": app.name,
                "description": app.entry.comment,
                "keywords": app.entry.keywords,
                "categories": app.entry.categories,
                "opens": app.entry.mime_types,
                "running": running,
            })
        })
        .collect();
    json!({"apps": apps})
}

fn installed(id: &str) -> Result<App, String> {
    App::find(id).ok_or_else(|| format!("no app has the id {id}; list_apps gives the ids"))
}

fn launch(arguments: &Value) -> Result<Value, String> {
    let app = installed(text(arguments, "app")?)?;
    let files = arguments["files"].as_array().map_or(&[][..], Vec::as_slice);
    let files: Vec<PathBuf> = files
        .iter()
        .map(|file| {
            file.as_str()
                .map(PathBuf::from)
                .filter(|file| file.is_absolute())
                .ok_or_else(|| format!("{file} is not an absolute path"))
        })
        .collect::<Result<_, _>>()?;
    app.open_without_token(&files);
    Ok(json!({"opened": app.id}))
}

fn quit(id: &str) -> Result<Value, String> {
    let app = installed(id)?;
    let windows = windows()?;
    let asked: Vec<&Value> = windows
        .iter()
        .filter(|window| window["app_id"] == app.id)
        .map(|window| &window["window"])
        .collect();
    if asked.is_empty() {
        return Err(format!("{} has no window open", app.name));
    }
    for window in &asked {
        compositor("close_window", json!({"window": window}))?;
    }
    Ok(json!({"asked_to_close": asked.len()}))
}

fn modes() -> Value {
    let config = ctappearance::preferences::appearance().config;
    let appearance = match (config.automatic_scheme, config.color_scheme.is_dark()) {
        (true, _) => "auto",
        (false, true) => "dark",
        (false, false) => "light",
    };
    let accent = match (config.wallpaper_accent, config.accent_color) {
        (true, _) => "wallpaper",
        (false, None) => MULTICOLOR,
        (false, Some([r, g, b])) => {
            accent::named_by_color(Rgba { r, g, b, a: 1.0 }).map_or("custom", |accent| accent.name)
        }
    };
    let do_not_disturb = session()
        .ok()
        .and_then(|bus| match do_not_disturb::read(&bus) {
            Feed::Ready(state) => Some(state.0),
            _ => None,
        });
    let low_power = system()
        .and_then(|bus| power::read_profiles(&bus))
        .ok()
        .filter(|profiles| profiles.power_saver)
        .map(|profiles| profiles.active == power::POWER_SAVER);
    let (minute, now) = local_minute();
    json!({
        "appearance": appearance,
        "accent": accent,
        "accents": ACCENTS.map(|accent| accent.name),
        "do_not_disturb": do_not_disturb,
        "low_power": low_power,
        "night_shift": Displays::load().night_shift.on(minute, now),
        "reduce_motion": config.reduced_motion,
        "reduce_transparency": config.reduce_transparency,
    })
}

fn set_mode(mode: &str, arguments: &Value) -> Result<(), String> {
    let stored = match mode {
        "appearance" => {
            let scheme = text(arguments, "value")?;
            let dark = match scheme {
                "auto" => ctappearance::preferences::appearance()
                    .config
                    .color_scheme
                    .is_dark(),
                "dark" => true,
                "light" => false,
                other => return Err(format!("appearance is light, dark or auto, not {other}")),
            };
            malaysia_config::store_scheme(scheme == "auto", dark)
        }
        "accent" => match text(arguments, "value")? {
            MULTICOLOR => malaysia_config::unset(APPEARANCE, "accent_color"),
            name => {
                let accent =
                    accent::named(name).ok_or_else(|| format!("there is no accent {name}"))?;
                let control = accent.light.control;
                malaysia_config::store(APPEARANCE, "wallpaper_accent", false).and(
                    malaysia_config::store(
                        APPEARANCE,
                        "accent_color",
                        [control.r, control.g, control.b].map(f64::from).to_vec(),
                    ),
                )
            }
        },
        "do_not_disturb" => {
            let on = switch(arguments, "value")?;
            return told(session().and_then(|bus| do_not_disturb::store(&bus, on)));
        }
        "low_power" => return told(set_low_power(switch(arguments, "value")?)),
        "night_shift" => {
            let on = switch(arguments, "value")?;
            let (minute, now) = local_minute();
            let ends = Displays::load().night_shift.schedule_end(minute, now);
            Displays::store_night_shift("manual-on", on)
                .and(Displays::store_night_shift("manual-until", ends))
        }
        "reduce_motion" => {
            malaysia_config::store(APPEARANCE, "reduced_motion", switch(arguments, "value")?)
        }
        "reduce_transparency" => malaysia_config::store(
            APPEARANCE,
            "reduce_transparency",
            switch(arguments, "value")?,
        ),
        other => return Err(format!("there is no mode named {other}")),
    };
    stored.map_err(|error| error.to_string())
}

fn set_low_power(on: bool) -> zbus::Result<()> {
    let bus = system()?;
    let (supply, profiles) = (power::read_supply(&bus)?, power::read_profiles(&bus)?);
    if !profiles.power_saver {
        return Err(zbus::Error::Failure(
            "this computer has no Low Power Mode".into(),
        ));
    }
    match battery::low_power_profile(on, supply.on_battery, &profiles.active) {
        Some(profile) => power::set_profile(&bus, profile),
        None => Ok(()),
    }
}

fn hundredths(level: f32) -> f64 {
    (f64::from(level) * 100.0).round() / 100.0
}

fn services() -> Value {
    let bus = system().ok();
    let wifi = bus
        .as_ref()
        .and_then(|bus| nm::now(bus).ok())
        .filter(|nm| nm.wifi.is_some())
        .map(|nm| {
            let connected = nm.current.filter(|current| current.link == Link::Connected);
            json!({"on": nm.wifi_enabled, "network": connected.map(|current| current.network.name)})
        });
    let bluetooth = bus
        .as_ref()
        .and_then(|bus| bluez::read(bus).ok())
        .filter(|bluetooth| bluetooth.adapter.is_some())
        .map(|bluetooth| {
            let connected = bluetooth.devices.iter().filter(|device| device.connected);
            let connected: Vec<&str> = connected.map(|device| device.name.as_str()).collect();
            json!({"on": bluetooth.powered, "connected": connected})
        });
    let volume = match sound::read() {
        Feed::Ready(volume) => Some(volume),
        _ => None,
    };
    let brightness = control_center::backlight()
        .map(|backlight| hundredths(backlight.level as f32 / backlight.max as f32));
    json!({
        "wifi": wifi,
        "bluetooth": bluetooth,
        "volume": volume.map(|volume| hundredths(volume.level)),
        "muted": volume.map(|volume| volume.muted),
        "brightness": brightness,
    })
}

fn level(arguments: &Value) -> Result<f64, String> {
    Some(number(arguments, "value")?)
        .filter(|level| (0.0..=1.0).contains(level))
        .ok_or_else(|| "value must be from 0 to 1".to_owned())
}

fn set_service(service: &str, arguments: &Value) -> Result<(), String> {
    match service {
        "wifi" => {
            let on = switch(arguments, "value")?;
            told(system().and_then(|bus| nm::set_wifi_enabled(&bus, on)))
        }
        "bluetooth" => {
            let on = switch(arguments, "value")?;
            told(system().and_then(|bus| {
                let adapter = bluez::read(&bus)?.adapter;
                let adapter =
                    adapter.ok_or(zbus::Error::Failure("there is no Bluetooth".into()))?;
                bluez::power(&bus, &adapter, on)
            }))
        }
        "volume" => {
            sound::set_volume(level(arguments)? as f32);
            Ok(())
        }
        "muted" => {
            sound::set_muted(switch(arguments, "value")?);
            Ok(())
        }
        "brightness" => {
            let level = level(arguments)?;
            let backlight = control_center::backlight()
                .ok_or_else(|| "this display's brightness cannot be set".to_owned())?;
            let wanted = (level * f64::from(backlight.max)).round() as u32;
            told(control_center::store_brightness(
                backlight.subsystem,
                &backlight.name,
                wanted,
            ))
        }
        other => Err(format!("there is no service named {other}")),
    }
}

fn listed() -> Result<Vec<Listed>, String> {
    told(call(CENTER, CENTER_PATH, "List", &())?.body().deserialize())
}

fn notifications() -> Result<Value, String> {
    let listed: Vec<Value> = listed()?
        .into_iter()
        .map(|(id, app, app_name, title, body, posted)| {
            json!({"id": id, "app": app, "app_name": app_name, "title": title, "body": body, "posted": posted})
        })
        .collect();
    Ok(json!({"notifications": listed}))
}

fn dismiss(arguments: &Value) -> Result<Value, String> {
    let id = arguments["id"]
        .as_u64()
        .and_then(|id| u32::try_from(id).ok())
        .ok_or_else(|| "id must be a notification's id".to_owned())?;
    if !listed()?.iter().any(|kept| kept.0 == id) {
        return Err(format!(
            "there is no notification {id}; list_notifications gives the ids"
        ));
    }
    call(CENTER, CENTER_PATH, "Dismiss", &(id,))?;
    notifications()
}

fn post(title: &str, body: &str) -> Result<Value, String> {
    let sender = tr!("agent-notification-sender").to_string();
    let hints: HashMap<&str, zvariant::Value> = HashMap::new();
    let notify = (
        sender,
        0u32,
        "",
        title,
        body,
        Vec::<&str>::new(),
        hints,
        -1i32,
    );
    let id: u32 = told(
        call(FDO_NAME, FDO_PATH, "Notify", &notify)?
            .body()
            .deserialize(),
    )?;
    Ok(json!({"id": id}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_valid_name_and_schema() {
        assert!(TOOLS.iter().all(Tool::valid));
    }
}
