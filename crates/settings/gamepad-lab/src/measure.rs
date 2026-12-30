use std::io;
use std::thread::sleep;
use std::time::{Duration, Instant};

use gamepads::codes::*;
use gamepads::devices::Controller;
use gamepads::evdev::{Device, EV_ABS, Effect, Event, FF_RUMBLE};
use gamepads::kind::{Kind, Part};
use gamepads::live::{Live, Reader};
use gamepads::monitor::Monitor;
use gamepads::uinput::Request;

use crate::models::Model;
use crate::rig::Rig;

const CLOSE: f32 = 0.02;
const REPORTS: u32 = 250;

#[derive(Default)]
pub struct Report {
    pub lines: Vec<(bool, String)>,
}

impl Report {
    pub fn check(&mut self, passed: bool, line: String) {
        self.lines.push((passed, line));
    }

    pub fn passed(&self) -> bool {
        self.lines.iter().all(|(passed, _)| *passed)
    }
}

pub fn expected_kind(model: Model) -> Kind {
    match model {
        Model::Xbox360 => Kind::Xbox360,
        Model::XboxSeries => Kind::XboxOne,
        Model::Elite => Kind::Elite,
        Model::DualShock4 => Kind::DualShock4,
        Model::DualSense => Kind::DualSense,
        Model::SwitchPro => Kind::SwitchPro,
        Model::Switch2Pro => Kind::Switch2Pro,
        Model::Steam2026 => Kind::Steam2026,
        Model::Steam2015 => Kind::Steam2015,
        Model::Generic => Kind::Generic,
        Model::Wheel => Kind::Wheel,
        Model::Pedals => Kind::Pedals,
        Model::Shifter => Kind::Shifter,
        Model::Handbrake => Kind::Handbrake,
    }
}

pub fn measure(model: Model, number: usize) -> io::Result<Report> {
    let rig = Rig::create(model, number)?;
    let controller = rig.controller()?;
    let mut report = Report { lines: Vec::new() };
    let kind = controller.kind;
    report.check(
        kind == expected_kind(model),
        format!(
            "{} is read as {kind:?}, with touchpad {} and motion {}",
            controller.main.name,
            controller.touchpad.is_some(),
            controller.motion.is_some()
        ),
    );
    let reader = Reader::open(&controller)?;
    buttons(&rig, &controller, &reader, &mut report)?;
    axes(&rig, &reader, &mut report)?;
    motion(&rig, &reader, &mut report)?;
    timing(&rig, &controller, &mut report)?;
    rumble(&rig, &controller, &mut report)?;
    Ok(report)
}

fn buttons(
    rig: &Rig,
    controller: &Controller,
    reader: &Reader,
    report: &mut Report,
) -> io::Result<()> {
    let kind = controller.kind;
    let keys = &rig.blueprints[0].keys;
    for (part, codes) in kind.parts() {
        let pressed = |held: bool| -> io::Result<bool> {
            match part {
                Part::Touchpad => rig.touch(0.5, 0.5, held)?,
                Part::Dpad if gamepads::live::axes(kind, &controller.main.axes).hat => {
                    rig.emit(0, &[Event::new(EV_ABS, ABS_HAT0Y, -i32::from(held))])?
                }
                _ => match codes.iter().find(|code| keys.contains(code)) {
                    Some(code) => rig.press(0, *code, held)?,
                    None => return Ok(false),
                },
            }
            Ok(true)
        };
        if !pressed(true)? {
            report.check(true, format!("{part:?}: Linux reports no event for it"));
            continue;
        }
        let on = reader.read()?.held.has(*part);
        pressed(false)?;
        let off = !reader.read()?.held.has(*part);
        report.check(
            on && off,
            format!("{part:?}: lights up {on}, goes out {off}"),
        );
    }
    if kind.parts().is_empty() {
        let numbered = gamepads::live::numbered(&controller.main);
        for (index, code) in numbered.iter().enumerate() {
            let part = Part::Number(index as u8 + 1);
            rig.press(0, *code, true)?;
            let on = reader.read()?.held.has(part);
            rig.press(0, *code, false)?;
            report.check(on, format!("{part:?}: lights up {on}"));
        }
    }
    Ok(())
}

