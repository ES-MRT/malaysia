use std::fs::read_dir;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use ctappearance::xdg::{data_dirs, data_home};
use futures_channel::mpsc::UnboundedSender;
use malaysia_config::{Enhancements, Sound};

use crate::bus::{Feed, SETTLE};

pub const SINK: &str = "sink";
pub const SOURCE: &str = "source";
pub const DEFAULT_SINK: &str = "@DEFAULT_SINK@";
pub const DEFAULT_SOURCE: &str = "@DEFAULT_SOURCE@";
const FULL_VOLUME: f32 = 65536.0;
const RESUBSCRIBE: Duration = Duration::from_secs(5);
const VOLUME_EVENTS: &[&str] = &[" sink ", " sink-input ", " server "];
const RECORDING_EVENTS: &[&str] = &[" source-output "];
const DEVICE_EVENTS: &[&str] = &[" sink ", " source ", " server ", " card "];
const EFFECT_ROLE: &str = "media.role=event";
const VOLUME_CHANGE: &str = "audio-volume-change";
const METER_RATE: &str = "--rate=8000";
const METER_WINDOW: usize = 800;
const THEME_ALERTS: [&str; 9] = [
    "bell",
    "complete",
    "dialog-error",
    "dialog-information",
    "dialog-warning",
    "message",
    "message-new-instant",
    "window-attention",
    "window-question",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub level: f32,
    pub muted: bool,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeviceType {
    BuiltIn,
    Usb,
    Bluetooth,
    Hdmi,
    Virtual,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub name: String,
    pub label: String,
    pub device_type: DeviceType,
    pub current: bool,
    pub level: f32,
    pub balance: Option<f32>,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Devices {
    pub outputs: Vec<Output>,
    pub inputs: Vec<Output>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub app: String,
    pub icon: String,
    pub streams: Vec<String>,
    pub level: f32,
    pub output: String,
}

pub fn watch(volume: UnboundedSender<Feed<Volume>>, recording: UnboundedSender<Feed<Vec<String>>>) {
    watch_events([VOLUME_EVENTS, RECORDING_EVENTS], |changed| {
        let (volume_feed, recording_feed) = match changed {
            Some([volume, recording]) => (volume.then(read), recording.then(read_recording)),
            None => (Some(Feed::Missing), Some(Feed::Missing)),
        };
        let volume_heard = volume_feed.is_none_or(|feed| volume.unbounded_send(feed).is_ok());
        let recording_heard =
            recording_feed.is_none_or(|feed| recording.unbounded_send(feed).is_ok());
        volume_heard && recording_heard
    });
}

pub fn watch_devices(devices: UnboundedSender<Feed<Devices>>) {
    watch_events([DEVICE_EVENTS], |changed| {
        let feed = changed.and_then(|_| read_devices());
        devices
            .unbounded_send(feed.map_or(Feed::Missing, Feed::Ready))
            .is_ok()
    });
}

pub fn watch_playing(playing: UnboundedSender<Feed<Vec<Playing>>>) {
    watch_events([VOLUME_EVENTS], |changed| {
        let feed = changed.and_then(|_| read_playing());
        playing
            .unbounded_send(feed.map_or(Feed::Missing, Feed::Ready))
            .is_ok()
    });
}

fn watch_events<const KINDS: usize>(
    kinds: [&'static [&'static str]; KINDS],
    mut send: impl FnMut(Option<[bool; KINDS]>) -> bool,
) {
    while follow(kinds, &mut send) {
        std::thread::sleep(RESUBSCRIBE);
    }
}

fn follow<const KINDS: usize>(
    kinds: [&'static [&'static str]; KINDS],
    send: &mut impl FnMut(Option<[bool; KINDS]>) -> bool,
) -> bool {
    let events = pactl_command()
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut events) = events else {
        send(None);
        return false;
    };
    let Some(lines) = events.stdout.take() else {
        return false;
    };
    let (changed, changes) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(lines).lines().map_while(Result::ok) {
            let seen = kinds.map(|kind| kind.iter().any(|event| line.contains(event)));
            if seen.contains(&true) && changed.send(seen).is_err() {
                break;
            }
        }
    });
    let mut followed = send(Some([true; KINDS]));
    while followed && let Ok(mut seen) = changes.recv() {
        std::thread::sleep(SETTLE);
        while let Ok(more) = changes.try_recv() {
            seen.iter_mut()
                .zip(more)
                .for_each(|(seen, more)| *seen |= more);
        }
        followed = send(Some(seen));
    }
    let _ = events.kill();
    let _ = events.wait();
    followed && send(None)
}

