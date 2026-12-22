use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use cursetools::bus::{Feed, SETTLE};
use futures_channel::mpsc::UnboundedSender;

const SINK: &str = "@DEFAULT_SINK@";
const RESUBSCRIBE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Volume {
    pub(crate) level: f32,
    pub(crate) muted: bool,
    pub(super) playing: bool,
}

const VOLUME_EVENTS: [&str; 3] = [" sink ", " sink-input ", " server "];
const RECORDING_EVENTS: [&str; 1] = [" source-output "];

pub(super) fn watch(
    volume: UnboundedSender<Feed<Volume>>,
    recording: UnboundedSender<Feed<Vec<String>>>,
) {
    while follow(&volume, &recording) {
        std::thread::sleep(RESUBSCRIBE);
    }
}

fn follow(
    volume: &UnboundedSender<Feed<Volume>>,
    recording: &UnboundedSender<Feed<Vec<String>>>,
) -> bool {
    let events = pactl_command()
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut events) = events else {
        let _ = volume.unbounded_send(Feed::Missing);
        let _ = recording.unbounded_send(Feed::Missing);
        return false;
    };
    let Some(lines) = events.stdout.take() else {
        return false;
    };
    let (changed, changes) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(lines).lines().map_while(Result::ok) {
            let kinds = (
                VOLUME_EVENTS.iter().any(|kind| line.contains(kind)),
                RECORDING_EVENTS.iter().any(|kind| line.contains(kind)),
            );
            if kinds != (false, false) && changed.send(kinds).is_err() {
                break;
            }
        }
    });
    let send = |(volume_changed, recording_changed): (bool, bool)| {
        (!volume_changed || volume.unbounded_send(read()).is_ok())
            && (!recording_changed || recording.unbounded_send(read_recording()).is_ok())
    };
    let mut followed = send((true, true));
    while followed && let Ok(mut kinds) = changes.recv() {
        std::thread::sleep(SETTLE);
        while let Ok(more) = changes.try_recv() {
            kinds = (kinds.0 || more.0, kinds.1 || more.1);
        }
        followed = send(kinds);
    }
    let _ = events.kill();
    let _ = events.wait();
    followed
        && volume.unbounded_send(Feed::Missing).is_ok()
        && recording.unbounded_send(Feed::Missing).is_ok()
}

fn pactl_command() -> Command {
    let mut command = Command::new("pactl");
    command.env("LC_ALL", "C");
    command
}

pub(crate) fn pactl(args: &[&str]) -> Option<String> {
    let output = pactl_command()
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn read() -> Feed<Volume> {
    let volume = || {
        let volume = pactl(&["get-sink-volume", SINK])?;
        let muted = pactl(&["get-sink-mute", SINK])?;
        Some(Volume {
            level: first_percent(&volume)? / 100.0,
            muted: muted.trim().ends_with("yes"),
            playing: pactl(&["list", "short", "sink-inputs"])
                .is_some_and(|inputs| !inputs.trim().is_empty()),
        })
    };
    volume().map_or(Feed::Missing, Feed::Ready)
}

fn read_recording() -> Feed<Vec<String>> {
    pactl(&["list", "source-outputs"]).map_or(Feed::Missing, |listing| {
        Feed::Ready(recording_apps(&listing))
    })
}

fn recording_apps(listing: &str) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for app in listing.lines().filter_map(|line| {
        line.trim()
            .strip_prefix("application.name = \"")?
            .strip_suffix('"')
    }) {
        if !apps.iter().any(|seen| seen == app) {
            apps.push(app.to_owned());
        }
    }
    apps
}

fn first_percent(volume: &str) -> Option<f32> {
    volume
        .split_whitespace()
        .find_map(|word| word.strip_suffix('%')?.parse().ok())
}

const WAVE_CENTRE: f32 = 10.4;
const WAVE_RADII: [f32; 3] = [3.0, 5.6, 8.2];
const WAVE_COS: f32 = 0.766;
const WAVE_SIN: f32 = 0.643;
const UNLIT: f32 = 0.25;

pub(super) fn speaker_glyph(volume: Volume) -> String {
    let waves: String = match volume.muted {
        true => r#"<path d="M4.2 4.2 17.8 17.8"/>"#.to_owned(),
        false => WAVE_RADII
            .iter()
            .enumerate()
            .map(|(index, radius)| {
                let lit = volume.level > index as f32 / WAVE_RADII.len() as f32;
                let opacity = if lit { 1.0 } else { UNLIT };
                let x = WAVE_CENTRE + radius * WAVE_COS;
                let (top, bottom) = (11.0 - radius * WAVE_SIN, 11.0 + radius * WAVE_SIN);
                format!(
                    r#"<path stroke-opacity="{opacity}" d="M{x:.2} {top:.2}A{radius} {radius} 0 0 1 {x:.2} {bottom:.2}"/>"#
                )
            })
            .collect(),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 22 22"><path fill="currentColor" d="M5.4 8.9h2.2l3.6-3.1v10.4l-3.6-3.1H5.4a.8.8 0 0 1-.8-.8V9.7a.8.8 0 0 1 .8-.8Z"/><g fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round">{waves}</g></svg>"#
    )
}

