mod focused;

use std::collections::HashMap;
use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant, SystemTime};

use config::{Action, Chord, GameControllers, GameModeChoice, Keyboard, PadAction, Profile};
use gamepads::codes::{BTN_GEAR_DOWN, BTN_GEAR_UP, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
use gamepads::devices::{Controller, DEVICES, OWN_PHYS, controllers};
use gamepads::evdev::{
    ABS_COUNT, AbsInfo, Device, EV_FF, EV_KEY, EV_SYN, Event, FF_COUNT, KEY_COUNT,
};
use gamepads::remap::{Remap, Sent};
use gamepads::uinput::{Blueprint, Request, Virtual};

const RESCAN: Duration = Duration::from_secs(1);
const WAIT_MS: i32 = 250;
const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;
const MODIFIERS: [u16; 4] = [29, 56, 42, 125];
const REL_X: u16 = 0;
const REL_Y: u16 = 1;

struct Pad {
    controller: Controller,
    real: Device,
    copy: Virtual,
    remap: Remap,
    profile: Profile,
    shaped_for: Option<(String, u64)>,
    effects: HashMap<i16, i16>,
}

fn main() -> io::Result<()> {
    let focused = focused::follow();
    let keys = Virtual::create(&keys_blueprint())?;
    let mut pads: Vec<Pad> = Vec::new();
    let mut settings = GameControllers::load();
    let mut generation = 0u64;
    let mut stored = modified();
    let mut scanned = Instant::now() - RESCAN;
    let mut sent = Vec::new();
    let mut events = [Event::default(); 64];
    loop {
        if scanned.elapsed() >= RESCAN {
            scanned = Instant::now();
            rescan(&mut pads);
            if modified() != stored {
                stored = modified();
                settings = GameControllers::load();
                generation += 1;
            }
        }
        let app = focused.lock().map(|app| app.clone()).unwrap_or_default();
        for pad in &mut pads {
            if pad.shaped_for.as_ref() != Some(&(app.clone(), generation)) {
                let heard = pad.shaped_for.as_ref().map(|_| pad.profile.device);
                pad.profile = settings.effective(&pad.controller.key, &app);
                pad.shaped_for = Some((app.clone(), generation));
                let _ = pad.real.set_gain(gain(&settings, pad));
                if heard != Some(pad.profile.device) {
                    gamepads::audio::apply(&pad.controller, &pad.profile.device);
                }
                if let Some(degrees) = (pad.controller.kind == gamepads::Kind::Wheel
                    && !pad.profile.wheel.game_chooses)
                    .then_some(pad.profile.wheel.rotation)
                {
                    let _ = pad.controller.main.set_rotation(degrees);
                }
            }
        }
        wait(&pads);
        pads.retain_mut(|pad| {
            loop {
                match pad.real.read_into(&mut events) {
                    Ok(0) => break,
                    Ok(read) => {
                        for event in &events[..read] {
                            pad.remap.event(&pad.profile, *event, &mut sent);
                        }
                        deliver(pad, &keys, &mut sent);
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => return false,
                }
            }
            let factor = gain(&settings, pad);
            let Pad {
                real,
                copy,
                effects,
                ..
            } = pad;
            copy.requests(|request| forward(real, effects, factor, request))
                .is_ok()
        });
    }
}

fn modified() -> Option<SystemTime> {
    std::fs::metadata(config::domain_path("game-controllers"))
        .and_then(|meta| meta.modified())
        .ok()
}

fn wait(pads: &[Pad]) {
    let mut fds: Vec<libc::pollfd> = pads
        .iter()
        .flat_map(|pad| {
            [
                pad.real.file().as_raw_fd(),
                pad.copy.device().file().as_raw_fd(),
            ]
        })
        .map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, WAIT_MS) };
}

fn rescan(pads: &mut Vec<Pad>) {
    let present = controllers(&std::fs::read_to_string(DEVICES).unwrap_or_default());
    pads.retain(|pad| {
        present.iter().any(|controller| {
            controller.key == pad.controller.key
                && controller.main.event == pad.controller.main.event
        })
    });
    for controller in present {
        if pads.iter().any(|pad| pad.controller.key == controller.key) {
            continue;
        }
        match layered(controller) {
            Ok(pad) => pads.push(pad),
            Err(error) => eprintln!("a controller is left as it is: {error}"),
        }
    }
}