fn pactl_command() -> Command {
    let mut command = Command::new("pactl");
    command.env("LC_ALL", "C");
    command
}

pub fn pactl(args: &[&str]) -> Option<String> {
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

pub fn on_pipewire() -> bool {
    pactl(&["info"]).is_some_and(|info| info.contains("PipeWire"))
}

pub fn read() -> Feed<Volume> {
    let volume = || {
        let (level, _) = stored_volume(SINK, DEFAULT_SINK)?;
        let muted = pactl(&["get-sink-mute", DEFAULT_SINK])?;
        Some(Volume {
            level,
            muted: muted.trim().ends_with("yes"),
            playing: pactl(&["list", "sink-inputs"]).is_some_and(|inputs| plays(&inputs)),
        })
    };
    volume().map_or(Feed::Missing, Feed::Ready)
}

fn plays(sink_inputs: &str) -> bool {
    heard(sink_inputs).next().is_some()
}

fn heard(sink_inputs: &str) -> impl Iterator<Item = &str> {
    let engine = format!("node.name = \"{}", Enhancements::NODE);
    sink_inputs
        .split("Sink Input #")
        .skip(1)
        .filter(move |input| !input.contains("media.role = \"event\"") && !input.contains(&engine))
}

fn read_playing() -> Option<Vec<Playing>> {
    let sinks = pactl(&["list", "short", "sinks"])?;
    let current = pactl(&["get-default-sink"])?;
    let sink_inputs = pactl(&["list", "sink-inputs"])?;
    Some(playing_apps(&sink_inputs, &sinks, current.trim()))
}

fn playing_apps(sink_inputs: &str, sinks: &str, current: &str) -> Vec<Playing> {
    let mut apps: Vec<Playing> = Vec::new();
    for input in heard(sink_inputs) {
        let field = |name: &str| {
            input
                .lines()
                .find_map(|line| line.trim().strip_prefix(name))
        };
        let property = |name: &str| field(name)?.strip_prefix(" = \"")?.strip_suffix('"');
        let name = property("application.name").or_else(|| property("node.name"));
        let (Some(stream), Some(app)) = (input.lines().next(), name) else {
            continue;
        };
        if let Some(known) = apps.iter_mut().find(|known| known.app == app) {
            known.streams.push(stream.to_owned());
            continue;
        }
        let sink = field("Sink: ");
        let output = sinks
            .lines()
            .map(|line| line.split('\t'))
            .find_map(|mut columns| (columns.next() == sink).then(|| columns.next())?)
            .filter(|output| *output != Enhancements::NODE)
            .unwrap_or(current);
        apps.push(Playing {
            app: app.to_owned(),
            icon: property("application.icon_name")
                .or_else(|| property("application.process.binary"))
                .unwrap_or_default()
                .to_owned(),
            streams: vec![stream.to_owned()],
            level: field("Volume: ")
                .and_then(level_and_balance)
                .map_or(0.0, |(level, _)| level),
            output: output.to_owned(),
        });
    }
    apps
}

fn read_recording() -> Feed<Vec<String>> {
    pactl(&["list", "source-outputs"]).map_or(Feed::Missing, |listing| {
        Feed::Ready(recording_apps(&listing))
    })
}

fn recording_apps(listing: &str) -> Vec<String> {
    let mut apps: Vec<String> = Vec::new();
    for app in listing
        .split("Source Output #")
        .filter(|stream| !stream.contains("stream.capture.sink = \"true\""))
        .flat_map(str::lines)
        .filter_map(|line| {
            line.trim()
                .strip_prefix("application.name = \"")?
                .strip_suffix('"')
        })
    {
        if !apps.iter().any(|seen| seen == app) {
            apps.push(app.to_owned());
        }
    }
    apps
}

fn level_and_balance(volume: &str) -> Option<(f32, Option<f32>)> {
    let words: Vec<&str> = volume.split_whitespace().collect();
    let channels: Vec<(&str, f32)> = words
        .windows(2)
        .filter_map(|pair| Some((pair[0].strip_suffix(':')?, pair[1].parse().ok()?)))
        .collect();
    let loudest = channels
        .iter()
        .map(|(_, volume)| *volume)
        .reduce(f32::max)?;
    let balance = match channels[..] {
        [("front-left", left), ("front-right", right)] => Some((right - left) / loudest.max(1.0)),
        _ => None,
    };
    Some((loudest / FULL_VOLUME, balance))
}

fn channel_volumes(level: f32, balance: Option<f32>) -> Vec<String> {
    let channel = |share: f32| {
        (level.clamp(0.0, 1.0) * share.min(1.0) * FULL_VOLUME)
            .round()
            .to_string()
    };
    match balance {
        Some(balance) => vec![channel(1.0 - balance), channel(1.0 + balance)],
        None => vec![channel(1.0)],
    }
}

fn stored_volume(kind: &str, device: &str) -> Option<(f32, Option<f32>)> {
    level_and_balance(&pactl(&[&format!("get-{kind}-volume"), device])?)
}

fn store_volume(kind: &str, device: &str, level: f32, balance: Option<f32>) -> Option<()> {
    let command = format!("set-{kind}-volume");
    let volumes = channel_volumes(level, balance);
    let mut args = vec![command.as_str(), device];
    args.extend(volumes.iter().map(String::as_str));
    pactl(&args).map(drop)
}

pub fn set_volume(kind: &str, device: &str, level: f32) -> Option<()> {
    let (_, balance) = stored_volume(kind, device)?;
    store_volume(kind, device, level, balance)
}

pub fn set_balance(balance: f32) -> Option<()> {
    let (level, _) = stored_volume(SINK, DEFAULT_SINK)?;
    store_volume(SINK, DEFAULT_SINK, level, Some(balance))
}

pub fn set_level(level: f32) {
    static LEVELS: OnceLock<Sender<f32>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let (levels, wanted) = channel::<f32>();
        std::thread::spawn(move || {
            while let Ok(mut level) = wanted.recv() {
                loop {
                    while let Ok(newer) = wanted.try_recv() {
                        level = newer;
                    }
                    if set_volume(SINK, DEFAULT_SINK, level).is_none() {
                        eprintln!("the volume was not changed");
                    }
                    match wanted.recv_timeout(SETTLE) {
                        Ok(newer) => level = newer,
                        Err(_) => break,
                    }
                }
                if Sound::load().volume_feedback {
                    play(VOLUME_CHANGE);
                }
            }
        });
        levels
    });
    let _ = levels.send(level);
}

