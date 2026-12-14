use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use cursetools::bus::Feed;
use futures_channel::mpsc::UnboundedSender;

const SINK: &str = "@DEFAULT_SINK@";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Volume {
    pub(super) level: f32,
    pub(super) muted: bool,
}

pub(super) fn watch(sender: UnboundedSender<Feed<Volume>>) {
    let events = Command::new("pactl")
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut events) = events else {
        let _ = sender.unbounded_send(Feed::Missing);
        return;
    };
    let Some(lines) = events.stdout.take() else {
        return;
    };
    if sender.unbounded_send(read()).is_err() {
        return;
    }
    for line in BufReader::new(lines).lines().map_while(Result::ok) {
        if (line.contains(" sink ") || line.contains(" server "))
            && sender.unbounded_send(read()).is_err()
        {
            break;
        }
    }
    let _ = events.kill();
    let _ = sender.unbounded_send(Feed::Missing);
}

fn pactl(args: &[&str]) -> Option<String> {
    let output = Command::new("pactl")
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn read() -> Feed<Volume> {
    let volume = || {
        let volume = pactl(&["get-sink-volume", SINK])?;
        let muted = pactl(&["get-sink-mute", SINK])?;
        Some(Volume {
            level: first_percent(&volume)? / 100.0,
            muted: muted.trim().ends_with("yes"),
        })
    };
    volume().map_or(Feed::Missing, Feed::Ready)
}

fn first_percent(volume: &str) -> Option<f32> {
    volume
        .split_whitespace()
        .find_map(|word| word.strip_suffix('%')?.parse().ok())
}

pub(super) fn set_level(level: f32) {
    let percent = format!("{}%", (level.clamp(0.0, 1.0) * 100.0).round());
    detach(vec!["set-sink-volume".into(), SINK.into(), percent]);
}

pub(super) fn toggle_mute() {
    detach(vec!["set-sink-mute".into(), SINK.into(), "toggle".into()]);
}

fn detach(args: Vec<String>) {
    std::thread::spawn(move || {
        if let Err(error) = Command::new("pactl").args(&args).status() {
            eprintln!("the volume was not changed: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volume_is_the_first_channel_percentage_pactl_prints() {
        let printed = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40% / -23.88 dB\n        balance 0.00";
        assert_eq!(first_percent(printed), Some(40.0));
        assert_eq!(first_percent("Volume: none"), None);
    }
}
