use config::{DOMAINS, Domain, value_at};
use ctappearance::config_dir;
use ctappearance::preferences::{Setting, ValueKind, files};
use serde_json::{Value, json};
use tools::{Effect, Provider, Tool, answer, text};

pub const NAME: &str = "org.malaysia.Settings.Tools";

const PANE: &str = r#"{"pane": {"type": "string", "enum": ["wifi", "bluetooth", "network", "vpn", "energy", "general", "general-about", "software-update", "general-storage", "general-date-time", "general-language", "general-login-items", "accessibility", "accessibility-display", "accessibility-text-size", "accessibility-zoom", "accessibility-motion", "accessibility-keyboard", "accessibility-pointer", "accessibility-shortcut", "accessibility-freedesktop", "appearance", "menubar", "desktop-dock", "desktop-dock-tiling", "desktop-dock-tiling-rules", "wallpaper", "graphics", "graphics-card", "graphics-driver", "displays", "screen-mirroring", "assistant", "assistant-apps", "assistant-ai-apps", "haibara", "notifications", "sound", "sound-enhancements", "focus", "screen-time", "screen-time-usage", "screen-time-downtime", "screen-time-limits", "screen-time-always-allowed", "lock-screen", "privacy", "privacy-location", "privacy-camera", "privacy-screen-recording", "privacy-screenshots", "privacy-remote-control", "privacy-background", "privacy-notifications", "privacy-wallpaper", "password", "users", "account", "account-personal", "account-security", "internet-accounts", "internet-accounts-add", "game-mode", "keyboard", "mouse", "mouse-device", "trackpad", "game-controllers", "game-controllers-controller", "game-controllers-wheel", "game-controllers-kinds", "printers"]}}"#;

const TOOLS: &[Tool] = &[
    Tool {
        name: "list_settings",
        title: "List settings",
        description: "Lists the settings of the Malaysia desktop, what System Settings changes, by domain (accessibility, appearance, control-center, displays, dock, energy, expansion, focus, game-controllers, game-mode, haibara, internet-accounts, keyboard, lock-screen, logs, menubar, mouse, notifications, other-desktops, printing, screen-frame, screen-time, screenshot, software-update, sound, stage-manager, tiling, trackpad, wallpaper, widgets, wifi). Each has: domain, key, type (boolean, number, integer, choice, text, color as [red, green, blue] from 0 to 1, list or table), minimum and maximum for numbers, choices for a choice, default, value (the current one), writable, and a description of what it does. Give domain to list one domain only. Read here before set_setting.",
        properties: r#"{"domain": {"type": "string", "description": "Only this domain's settings."}}"#,
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "get_setting",
        title: "Read a setting",
        description: "Reads one setting of the Malaysia desktop: its current value and its default. domain and key are as list_settings gives them; a key with a dot is inside a group (night-shift.warmth).",
        properties: r#"{"domain": {"type": "string"}, "key": {"type": "string"}}"#,
        required: &["domain", "key"],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_setting",
        title: "Change a setting",
        description: "Changes one setting of the Malaysia desktop, as System Settings does: it is checked against its type and range, saved, and every part of the desktop applies it at once. value is JSON of the setting's type (true, 0.5, \"dark\", [0.2, 0.4, 1.0], a list or an object); null puts the default back. Settings that are not writable are refused. Returns the setting's new value.",
        properties: r#"{"domain": {"type": "string"}, "key": {"type": "string"}, "value": {"description": "The new value, of the setting's type; null for its default."}}"#,
        required: &["domain", "key", "value"],
        effect: Effect::Sets,
    },
    Tool {
        name: "open_settings_pane",
        title: "Open a System Settings pane",
        description: "Opens System Settings on one pane in front of the person on screen, to show them a setting or let them change what no tool changes (joining a Wi-Fi network, pairing a Bluetooth device, arranging displays).",
        properties: PANE,
        required: &["pane"],
        effect: Effect::Acts,
    },
];

pub fn provider() -> Provider {
    Provider::new(tools::SETTINGS_APP, TOOLS, |call| {
        let _ = call.answer.send(answer(called(call.tool, &call.arguments)));
    })
}

fn called(tool: &str, arguments: &Value) -> Result<Value, String> {
    match tool {
        "list_settings" => list(arguments),
        "get_setting" => {
            let (domain, setting) = setting_argument(arguments)?;
            Ok(described(
                domain,
                setting,
                &read_and_stored(domain),
                &domain.defaults(),
            ))
        }
        "set_setting" => set(arguments),
        "open_settings_pane" => open_pane(text(arguments, "pane")?),
        _ => Err(format!("there is no tool named {tool}")),
    }
}

fn read_and_stored(domain: &Domain) -> [toml::Table; 2] {
    let stored = files::table(&config_dir(), domain.name).unwrap_or_default();
    [domain.read(stored.clone()), stored]
}