pub fn set_stream_volume(streams: Vec<String>, level: f32) {
    static CHANGES: OnceLock<Sender<(Vec<String>, f32)>> = OnceLock::new();
    let changes = CHANGES.get_or_init(|| {
        let (changes, wanted) = channel::<(Vec<String>, f32)>();
        std::thread::spawn(move || {
            let apply = |(streams, level): &(Vec<String>, f32)| {
                let volume = channel_volumes(*level, None);
                for stream in streams {
                    pactl_status(&["set-sink-input-volume", stream, &volume[0]]);
                }
            };
            while let Ok(mut change) = wanted.recv() {
                while let Ok(newer) = wanted.try_recv() {
                    if newer.0 != change.0 {
                        apply(&change);
                    }
                    change = newer;
                }
                apply(&change);
            }
        });
        changes
    });
    let _ = changes.send((streams, level));
}

pub fn move_streams(streams: &[String], output: &str) {
    for stream in streams {
        pactl_status(&["move-sink-input", stream, output]);
    }
}

pub fn set_muted(muted: bool) {
    pactl_status(&["set-sink-mute", DEFAULT_SINK, if muted { "1" } else { "0" }]);
}

pub fn toggle_mute() {
    std::thread::spawn(|| pactl_status(&["set-sink-mute", DEFAULT_SINK, "toggle"]));
}