pub(super) fn set_level(level: f32) {
    static LEVELS: OnceLock<Sender<f32>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let (levels, wanted) = channel::<f32>();
        std::thread::spawn(move || {
            while let Ok(mut level) = wanted.recv() {
                while let Ok(newer) = wanted.try_recv() {
                    level = newer;
                }
                set_volume(level);
            }
        });
        levels
    });
    let _ = levels.send(level);
}

pub(crate) fn set_volume(level: f32) {
    let percent = format!("{}%", (level.clamp(0.0, 1.0) * 100.0).round());
    pactl_status(&["set-sink-volume", SINK, &percent]);
}

pub(crate) fn set_muted(muted: bool) {
    pactl_status(&["set-sink-mute", SINK, if muted { "1" } else { "0" }]);
}

pub(super) fn toggle_mute() {
    std::thread::spawn(|| pactl_status(&["set-sink-mute", SINK, "toggle"]));
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Output {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) current: bool,
    pub(crate) level: f32,
    pub(crate) muted: bool,
}

pub(crate) fn outputs() -> Vec<Output> {
    devices("sinks", "get-default-sink")
}

pub(crate) fn inputs() -> Vec<Output> {
    let mut inputs = devices("sources", "get-default-source");
    inputs.retain(|input| !input.name.ends_with(".monitor"));
    inputs
}

fn devices(kind: &str, default: &str) -> Vec<Output> {
    let current = pactl(&[default]).unwrap_or_default();
    pactl(&["list", kind]).map_or_else(Vec::new, |listed| listed_devices(&listed, current.trim()))
}

fn listed_devices(listed: &str, current: &str) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    let mut name = None;
    for line in listed.lines().map(str::trim) {
        if let Some(found) = line.strip_prefix("Name: ") {
            name = Some(found);
        } else if let Some(label) = line.strip_prefix("Description: ")
            && let Some(name) = name.take()
        {
            outputs.push(Output {
                name: name.to_owned(),
                label: label.to_owned(),
                current: name == current,
                level: 0.0,
                muted: false,
            });
        } else if let Some(output) = outputs.last_mut() {
            if let Some(muted) = line.strip_prefix("Mute: ") {
                output.muted = muted == "yes";
            } else if let Some(volume) = line.strip_prefix("Volume: ") {
                output.level = first_percent(volume).unwrap_or_default() / 100.0;
            }
        }
    }
    outputs
}

pub(super) fn set_output(name: String) {
    std::thread::spawn(move || pactl_status(&["set-default-sink", &name]));
}

fn pactl_status(args: &[&str]) {
    if let Err(error) = pactl_command().args(args).status() {
        eprintln!("the volume was not changed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_device_pactl_lists_is_named_by_its_description_with_its_volume_and_mute_and_the_default_is_current()
     {
        let listed = "Sink #0\n\tState: RUNNING\n\tName: speakers\n\tDescription: Speakers\n\tDriver: x\n\tMute: yes\n\tVolume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40% / -23.88 dB\n\tBase Volume: 65536 / 100% / 0.00 dB\nSink #1\n\tName: hdmi\n\tDescription: HDMI\n";
        let outputs = listed_devices(listed, "hdmi");
        let shown: Vec<(&str, &str, bool, f32, bool)> = outputs
            .iter()
            .map(|output| {
                let (name, label) = (output.name.as_str(), output.label.as_str());
                (name, label, output.current, output.level, output.muted)
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("speakers", "Speakers", false, 0.4, true),
                ("hdmi", "HDMI", true, 0.0, false)
            ]
        );
    }

    #[test]
    fn the_volume_is_the_first_channel_percentage_pactl_prints() {
        let printed = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40% / -23.88 dB\n        balance 0.00";
        assert_eq!(first_percent(printed), Some(40.0));
        assert_eq!(first_percent("Volume: none"), None);
    }

    #[test]
    fn the_recording_apps_are_each_source_output_application_name_once_in_order() {
        let listing = "Source Output #7\n\tProperties:\n\t\tapplication.name = \"Boom 3D\"\n\t\tmedia.name = \"mic\"\nSource Output #9\n\tProperties:\n\t\tapplication.name = \"Claude\"\nSource Output #10\n\tProperties:\n\t\tapplication.name = \"Boom 3D\"\n";
        assert_eq!(recording_apps(listing), ["Boom 3D", "Claude"]);
        assert!(recording_apps("").is_empty());
    }

    #[test]
    fn the_speaker_lights_one_wave_per_third_of_the_volume_and_shows_a_slash_when_muted() {
        let lit = |level, muted| {
            speaker_glyph(Volume {
                level,
                muted,
                playing: false,
            })
            .matches(r#"stroke-opacity="1""#)
            .count()
        };
        assert_eq!(lit(0.0, false), 0);
        assert_eq!(lit(0.5, false), 2);
        assert_eq!(lit(1.0, false), 3);
        assert_eq!(lit(1.0, true), 0);
        assert!(
            speaker_glyph(Volume {
                level: 1.0,
                muted: true,
                playing: false
            })
            .contains("M4.2 4.2")
        );
    }
}