fn list(arguments: &Value) -> Result<Value, String> {
    let only = arguments
        .get("domain")
        .map(|_| text(arguments, "domain"))
        .transpose()?;
    if let Some(name) = only {
        domain_argument(name)?;
    }
    let settings: Vec<Value> = DOMAINS
        .iter()
        .filter(|domain| only.is_none_or(|name| domain.name == name))
        .flat_map(|domain| {
            let (tables, defaults) = (read_and_stored(domain), domain.defaults());
            domain
                .settings
                .iter()
                .map(move |setting| described(domain, setting, &tables, &defaults))
        })
        .collect();
    Ok(json!({"settings": settings}))
}

fn described(
    domain: &Domain,
    setting: &Setting,
    [read, stored]: &[toml::Table; 2],
    defaults: &toml::Table,
) -> Value {
    let mut described = json!({
        "domain": domain.name,
        "key": setting.key,
        "type": kind_name(setting.kind),
        "default": value_at(defaults, setting.key),
        "value": domain.current(setting, read, stored, defaults),
        "writable": setting.writable,
        "description": setting.summary,
    });
    match setting.kind {
        ValueKind::Number(minimum, maximum) => {
            described["minimum"] = minimum.into();
            described["maximum"] = maximum.into();
        }
        ValueKind::Integer(minimum, maximum) => {
            described["minimum"] = minimum.into();
            described["maximum"] = maximum.into();
        }
        ValueKind::Choice(choices) => described["choices"] = choices.into(),
        _ => {}
    }
    described
}

fn kind_name(kind: ValueKind) -> &'static str {
    match kind {
        ValueKind::Switch => "boolean",
        ValueKind::Number(..) => "number",
        ValueKind::Integer(..) => "integer",
        ValueKind::Choice(_) => "choice",
        ValueKind::Text => "text",
        ValueKind::Color => "color",
        ValueKind::List => "list",
        ValueKind::Table => "table",
    }
}

fn domain_argument(name: &str) -> Result<&'static Domain, String> {
    Domain::named(name)
        .ok_or_else(|| format!("there is no settings domain {name}; list_settings gives them"))
}

fn setting_argument(arguments: &Value) -> Result<(&'static Domain, &'static Setting), String> {
    let domain = domain_argument(text(arguments, "domain")?)?;
    Ok((domain, domain.setting(text(arguments, "key")?)?))
}

fn set(arguments: &Value) -> Result<Value, String> {
    let (domain, setting) = setting_argument(arguments)?;
    let value = match &arguments["value"] {
        Value::Null => None,
        given => Some(
            toml::Value::try_from(given)
                .map_err(|error| format!("{given} cannot be saved: {error}"))?,
        ),
    };
    domain.check(setting.key, value.as_ref())?;
    let written = match value {
        Some(value) => files::write(&config_dir(), domain.name, setting.key, value),
        None => files::delete(&config_dir(), domain.name, setting.key),
    };
    written.map_err(|error| error.to_string())?;
    Ok(described(
        domain,
        setting,
        &read_and_stored(domain),
        &domain.defaults(),
    ))
}

fn panes() -> Vec<String> {
    let schema: Value = serde_json::from_str(PANE).unwrap_or_default();
    serde_json::from_value(schema["pane"]["enum"].clone()).unwrap_or_default()
}

fn open_pane(pane: &str) -> Result<Value, String> {
    if !panes().iter().any(|known| known == pane) {
        return Err(format!(
            "there is no pane {pane}; the schema of open_settings_pane lists them"
        ));
    }
    let mut settings = match std::env::var_os("WAYLAND_DISPLAY") {
        Some(_) => std::process::Command::new("malaysia-settings"),
        None => {
            let mut in_the_session = std::process::Command::new("systemd-run");
            in_the_session.args(["--user", "--collect", "--quiet", "--", "malaysia-settings"]);
            in_the_session
        }
    };
    let mut opened = settings
        .arg(format!("x-malaysia-settings:{pane}"))
        .spawn()
        .map_err(|error| format!("System Settings did not open: {error}"))?;
    std::thread::spawn(move || opened.wait());
    Ok(json!({"opened": pane}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_name_mcp_accepts_and_a_schema_with_its_required_arguments() {
        assert!(TOOLS.iter().all(Tool::valid));
    }

    #[test]
    fn list_settings_names_every_domain() {
        let listed = TOOLS[0]
            .description
            .split_once("by domain (")
            .and_then(|(_, rest)| rest.split_once(')'))
            .map(|(domains, _)| domains);
        let domains = DOMAINS.map(|domain| domain.name).join(", ");
        assert_eq!(listed, Some(domains.as_str()));
    }
}