pub fn outputs() -> Vec<Output> {
    devices(SINK).unwrap_or_default()
}

pub fn inputs() -> Vec<Output> {
    let mut inputs = devices(SOURCE).unwrap_or_default();
    inputs.retain(|input| !input.name.ends_with(".monitor"));
    inputs
}

fn read_devices() -> Option<Devices> {
    Some(Devices {
        outputs: devices(SINK)?,
        inputs: inputs(),
    })
}

fn devices(kind: &str) -> Option<Vec<Output>> {
    let current = pactl(&[&format!("get-default-{kind}")]).unwrap_or_default();
    let listed = pactl(&["list", &format!("{kind}s")])?;
    Some(listed_devices(&listed, current.trim()))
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
                device_type: DeviceType::Virtual,
                current: name == current,
                level: 0.0,
                balance: None,
                muted: false,
            });
        } else if let Some(output) = outputs.last_mut() {
            if let Some(muted) = line.strip_prefix("Mute: ") {
                output.muted = muted == "yes";
            } else if let Some(volume) = line.strip_prefix("Volume: ") {
                (output.level, output.balance) = level_and_balance(volume).unwrap_or_default();
            } else if let Some(device_type) = device_type(line, output.device_type) {
                output.device_type = device_type;
            }
        }
    }
    outputs.retain(|output| output.name != Enhancements::NODE);
    outputs
}

fn device_type(line: &str, known: DeviceType) -> Option<DeviceType> {
    match line {
        r#"device.bus = "usb""# => Some(DeviceType::Usb),
        r#"device.bus = "bluetooth""# | r#"device.api = "bluez5""# => Some(DeviceType::Bluetooth),
        r#"device.api = "alsa""# if known == DeviceType::Virtual => Some(DeviceType::BuiltIn),
        _ => line
            .strip_prefix("Active Port: ")
            .filter(|port| port.contains("hdmi"))
            .map(|_| DeviceType::Hdmi),
    }
}

pub fn set_default(kind: &'static str, name: String) {
    std::thread::spawn(move || pactl_status(&[&format!("set-default-{kind}"), &name]));
}

fn pactl_status(args: &[&str]) {
    if let Err(error) = pactl_command().args(args).status() {
        eprintln!("the volume was not changed: {error}");
    }
}

pub fn play_alert() {
    std::thread::spawn(|| play(&Sound::load().alert_sound));
}

pub fn play_interface_sound(name: &'static str) {
    std::thread::spawn(move || {
        if Sound::load().interface_sounds {
            play(name);
        }
    });
}

fn play(name: &str) {
    let Some(file) = sound_files()
        .into_iter()
        .find(|file| file.file_stem().is_some_and(|stem| stem == name))
    else {
        eprintln!("no sound theme has the sound {name}");
        return;
    };
    let settings = Sound::load();
    let volume = (settings.alert_volume * FULL_VOLUME).round();
    let played = |device: Option<String>| {
        Command::new("paplay")
            .arg(format!("--property={EFFECT_ROLE}"))
            .arg(format!("--volume={volume}"))
            .args(device.map(|device| format!("--device={device}")))
            .arg(&file)
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    let chosen = settings.effects_output;
    if !(chosen.is_some() && played(chosen)) && !played(None) {
        eprintln!("the sound {name} was not played");
    }
}

pub fn alert_sounds() -> Vec<String> {
    let mut names: Vec<String> = sound_files()
        .iter()
        .filter_map(|file| alert_name(file))
        .collect();
    names.sort();
    names.dedup();
    names
}

fn alert_name(file: &Path) -> Option<String> {
    let name = file.file_stem()?.to_str()?;
    let alert = file.parent()?.ends_with("alerts") || THEME_ALERTS.contains(&name);
    alert.then(|| name.to_owned())
}

fn sound_files() -> Vec<PathBuf> {
    data_home()
        .into_iter()
        .chain(data_dirs())
        .flat_map(|data| files_in(&data.join("sounds"), 4))
        .collect()
}

fn files_in(folder: &Path, depth: usize) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    entries
        .into_iter()
        .flat_map(|path| match path.is_dir() {
            true if depth > 0 => files_in(&path, depth - 1),
            true => Vec::new(),
            false => match path.extension().and_then(|extension| extension.to_str()) {
                Some("oga" | "ogg" | "wav") => vec![path],
                _ => Vec::new(),
            },
        })
        .collect()
}