fn layered(controller: Controller) -> io::Result<Pad> {
    let real = Device::open(controller.main.path(), true)?;
    let mut infos = [AbsInfo::default(); ABS_COUNT];
    for code in &controller.main.axes {
        if let Some(info) = infos.get_mut(usize::from(*code)) {
            *info = real.axis(*code)?;
        }
    }
    let mut keys = controller.main.keys.clone();
    if controller.kind.is_rig() {
        keys.extend([BTN_GEAR_DOWN, BTN_GEAR_UP]);
        keys.sort_unstable();
        keys.dedup();
    }
    let effects = match controller.main.vibrates {
        true => real.codes::<{ FF_COUNT / 8 }>(EV_FF)?.ones().collect(),
        false => Vec::new(),
    };
    let copy = Virtual::create(&Blueprint {
        name: controller.main.name.clone(),
        id: controller.main.id,
        phys: format!("{OWN_PHYS}/{}", controller.key),
        keys,
        axes: controller
            .main
            .axes
            .iter()
            .map(|code| {
                (
                    *code,
                    AbsInfo {
                        fuzz: 0,
                        flat: 0,
                        ..infos[usize::from(*code)]
                    },
                )
            })
            .collect(),
        effects,
        ..Blueprint::default()
    })?;
    real.grab(true)?;
    let remap = Remap::new(controller.kind, &controller.main, infos);
    Ok(Pad {
        controller,
        real,
        copy,
        remap,
        profile: Profile::default(),
        shaped_for: None,
        effects: HashMap::new(),
    })
}

fn gain(settings: &GameControllers, pad: &Pad) -> f32 {
    let profile = &pad.profile;
    match pad.controller.kind.is_rig() {
        true if profile.force.on => profile.force.total,
        false if settings.vibration && profile.rumble.on => profile.rumble.intensity,
        _ => 0.0,
    }
}

fn forward(real: &Device, effects: &mut HashMap<i16, i16>, factor: f32, request: Request) -> i32 {
    let answer = match request {
        Request::Upload(mut effect) => {
            let copied = effect.id;
            effect.id = effects.get(&copied).copied().unwrap_or(-1);
            real.upload(&mut effect).map(|id| {
                effects.insert(copied, id);
            })
        }
        Request::Erase(copied) => match effects.remove(&copied) {
            Some(id) => real.erase(id),
            None => Ok(()),
        },
        Request::Play(copied, playing) => match effects.get(&copied) {
            Some(id) => real.play(*id, playing),
            None => Ok(()),
        },
        Request::Gain(level) => real.set_gain(level as f32 / f32::from(u16::MAX) * factor),
    };
    answer.map_or_else(|error| -error.raw_os_error().unwrap_or(libc::EIO), |_| 0)
}

fn deliver(pad: &Pad, keys: &Virtual, sent: &mut Vec<Sent>) {
    for message in sent.drain(..) {
        let _ = match message {
            Sent::Pad(event) => pad.copy.emit(&[event]),
            Sent::Key(code, value) => {
                keys.emit(&[Event::new(EV_KEY, code, value), Event::new(EV_SYN, 0, 0)])
            }
            Sent::Action(action) => run(keys, action),
        };
    }
}

fn run(keys: &Virtual, action: PadAction) -> io::Result<()> {
    let shortcut = match action {
        PadAction::Screenshot => Action::SaveScreen,
        PadAction::Recording => Action::CaptureTool,
        PadAction::Haibara => Action::Search,
        PadAction::VolumeUp => return tap(keys, &[KEY_VOLUMEUP]),
        PadAction::VolumeDown => return tap(keys, &[KEY_VOLUMEDOWN]),
        PadAction::GameMode => return toggle_game_mode(),
        _ => return Ok(()),
    };
    let keyboard = Keyboard::load();
    let Some(chord) = keyboard.keys_of(shortcut).and_then(Chord::parse) else {
        return Ok(());
    };
    let Some(key) = gamepads::keys::of_name(chord.key) else {
        return Ok(());
    };
    let held = [
        chord.held.control,
        chord.held.option,
        chord.held.shift,
        chord.held.command,
    ];
    let mut pressed: Vec<u16> = MODIFIERS
        .iter()
        .zip(held)
        .filter(|(_, on)| *on)
        .map(|(code, _)| *code)
        .collect();
    pressed.push(key);
    tap(keys, &pressed)
}

fn tap(keys: &Virtual, pressed: &[u16]) -> io::Result<()> {
    let syn = Event::new(EV_SYN, 0, 0);
    for code in pressed {
        keys.emit(&[Event::new(EV_KEY, *code, 1), syn])?;
    }
    for code in pressed.iter().rev() {
        keys.emit(&[Event::new(EV_KEY, *code, 0), syn])?;
    }
    Ok(())
}

fn toggle_game_mode() -> io::Result<()> {
    let next = match config::GameMode::load().mode {
        GameModeChoice::On => GameModeChoice::Automatic,
        _ => GameModeChoice::On,
    };
    config::store("game-mode", "mode", next.key())
}

fn keys_blueprint() -> Blueprint {
    let mut keys: Vec<u16> = gamepads::keys::all()
        .chain([
            BTN_LEFT,
            BTN_RIGHT,
            BTN_MIDDLE,
            KEY_VOLUMEDOWN,
            KEY_VOLUMEUP,
        ])
        .chain(MODIFIERS)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys.retain(|code| usize::from(*code) < KEY_COUNT);
    Blueprint {
        name: "Malaysia game controller keys".to_owned(),
        phys: OWN_PHYS.to_owned(),
        keys,
        relative: vec![REL_X, REL_Y],
        ..Blueprint::default()
    }
}
