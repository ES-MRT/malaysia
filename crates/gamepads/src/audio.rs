use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use config::Device;

use crate::Kind;
use crate::devices::Controller;

const ATTEMPTS: u32 = 10;
const RETRY: Duration = Duration::from_secs(1);

pub fn apply(controller: &Controller, device: &Device) {
    let (nodes, setting, value) = match controller.kind {
        Kind::DualShock4 => (
            "sinks",
            "set-sink-volume",
            format!("{:.0}%", device.speaker * 100.0),
        ),
        Kind::DualSense => (
            "sources",
            "set-source-mute",
            u8::from(!device.microphone).to_string(),
        ),
        _ => return,
    };
    let sysfs = controller.main.sysfs.clone();
    thread::spawn(move || {
        for _ in 0..ATTEMPTS {
            if reached(nodes, setting, &sysfs, &value) {
                return;
            }
            thread::sleep(RETRY);
        }
    });
}

fn reached(nodes: &str, setting: &str, sysfs: &str, value: &str) -> bool {
    let Some(listed) = pactl(&["list", nodes]) else {
        return true;
    };
    let names = nodes_beside(&listed, sysfs);
    for name in &names {
        pactl(&[setting, name, value]);
    }
    !names.is_empty()
}

fn pactl(args: &[&str]) -> Option<String> {
    let output = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn nodes_beside<'a>(listed: &'a str, input_sysfs: &str) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut name = "";
    for line in listed.lines().map(str::trim) {
        if let Some(found) = line.strip_prefix("Name: ") {
            name = found;
        } else if let Some(card) = line
            .strip_prefix("sysfs.path = \"")
            .and_then(|path| path.strip_suffix('"'))
            && !name.ends_with(".monitor")
            && same_usb_device(card, input_sysfs)
        {
            names.push(name);
        }
    }
    names
}

fn same_usb_device(card: &str, input: &str) -> bool {
    card.rsplitn(4, '/')
        .nth(3)
        .is_some_and(|device| input.starts_with(&format!("{device}/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCES: &str = "Source #52\n\tState: SUSPENDED\n\tName: alsa_output.usb-Sony_Interactive_Entertainment_DualSense_Wireless_Controller-00.analog-surround-40.monitor\n\tProperties:\n\t\tsysfs.path = \"/devices/pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.0/sound/card2\"\nSource #53\n\tName: alsa_input.usb-Sony_Interactive_Entertainment_DualSense_Wireless_Controller-00.analog-stereo\n\tProperties:\n\t\tsysfs.path = \"/devices/pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.0/sound/card2\"\nSource #54\n\tName: alsa_input.usb-Logitech_Webcam-02.mono-fallback\n\tProperties:\n\t\tsysfs.path = \"/devices/pci0000:00/0000:00:14.0/usb1/1-1/1-1:1.2/sound/card3\"\n";

    #[test]
    fn a_controller_reaches_the_inputs_of_its_own_usb_device_and_not_their_monitors_or_another_device()
     {
        let wired =
            "/devices/pci0000:00/0000:00:14.0/usb1/1-4/1-4:1.3/0003:054C:0CE6.0007/input/input31";
        assert_eq!(
            nodes_beside(SOURCES, wired),
            [
                "alsa_input.usb-Sony_Interactive_Entertainment_DualSense_Wireless_Controller-00.analog-stereo"
            ]
        );
        let on_bluetooth = "/devices/virtual/misc/uhid/0005:054C:0CE6.0004/input/input21";
        assert!(nodes_beside(SOURCES, on_bluetooth).is_empty());
        let next_port =
            "/devices/pci0000:00/0000:00:14.0/usb1/1-41/1-41:1.3/0003:054C:0CE6.0008/input/input40";
        assert!(nodes_beside(SOURCES, next_port).is_empty());
    }
}
