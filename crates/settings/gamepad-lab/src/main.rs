mod drivers;
mod joined;
mod layer;
mod measure;
mod models;
mod rig;
mod uhid;
mod xbox;

use std::process::ExitCode;
use std::thread::sleep;
use std::time::{Duration, Instant};

use gamepads::codes::*;
use gamepads::live::axes;

use crate::models::Model;
use crate::rig::Rig;
use crate::uhid::{Emulated, Hid};

const USAGE: &str = "usage: gamepad-lab measure <model|all> | hold <model,...> [seconds] [still|wave|rest] | layer <model,...> <malaysia-gamepads> | joined <malaysia-gamepads> | drivers <hid,...|all> | hold-hid <hid,...> [seconds] [charge 0-10] | xbox <malaysia-gamepads>\nmodels: x360 xone elite ps4 ps5 swpro sw2pro steam steam15 generic wheel pedals shifter handbrake\nhid (through the kernel's own drivers): ps5-usb ps5-bt ps4-usb swpro-bt xone-bt";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["measure", "all"] => print_reports(
            &Model::ALL.map(|(model, _)| model),
            Model::name,
            measure::measure,
        ),
        ["measure", names] => models(names).map_or_else(usage, |models| {
            print_reports(&models, Model::name, measure::measure)
        }),
        ["layer", names, binary] => models(names).map_or_else(usage, |models| {
            print_reports(&models, Model::name, |model, number| {
                layer::through_layer(model, 200 + number, std::path::Path::new(binary))
            })
        }),
        ["joined", binary] => print_reports(
            &[()],
            |()| "joined",
            |(), number| joined::through_joined_rig(500 + number, std::path::Path::new(binary)),
        ),
        ["drivers", "all"] => print_hid(&Hid::ALL.map(|(hid, _)| hid)),
        ["drivers", names] => hids(names).map_or_else(usage, |hids| print_hid(&hids)),
        ["xbox", binary] => print_reports(
            &["triggers", "elite"],
            |name| name,
            |name, _| match name {
                "triggers" => xbox::through_layer(std::path::Path::new(binary)),
                _ => xbox::elite_profile(),
            },
        ),
        ["hold-hid", names, rest @ ..] => {
            hids(names).map_or_else(usage, |hids| hold_hid(&hids, rest))
        }
        ["hold", names, rest @ ..] => match models(names) {
            Some(models) => hold(&models, rest),
            None => usage(),
        },
        _ => usage(),
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn models(names: &str) -> Option<Vec<Model>> {
    names.split(',').map(Model::named).collect()
}

fn hids(names: &str) -> Option<Vec<Hid>> {
    names.split(',').map(Hid::named).collect()
}

fn print_hid(hids: &[Hid]) -> ExitCode {
    print_reports(hids, Hid::name, drivers::through_drivers)
}

fn hold_hid(hids: &[Hid], rest: &[&str]) -> ExitCode {
    let seconds = rest
        .first()
        .and_then(|word| word.parse().ok())
        .unwrap_or(600u64);
    let charge = rest
        .get(1)
        .and_then(|word| word.parse().ok())
        .unwrap_or(5u8);
    let mut held = Vec::new();
    for (number, hid) in hids.iter().enumerate() {
        let emulated = match Emulated::create(*hid, number, charge) {
            Ok(emulated) => emulated,
            Err(error) => {
                eprintln!("gamepad-lab: {error}");
                return ExitCode::FAILURE;
            }
        };
        match emulated.controller() {
            Ok(controller) => println!(
                "{} is {} as {:?}",
                hid.name(),
                controller.main.event,
                controller.kind
            ),
            Err(error) => eprintln!("gamepad-lab: {error}"),
        }
        held.push(emulated);
    }
    sleep(Duration::from_secs(seconds));
    ExitCode::SUCCESS
}