fn axes(rig: &Rig, reader: &Reader, report: &mut Report) -> io::Result<()> {
    let axes = reader.axes();
    let near = |a: f32, b: f32| (a - b).abs() <= CLOSE;
    let check_pair = |report: &mut Report,
                      name: &str,
                      pair: Option<[u16; 2]>,
                      read: fn(&Live) -> Option<(f32, f32)>|
     -> io::Result<()> {
        let Some([x, y]) = pair else {
            return Ok(());
        };
        rig.emit(0, &[rig.offset(x, 0.42), rig.offset(y, -0.30)])?;
        let seen = read(&reader.read()?).unwrap_or_default();
        report.check(
            near(seen.0, 0.42) && near(seen.1, -0.30),
            format!(
                "{name}: sent (+0.42, −0.30), read ({:+.2}, {:+.2})",
                seen.0, seen.1
            ),
        );
        rig.emit(0, &[rig.offset(x, 0.006), rig.offset(y, -0.004)])?;
        let rest = read(&reader.read()?).unwrap_or_default();
        let drift = gamepads::monitor::drift(&[rest]);
        report.check(
            drift < 0.08,
            format!("{name}: left alone with noise it drifts {:.3}", drift),
        );
        Ok(())
    };
    check_pair(report, "left stick", axes.left, |live| {
        Some(live.left_stick)
    })?;
    check_pair(report, "right stick", axes.right, |live| {
        Some(live.right_stick)
    })?;
    check_pair(report, "left touchpad", axes.left_pad, |live| live.left_pad)?;
    check_pair(report, "right touchpad", axes.right_pad, |live| {
        live.right_pad
    })?;
    if let Some([left, right]) = axes.triggers {
        rig.emit(0, &[rig.level(left, 0.62), rig.level(right, 0.0)])?;
        let live = reader.read()?;
        report.check(
            near(live.left_trigger, 0.62)
                && live.right_trigger == 0.0
                && live.held.has(Part::LeftTrigger),
            format!(
                "triggers: sent 62 % and 0 %, read {:.0} % and {:.0} %",
                live.left_trigger * 100.0,
                live.right_trigger * 100.0
            ),
        );
        rig.emit(0, &[rig.level(left, 0.0)])?;
    }
    if let Some(steering) = axes.steering {
        let offset = -124.0 / 450.0;
        rig.emit(0, &[rig.offset(steering, offset)])?;
        let live = reader.read()?;
        report.check(
            near(live.steering, offset),
            format!(
                "wheel: sent −124° of 900°, read {:.0}°",
                live.steering * 450.0
            ),
        );
    }
    let pedals: Vec<Event> = axes
        .pedals
        .iter()
        .zip([0.62, 0.34, 0.0])
        .filter_map(|(code, level)| code.map(|code| rig.level(code, level)))
        .collect();
    if !pedals.is_empty() {
        rig.emit(0, &pedals)?;
        let live = reader.read()?;
        report.check(
            near(live.throttle, 0.62)
                && near(
                    live.brake,
                    if axes.pedals[1].is_some() { 0.34 } else { 0.0 },
                ),
            format!(
                "pedals: throttle {:.0} %, brake {:.0} %, clutch {:.0} %",
                live.throttle * 100.0,
                live.brake * 100.0,
                live.clutch * 100.0
            ),
        );
    }
    Ok(())
}