pub struct Meter(Child);

impl Drop for Meter {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn meter(client: &str, levels: UnboundedSender<f32>) -> std::io::Result<Meter> {
    let mut parec = Command::new("parec")
        .args(["--format=s16le", "--channels=1", "--latency-msec=50"])
        .arg(METER_RATE)
        .arg(format!("--client-name={client}"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut samples) = parec.stdout.take() {
        std::thread::spawn(move || {
            let mut window = [0; METER_WINDOW];
            while samples.read_exact(&mut window).is_ok()
                && levels.unbounded_send(peak(&window)).is_ok()
            {}
        });
    }
    Ok(Meter(parec))
}

fn peak(samples: &[u8]) -> f32 {
    let loudest = samples
        .as_chunks()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
        .max()
        .unwrap_or_default();
    (f32::from(loudest) / f32::from(i16::MAX)).cbrt().min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_device_pactl_lists_has_its_name_type_volume_balance_and_mute_and_the_default_is_current()
     {
        let listed = "Sink #0\n\tState: RUNNING\n\tName: speakers\n\tDescription: Speakers\n\tDriver: x\n\tMute: yes\n\tVolume: front-left: 16384 /  25% / -36.12 dB,   front-right: 32768 /  50% / -18.06 dB\n\t        balance 0.50\n\tBase Volume: 65536 / 100% / 0.00 dB\n\tProperties:\n\t\tdevice.api = \"alsa\"\n\t\tdevice.bus = \"pci\"\n\tActive Port: analog-output-speaker\nSink #1\n\tName: screen\n\tDescription: Screen\n\tProperties:\n\t\tdevice.bus = \"pci\"\n\t\tdevice.api = \"alsa\"\n\tActive Port: hdmi-output-0\nSink #2\n\tName: headset\n\tDescription: Headset\n\tVolume: mono: 65536 / 100% / 0.00 dB\n\tProperties:\n\t\tdevice.bus = \"usb\"\n\t\tdevice.api = \"alsa\"\n";
        let device =
            |name: &str, label: &str, device_type, current, level, balance, muted| Output {
                name: name.to_owned(),
                label: label.to_owned(),
                device_type,
                current,
                level,
                balance,
                muted,
            };
        assert_eq!(
            listed_devices(listed, "screen"),
            [
                device(
                    "speakers",
                    "Speakers",
                    DeviceType::BuiltIn,
                    false,
                    0.5,
                    Some(0.5),
                    true
                ),
                device("screen", "Screen", DeviceType::Hdmi, true, 0.0, None, false),
                device(
                    "headset",
                    "Headset",
                    DeviceType::Usb,
                    false,
                    1.0,
                    None,
                    false
                ),
            ]
        );
    }

    #[test]
    fn a_volume_keeps_its_balance_when_it_is_written_and_read_again() {
        for (level, balance) in [(0.5, 0.0), (0.5, -0.25), (1.0, 1.0), (0.25, 0.5)] {
            let volumes = channel_volumes(level, Some(balance));
            let printed = format!(
                "Volume: front-left: {} /  40% / -23.88 dB,   front-right: {} /  40% / -23.88 dB",
                volumes[0], volumes[1]
            );
            assert_eq!(level_and_balance(&printed), Some((level, Some(balance))));
        }
        assert_eq!(channel_volumes(2.0, None), ["65536"]);
        assert_eq!(level_and_balance("Volume: none"), None);
    }

    #[test]
    fn the_sound_engine_is_neither_a_device_nor_something_playing() {
        let listed = "Sink #33\n\tName: speakers\n\tDescription: Speakers\n\tMute: no\nSink #53\n\tName: malaysia.sound-enhancements\n\tDescription: Malaysia Sound Enhancements\n\tMute: yes\n";
        let names: Vec<String> = listed_devices(listed, "speakers")
            .into_iter()
            .map(|device| device.name)
            .collect();
        assert_eq!(names, ["speakers"]);
        let engine = "Sink Input #54\n\tProperties:\n\t\tnode.name = \"malaysia.sound-enhancements.output\"\n";
        let music = "Sink Input #9\n\tProperties:\n\t\tnode.name = \"music\"\n";
        assert!(!plays(engine));
        assert!(plays(&format!("{engine}{music}")));
    }

    #[test]
    fn a_sound_effect_does_not_count_as_playing() {
        let effect = "Sink Input #7\n\tProperties:\n\t\tmedia.role = \"event\"\n";
        let music = "Sink Input #9\n\tProperties:\n\t\tapplication.name = \"Music\"\n";
        assert!(!plays(""));
        assert!(!plays(effect));
        assert!(plays(&format!("{effect}{music}")));
    }

    #[test]
    fn each_app_playing_has_all_its_streams_its_first_volume_and_its_output_and_the_engine_counts_as_the_current_output()
     {
        let sinks = "33\tspeakers\tPipeWire\tfloat32le 2ch 48000Hz\tRUNNING\n40\theadset\tPipeWire\ts16le 2ch 48000Hz\tIDLE\n53\tmalaysia.sound-enhancements\tPipeWire\tfloat32le 2ch 48000Hz\tRUNNING\n";
        let stream = |id: u32, sink: u32, volume: u32, properties: &str| {
            format!(
                "Sink Input #{id}\n\tDriver: PipeWire\n\tSink: {sink}\n\tMute: no\n\tVolume: front-left: {volume} /  50% / -18.06 dB,   front-right: {volume} /  50% / -18.06 dB\n\t        balance 0.00\n\tSink Latency: 0 usec\n\tProperties:\n{properties}"
            )
        };
        let listed = [
            stream(54, 33, 65536, "\t\tnode.name = \"malaysia.sound-enhancements.output\"\n"),
            stream(7, 53, 65536, "\t\tapplication.name = \"Bell\"\n\t\tmedia.role = \"event\"\n"),
            stream(60, 53, 32768, "\t\tapplication.name = \"Browser\"\n\t\tapplication.process.binary = \"browser\"\n"),
            stream(61, 40, 65536, "\t\tapplication.name = \"Calls\"\n\t\tapplication.icon_name = \"calls\"\n\t\tapplication.process.binary = \"calls-bin\"\n"),
            stream(62, 53, 16384, "\t\tapplication.name = \"Browser\"\n"),
            stream(63, 33, 65536, "\t\tnode.name = \"tone\"\n"),
        ]
        .concat();
        let app = |app: &str, icon: &str, streams: &[&str], level: f32, output: &str| Playing {
            app: app.to_owned(),
            icon: icon.to_owned(),
            streams: streams.iter().map(|stream| (*stream).to_owned()).collect(),
            level,
            output: output.to_owned(),
        };
        assert_eq!(
            playing_apps(&listed, sinks, "speakers"),
            [
                app("Browser", "browser", &["60", "62"], 0.5, "speakers"),
                app("Calls", "calls", &["61"], 1.0, "headset"),
                app("tone", "", &["63"], 1.0, "speakers"),
            ]
        );
        assert!(playing_apps("", sinks, "speakers").is_empty());
    }

    #[test]
    fn the_recording_apps_are_each_source_output_application_name_once_and_not_what_records_an_output()
     {
        let listing = "Source Output #7\n\tProperties:\n\t\tapplication.name = \"Boom 3D\"\n\t\tmedia.name = \"mic\"\nSource Output #9\n\tProperties:\n\t\tapplication.name = \"Claude\"\nSource Output #10\n\tProperties:\n\t\tapplication.name = \"Boom 3D\"\nSource Output #11\n\tProperties:\n\t\tapplication.name = \"Malaysia\"\n\t\tstream.capture.sink = \"true\"\n";
        assert_eq!(recording_apps(listing), ["Boom 3D", "Claude"]);
        assert!(recording_apps("").is_empty());
    }
}
