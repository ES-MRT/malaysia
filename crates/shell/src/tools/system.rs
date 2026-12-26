use serde_json::Value;
use tools::{Effect, Provider, Tool, answer, text};

use super::{devices, units};

pub(super) const NAME: &str = "org.malaysia.System.Tools";

macro_rules! scope {
    () => {
        r#""scope": {"type": "string", "enum": ["user", "system"], "description": "user: the person's own services, run by their login. system: the computer's services; changing one needs an administrator's approval through polkit, and fails when no approval dialog can be shown."}"#
    };
}

macro_rules! service {
    () => {
        r#""service": {"type": "string", "description": "The service's unit name, as list_services gives it, such as syncthing.service."}"#
    };
}

pub(super) const TOOLS: &[Tool] = &[
    Tool {
        name: "list_backlights",
        title: "List backlights",
        description: "Lists the lights this computer can dim: each display's backlight, a monitor's own brightness included (kind display), and the keyboard's backlight (kind keyboard), with backlight (the name set_backlight takes) and level, from 0 (off) to 1 (brightest). The menu bar's brightness slider changes the main display.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_backlight",
        title: "Set a backlight",
        description: "Sets one backlight's level, from 0 (off) to 1 (brightest), as the brightness keys do. A display at 0 may look off. Returns every backlight.",
        properties: r#"{"backlight": {"type": "string", "description": "The backlight's name, as list_backlights gives it."}, "value": {"type": "number", "minimum": 0, "maximum": 1}}"#,
        required: &["backlight", "value"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_audio_devices",
        title: "List sound devices",
        description: "Lists the sound outputs (speakers, headphones, HDMI) and inputs (microphones), each with device (the name set_audio_device takes), label, volume from 0 to 1, muted, and default (the one apps use). The menu bar's volume is the default output's. Reads nothing when the sound server cannot be reached.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_audio_device",
        title: "Change a sound device",
        description: "Changes one sound output or input: its volume from 0 to 1, whether it is muted, or makes it the default that apps play to or record from. Give only what should change. Returns every device.",
        properties: r#"{"device": {"type": "string", "description": "The device's name, as list_audio_devices gives it."}, "volume": {"type": "number", "minimum": 0, "maximum": 1}, "muted": {"type": "boolean"}, "default": {"type": "boolean", "const": true, "description": "true makes it the default device of its kind."}}"#,
        required: &["device"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_media_players",
        title: "List media players",
        description: "Lists the apps that play music or video and can be controlled (MPRIS players; the menu bar's Now Playing shows the one playing): player (the id control_media_player takes, which names the app, such as org.mpris.MediaPlayer2.spotify), status (Playing, Paused or Stopped), title (the app's name when the track has none), artist, and position and length in seconds.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "control_media_player",
        title: "Control a media player",
        description: "Plays, pauses, stops, skips to the next or previous track, or seeks by a number of seconds (negative goes back), as the media keys do. Returns the player afterwards; a player may take a moment to show the change.",
        properties: r#"{"player": {"type": "string", "description": "The player's id, as list_media_players gives it."}, "action": {"type": "string", "enum": ["play", "pause", "play_pause", "stop", "next", "previous", "seek"]}, "seconds": {"type": "number", "description": "For seek: how far to move, in seconds."}}"#,
        required: &["player", "action"],
        effect: Effect::Acts,
    },
    Tool {
        name: "get_power",
        title: "Read power",
        description: "Reads the power supply: on_battery (false means plugged in), battery (percentage, state, and seconds_to_empty or seconds_to_full, 0 when unknown; null without a battery), profile (the power profile in use) and profiles (the ones set_power_profile takes: power-saver, balanced, performance, as this computer offers them).",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_power_profile",
        title: "Set the power profile",
        description: "Chooses the power profile: power-saver saves battery and runs slower, balanced is the usual one, performance runs fastest and uses the most energy. Returns the power supply.",
        properties: r#"{"profile": {"type": "string", "description": "A profile from get_power's profiles."}}"#,
        required: &["profile"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_networks",
        title: "List networks",
        description: "Reads the network: wifi_on, the Wi-Fi network in use (current, null when none), the Wi-Fi networks in range with bars (1 to 3), locked (needs a password) and known (joined before, so connect_wifi can join it), and the VPNs set up on this computer with connected.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "connect_wifi",
        title: "Join a Wi-Fi network",
        description: "Joins a Wi-Fi network in range that this computer has joined before, with the password it saved. Networks it has never joined need the person to type the password in the menu bar's Wi-Fi menu. The connection takes a few seconds; list_networks shows it.",
        properties: r#"{"network": {"type": "string", "description": "The network's name, as list_networks gives it."}}"#,
        required: &["network"],
        effect: Effect::Acts,
    },
    Tool {
        name: "set_vpn",
        title: "Connect or disconnect a VPN",
        description: "Connects or disconnects a VPN set up on this computer. Disconnecting sends traffic over the plain network again. A VPN that asks for a password or a code shows its own prompt.",
        properties: r#"{"vpn": {"type": "string", "description": "The VPN's name, as list_networks gives it."}, "connected": {"type": "boolean"}}"#,
        required: &["vpn", "connected"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_bluetooth_devices",
        title: "List Bluetooth devices",
        description: "Lists the Bluetooth devices paired with this computer: device (the id set_bluetooth_device takes), name, kind (such as audio-headphones or input-mouse), connected and battery (percent, or null). Pairing a new device is done by the person in the menu bar's Bluetooth menu.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "set_bluetooth_device",
        title: "Connect or disconnect a Bluetooth device",
        description: "Connects or disconnects a paired Bluetooth device, such as headphones or a keyboard. Disconnecting a keyboard or mouse leaves the person without it until they connect it again. Returns the paired devices.",
        properties: r#"{"device": {"type": "string", "description": "The device's id, as list_bluetooth_devices gives it."}, "connected": {"type": "boolean"}}"#,
        required: &["device", "connected"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_disks",
        title: "List removable disks",
        description: "Lists the disks and partitions that are not part of the system (USB drives, SD cards, external disks): disk (the device path the other disk tools take), label, filesystem, size in bytes, mount_points (the folders where its files are, empty when not mounted) and ejectable.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "mount_disk",
        title: "Mount a disk",
        description: "Mounts a disk from list_disks so its files can be opened, and returns the folder where they are. Some disks need an administrator's approval through polkit, and fail when no approval dialog can be shown.",
        properties: r#"{"disk": {"type": "string", "description": "The disk, as list_disks gives it."}}"#,
        required: &["disk"],
        effect: Effect::Acts,
    },
    Tool {
        name: "unmount_disk",
        title: "Unmount a disk",
        description: "Unmounts a disk so it can be removed safely: its files can no longer be opened until it is mounted again. It fails while an app has a file on it open; nothing on the disk is deleted.",
        properties: r#"{"disk": {"type": "string", "description": "The disk, as list_disks gives it."}}"#,
        required: &["disk"],
        effect: Effect::Acts,
    },
    Tool {
        name: "eject_disk",
        title: "Eject a disk",
        description: "Unmounts a disk and every other disk on the same drive, then powers off or ejects that drive, as the Eject button does, so it can be unplugged. It fails while an app has a file on it open; nothing on the disk is deleted.",
        properties: r#"{"disk": {"type": "string", "description": "The disk, as list_disks gives it."}}"#,
        required: &["disk"],
        effect: Effect::Acts,
    },
    Tool {
        name: "list_printers",
        title: "List printers",
        description: "Lists the printers set up on this computer through CUPS: printer, state (idle, printing or disabled) and default. Changes nothing; printing is done from an app's Print command.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "list_services",
        title: "List services",
        description: "Lists the background services that systemd runs: service (the unit name), description, active (active, inactive, failed, activating…), sub (running, exited, dead…) and enabled (enabled starts it at login or boot; disabled, static and others do not). Services that are installed but not loaded are listed as inactive.",
        properties: concat!("{", scope!(), "}"),
        required: &["scope"],
        effect: Effect::Reads,
    },
    Tool {
        name: "service_status",
        title: "Read a service's status",
        description: "Reads one service: description, loaded (not-found when there is no such service), active, sub, enabled, main_pid (0 when not running), result (success, or why it last failed) and the last lines of its log, newest last.",
        properties: concat!(
            "{",
            scope!(),
            ", ",
            service!(),
            r#", "lines": {"type": "integer", "minimum": 0, "maximum": 100, "description": "How many log lines to read; 20 when left out."}}"#
        ),
        required: &["scope", "service"],
        effect: Effect::Reads,
    },
    Tool {
        name: "start_service",
        title: "Start a service",
        description: "Starts a service now, until it stops or the computer restarts; enable_service makes it start every time. Returns its status right after, which may still say activating.",
        properties: concat!("{", scope!(), ", ", service!(), "}"),
        required: &["scope", "service"],
        effect: Effect::Acts,
    },
    Tool {
        name: "stop_service",
        title: "Stop a service",
        description: "Stops a running service: whatever it was doing ends, and work it had not saved may be lost. It may start again at the next login or boot if it is enabled. Services that end the session or power off the computer are refused. Returns its status.",
        properties: concat!("{", scope!(), ", ", service!(), "}"),
        required: &["scope", "service"],
        effect: Effect::Destroys,
    },
    Tool {
        name: "restart_service",
        title: "Restart a service",
        description: "Stops a service and starts it again, which ends what it was doing. Services that end the session or power off the computer are refused. Returns its status.",
        properties: concat!("{", scope!(), ", ", service!(), "}"),
        required: &["scope", "service"],
        effect: Effect::Destroys,
    },
    Tool {
        name: "enable_service",
        title: "Enable a service",
        description: "Makes a service start by itself at every login (user) or boot (system). It does not start it now; start_service does. Returns its status.",
        properties: concat!("{", scope!(), ", ", service!(), "}"),
        required: &["scope", "service"],
        effect: Effect::Sets,
    },
    Tool {
        name: "disable_service",
        title: "Disable a service",
        description: "Stops a service from starting by itself at login or boot; it keeps running now until it is stopped. What needs it may stop working after the next restart. Services that end the session or power off the computer are refused. Returns its status.",
        properties: concat!("{", scope!(), ", ", service!(), "}"),
        required: &["scope", "service"],
        effect: Effect::Destroys,
    },
];

pub(super) fn called(tool: &str, arguments: &Value) -> Result<Value, String> {
    match tool {
        "list_backlights" => Ok(devices::backlights()),
        "set_backlight" => devices::set_backlight(arguments),
        "list_audio_devices" => Ok(devices::audio()),
        "set_audio_device" => devices::set_audio(arguments),
        "list_media_players" => devices::players(),
        "control_media_player" => devices::control_player(arguments),
        "get_power" => devices::power(),
        "set_power_profile" => devices::set_profile(text(arguments, "profile")?),
        "list_networks" => devices::networks(),
        "connect_wifi" => devices::connect_wifi(text(arguments, "network")?),
        "set_vpn" => devices::set_vpn(arguments),
        "list_bluetooth_devices" => devices::bluetooth(),
        "set_bluetooth_device" => devices::set_bluetooth(arguments),
        "list_disks" => devices::disks(),
        "mount_disk" | "unmount_disk" | "eject_disk" => {
            devices::change_disk(tool, text(arguments, "disk")?)
        }
        "list_printers" => devices::printers(),
        _ => units::called(tool, arguments),
    }
}

pub(super) fn provider() -> Provider {
    Provider::new("org.malaysia.System", TOOLS, |call| {
        std::thread::spawn(move || {
            let _ = call.answer.send(answer(called(call.tool, &call.arguments)));
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_system_tool_has_a_valid_name_and_schema() {
        assert!(TOOLS.iter().all(Tool::valid));
    }
}