fn motion(rig: &Rig, reader: &Reader, report: &mut Report) -> io::Result<()> {
    if !rig
        .blueprints
        .iter()
        .any(|blueprint| blueprint.properties.contains(&INPUT_PROP_ACCELEROMETER))
    {
        return Ok(());
    }
    rig.tilt([0.25, -0.5, 0.1])?;
    let tilt = reader.read()?.tilt.unwrap_or_default();
    let near = |a: f32, b: f32| (a - b).abs() <= CLOSE;
    report.check(
        near(tilt[0], 0.25) && near(tilt[1], -0.5) && near(tilt[2], 0.1),
        format!(
            "motion: sent (+0.25, −0.50, +0.10), read ({:+.2}, {:+.2}, {:+.2})",
            tilt[0], tilt[1], tilt[2]
        ),
    );
    Ok(())
}

fn timing(rig: &Rig, controller: &Controller, report: &mut Report) -> io::Result<()> {
    let mut monitor = Monitor::open(&controller.main.path())?;
    monitor.take();
    let started = Instant::now();
    let interval = Duration::from_secs(1) / REPORTS;
    let code = rig.blueprints[0].axes.first().map(|(code, _)| *code);
    let sending = std::sync::atomic::AtomicBool::new(true);
    let timing = std::thread::scope(|scope| {
        let reading = scope.spawn(|| {
            let mut timing = monitor.take();
            while sending.load(std::sync::atomic::Ordering::Relaxed) {
                sleep(Duration::from_millis(1));
                timing = monitor.take();
            }
            timing
        });
        let sent = (0..REPORTS).try_for_each(|step| {
            match code {
                Some(code) => rig.emit(
                    0,
                    &[rig.offset(code, if step % 2 == 0 { 0.4 } else { -0.4 })],
                )?,
                None => rig.press(0, rig.blueprints[0].keys[0], step % 2 == 0)?,
            }
            sleep((interval * (step + 1)).saturating_sub(started.elapsed()));
            Ok::<(), io::Error>(())
        });
        sending.store(false, std::sync::atomic::Ordering::Relaxed);
        let timing = reading
            .join()
            .map_err(|_| io::Error::other("the reader stopped"));
        sent.and(timing)
    })?;
    let latency = timing.latency.unwrap_or(Duration::MAX);
    report.check(
        timing.reports_per_second.abs_diff(REPORTS) <= REPORTS / 10
            && latency < Duration::from_millis(16),
        format!(
            "reading: {} reports a second, {} µs from the kernel to the reader",
            timing.reports_per_second,
            latency.as_micros()
        ),
    );
    Ok(())
}

fn rumble(rig: &Rig, controller: &Controller, report: &mut Report) -> io::Result<()> {
    if !controller.main.vibrates {
        report.check(
            rig.blueprints[0].effects.is_empty(),
            "rumble: none, as the controller has none".to_owned(),
        );
        return Ok(());
    }
    let device = Device::open(controller.main.path(), true)?;
    let answering = std::thread::scope(|scope| {
        let answer = scope.spawn(|| {
            let started = Instant::now();
            let mut seen = Vec::new();
            while seen.len() < 3 && started.elapsed() < Duration::from_secs(2) {
                seen.extend(rig.effects().unwrap_or_default());
                sleep(Duration::from_millis(2));
            }
            seen
        });
        let wanted = if rig.blueprints[0].effects.contains(&FF_RUMBLE) {
            Effect::rumble(1.0, 0.5, Duration::from_millis(300))
        } else {
            Effect::constant(-0.4, Duration::from_millis(300))
        };
        let mut effect = wanted;
        let uploaded = device.upload(&mut effect);
        let played = uploaded.as_ref().ok().map(|id| device.play(*id, true));
        let seen = answer.join().unwrap_or_default();
        (
            wanted,
            uploaded.is_ok() && played.is_some_and(|played| played.is_ok()),
            seen,
        )
    });
    let (wanted, sent, seen) = answering;
    let arrived = seen.iter().any(|request| matches!(request, Request::Upload(effect) if effect.kind == wanted.kind && effect.strength() == wanted.strength()));
    let started = seen
        .iter()
        .any(|request| matches!(request, Request::Play(_, true)));
    report.check(
        sent && arrived && started,
        format!(
            "rumble: sent {}, the controller got it {arrived} and started it {started}",
            wanted.kind
        ),
    );
    Ok(())
}