fn print_reports<T: Copy>(
    models: &[T],
    name: fn(T) -> &'static str,
    check: impl Fn(T, usize) -> std::io::Result<measure::Report>,
) -> ExitCode {
    let mut passed = true;
    for (number, model) in models.iter().enumerate() {
        match check(*model, number) {
            Ok(report) => {
                println!("{}", name(*model));
                for (ok, line) in &report.lines {
                    println!("  {} {line}", if *ok { "ok  " } else { "FAIL" });
                }
                passed &= report.passed();
            }
            Err(error) => {
                println!("{}\n  FAIL {error}", name(*model));
                passed = false;
            }
        }
    }
    match passed {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn hold(models: &[Model], rest: &[&str]) -> ExitCode {
    let seconds = rest
        .first()
        .and_then(|word| word.parse().ok())
        .unwrap_or(600u64);
    let waving = rest.get(1) == Some(&"wave");
    let resting = rest.get(1) == Some(&"rest");
    let rigs: Vec<Rig> = match models
        .iter()
        .enumerate()
        .map(|(number, model)| Rig::create(*model, 50 + number))
        .collect()
    {
        Ok(rigs) => rigs,
        Err(error) => {
            eprintln!("gamepad-lab: {error}");
            return ExitCode::FAILURE;
        }
    };
    for rig in &rigs {
        if let Ok(controller) = rig.controller() {
            println!(
                "{} is {} as {:?}",
                rig.model.name(),
                controller.main.event,
                controller.kind
            );
        }
    }
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(seconds) {
        let time = started.elapsed().as_secs_f32();
        for rig in &rigs {
            if !resting {
                let _ = pose(rig, if waving { Some(time) } else { None });
            }
            let _ = rig.effects();
        }
        sleep(Duration::from_millis(16));
    }
    ExitCode::SUCCESS
}

fn pose(rig: &Rig, time: Option<f32>) -> std::io::Result<()> {
    let kind = measure::expected_kind(rig.model);
    let present: Vec<u16> = rig.blueprints[0]
        .axes
        .iter()
        .map(|(code, _)| *code)
        .collect();
    let axes = axes(kind, &present);
    let swing = |phase: f32, amount: f32| {
        time.map_or(amount, |time| (time * phase).sin() * amount.abs().max(0.5))
    };
    let mut events = Vec::new();
    if let Some([x, y]) = axes.left {
        events.extend([
            rig.offset(x, swing(0.7, 0.42)),
            rig.offset(y, swing(0.5, -0.30)),
        ]);
    }
    if let Some([x, y]) = axes.right {
        events.extend([
            rig.offset(x, swing(0.9, -0.12)),
            rig.offset(y, swing(1.1, 0.06)),
        ]);
    }
    if let Some([x, y]) = axes.right_pad {
        events.extend([rig.offset(x, 0.20), rig.offset(y, 0.10)]);
    }
    if let Some([left, _]) = axes.triggers {
        events.push(rig.level(left, time.map_or(0.62, |time| (time * 1.3).sin().max(0.0))));
    }
    if let Some(steering) = axes.steering {
        events.push(rig.offset(steering, swing(0.4, -124.0 / 450.0)));
    }
    for (code, level) in axes.pedals.iter().zip([0.62, 0.34, 0.0]) {
        if let Some(code) = code {
            events.push(rig.level(*code, level));
        }
    }
    if !events.is_empty() {
        rig.emit(0, &events)?;
    }
    let south = match kind {
        gamepads::Kind::Generic => BTN_JOYSTICK,
        gamepads::Kind::Shifter => BTN_TRIGGER_HAPPY1 + 2,
        _ => BTN_SOUTH,
    };
    if rig.blueprints[0].keys.contains(&south) {
        rig.press(0, south, true)?;
    }
    if !kind.analog_triggers() {
        rig.press(0, BTN_TL2, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a writable /dev/uinput"]
    fn every_simulated_controller_is_read_whole_and_on_time() {
        for (number, (model, _)) in Model::ALL.into_iter().enumerate() {
            let report = measure::measure(model, 100 + number).unwrap();
            let failed: Vec<_> = report.lines.iter().filter(|(ok, _)| !ok).collect();
            assert!(failed.is_empty(), "{}: {failed:?}", model.name());
        }
    }

    #[test]
    #[ignore = "needs a writable /dev/uinput and a built malaysia-gamepads"]
    fn every_simulated_controller_reaches_games_through_the_layer_as_set() {
        let binary = std::env::var("MALAYSIA_GAMEPADS")
            .unwrap_or_else(|_| "target/debug/malaysia-gamepads".to_owned());
        for (number, (model, _)) in Model::ALL.into_iter().enumerate() {
            let report =
                layer::through_layer(model, 300 + number, std::path::Path::new(&binary)).unwrap();
            let failed: Vec<_> = report.lines.iter().filter(|(ok, _)| !ok).collect();
            assert!(failed.is_empty(), "{}: {failed:?}", model.name());
        }
    }

    #[test]
    #[ignore = "needs a writable /dev/uinput and a built malaysia-gamepads"]
    fn a_rig_of_four_devices_reaches_games_as_one_wheel_with_the_options_chosen() {
        let binary = std::env::var("MALAYSIA_GAMEPADS")
            .unwrap_or_else(|_| "target/debug/malaysia-gamepads".to_owned());
        let report = joined::through_joined_rig(400, std::path::Path::new(&binary)).unwrap();
        let failed: Vec<_> = report.lines.iter().filter(|(ok, _)| !ok).collect();
        assert!(failed.is_empty(), "{failed:?}");
    }
}
