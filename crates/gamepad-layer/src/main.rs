mod felt;
mod focused;
mod forces;
mod notices;
mod rig;

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use config::{
    Action, Adaptive, Chord, GameControllers, GameModeChoice, Keyboard, PadAction, Profile,
};
use gamepads::codes::{BTN_GEAR_DOWN, BTN_GEAR_UP, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
use gamepads::devices::{Controller, DEVICES, OWN_PHYS, controllers};
use gamepads::evdev::{
    ABS_COUNT, AbsInfo, Device, EV_FF, EV_KEY, EV_REL, EV_SYN, Event, FF_COUNT, KEY_COUNT,
};
use gamepads::remap::{Remap, Sent};
use gamepads::uinput::{Blueprint, Request, Virtual};

use felt::Felt;

const RESCAN: Duration = Duration::from_secs(1);
const LIGHTS_TRIED: u8 = 3;
const WAIT_MS: i32 = 250;
const NONE_CONNECTED_WAIT_MS: i32 = 30_000;
const MOVING_WAIT_MS: i32 = 10;
const FELT_WAIT_MS: i32 = 25;
const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;
const MODIFIERS: [u16; 4] = [29, 56, 42, 125];
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_HWHEEL: u16 = 6;
const REL_WHEEL: u16 = 8;
const BUS_BLUETOOTH: u16 = 5;
const BLUEZ: &str = "org.bluez";
const BLUEZ_DEVICE: &str = "org.bluez.Device1";
const SCREENSHOT: &str = "org.malaysia.Screenshot";
const SCREENSHOT_PATH: &str = "/org/malaysia/Screenshot";
const DOCK: &str = "org.malaysia.Dock";
const DOCK_PATH: &str = "/org/malaysia/Dock";

static ENDED: AtomicBool = AtomicBool::new(false);

struct Pad {
    controller: Controller,
    real: Device,
    copy: Virtual,
    remap: Remap,
    rig: Option<rig::Rig>,
    wheel: Option<String>,
    profile: Profile,
    shaped_for: Option<(String, u64)>,
    number: Option<usize>,
    lights_left: u8,
    effects: HashMap<i16, i16>,
    touchpad: Option<Device>,
    motion: Option<Device>,
    motion_free: bool,
    watched: Option<i32>,
    openers: u32,
    off_asked: Option<Duration>,
    felt: Felt,
}

extern "C" fn end(_: libc::c_int) {
    ENDED.store(true, Ordering::Relaxed);
}

fn main() -> io::Result<()> {
    for signal in [libc::SIGTERM, libc::SIGINT] {
        unsafe { libc::signal(signal, end as *const () as libc::sighandler_t) };
    }
    let focused = focused::follow();
    let notices = notices::follow();
    let started = Instant::now();
    let opened = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    let devices = File::open(DEVICES).ok();
    let keys = Virtual::create(&keys_blueprint())?;
    let mut pads: Vec<Pad> = Vec::new();
    let mut settings = GameControllers::load();
    let mut generation = 0u64;
    let mut stored = modified();
    let mut scanned = Instant::now() - RESCAN;
    let mut greets = false;
    let mut sent = Vec::new();
    let mut events = [Event::default(); 64];
    while !ENDED.load(Ordering::Relaxed) {
        let rescanned = scanned.elapsed() >= RESCAN;
        if rescanned {
            scanned = Instant::now();
            if modified() != stored {
                stored = modified();
                settings = GameControllers::load();
                generation += 1;
            }
            let connected = rescan(
                &mut pads,
                &settings,
                &keys,
                started.elapsed(),
                greets,
                &mut sent,
            );
            greets = true;
            if !connected && let Some(devices) = &devices {
                poll(&[devices.as_raw_fd()], NONE_CONNECTED_WAIT_MS);
                notices.store(false, Ordering::Relaxed);
                scanned = Instant::now() - RESCAN;
                continue;
            }
            for pad in &mut pads {
                watch(opened, pad);
            }
        }
        let app = focused.lock().map(|app| app.clone()).unwrap_or_default();
        let noticed = notices.swap(false, Ordering::Relaxed);
        let mut connected = 0;
        for pad in &mut pads {
            let mut relit = pad.number.replace(connected) != Some(connected);
            if pad.shaped_for.as_ref() != Some(&(app.clone(), generation)) {
                let heard = pad.shaped_for.as_ref().map(|_| pad.profile.device);
                let felt = pad.shaped_for.as_ref().map(|_| trigger_feel(&pad.profile));
                let key = pad.wheel.as_ref().unwrap_or(&pad.controller.key);
                pad.profile = settings.effective(key, &app);
                if *key != pad.controller.key {
                    pad.profile.buttons.clear();
                }
                if let Some(assigned) = settings.controllers.get(&pad.controller.key) {
                    pad.remap.identify(&assigned.identified);
                }
                pad.shaped_for = Some((app.clone(), generation));
                let _ = pad.real.set_gain(gain(&settings, pad));
                relit |=
                    heard != Some(pad.profile.device) || felt != Some(trigger_feel(&pad.profile));
                if heard != Some(pad.profile.device) {
                    gamepads::audio::apply(&pad.controller, &pad.profile.device);
                }
                if let Some(touchpad) = &pad.touchpad {
                    let _ = touchpad.grab(!pad.profile.device.touchpad_mouse);
                }
                if let Some(rig) = &mut pad.rig {
                    rig.shape(&pad.real, &mut pad.remap, &pad.profile);
                    if rig.outgrown()
                        && let Err(error) = copy_again(pad)
                    {
                        eprintln!("the wheel's copy keeps the controls it had: {error}");
                    }
                }
            }
            if relit {
                pad.lights_left = LIGHTS_TRIED;
            }
            if relit || rescanned && pad.lights_left > 0 {
                light(pad, connected);
            }
            let gain = gain(&settings, pad);
            pad.felt.announce(
                &pad.real,
                &pad.profile.rumble,
                noticed,
                gain,
                started.elapsed(),
            );
            connected += usize::from(!pad.controller.kind.is_rig());
        }
        let now = started.elapsed();
        let timeout = if pads.iter().any(moving) {
            MOVING_WAIT_MS
        } else if pads.iter().any(|pad| pad.felt.busy(now)) {
            FELT_WAIT_MS
        } else {
            WAIT_MS
        };
        wait(&pads, opened, timeout);
        count_openers(opened, &mut pads);
        let now = started.elapsed();
        pads.retain_mut(|pad| {
            pad.remap.navigating = settings.navigate_system && pad.openers == 0;
            loop {
                match pad.real.read_into(&mut events) {
                    Ok(0) => break,
                    Ok(read) => {
                        for event in &events[..read] {
                            pad.remap
                                .event(&settings, &pad.profile, *event, now, &mut sent);
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => return false,
                }
            }
            pad.remap.tick(&settings, now, &mut sent);
            if let Some(rig) = &mut pad.rig {
                rig.pass_own(&pad.profile, &pad.remap, now, &mut sent);
                rig.read(&settings, &pad.profile, &pad.remap, now, &mut sent);
                rig.follow_time(&pad.profile, &pad.remap, now, &mut sent);
            }
            deliver(pad, &keys, &mut sent);
            free_motion(pad);
            turn_off_when_idle(&settings, pad, now);
            let factor = gain(&settings, pad);
            let Pad {
                real,
                copy,
                effects,
                rig,
                profile,
                remap,
                felt,
                ..
            } = pad;
            if let Some(rig) = rig {
                rig.push(real, profile, remap, now);
                for request in rig.forces.games_again(&profile.force) {
                    forward(real, effects, factor, request);
                }
            }
            let kept = copy
                .requests(|request| {
                    felt.heard(&request, now);
                    let request = match rig {
                        Some(rig) => rig.forces.game_asks(request, &profile.force),
                        None => request,
                    };
                    forward(real, effects, factor, request)
                })
                .is_ok();
            felt.follow(real, profile, remap, factor, now);
            kept
        });
    }
    for pad in &mut pads {
        pad.felt.end();
        if let Some(rig) = &mut pad.rig {
            rig.end(&pad.real, &pad.profile);
        }
    }
    Ok(())
}

fn modified() -> Option<SystemTime> {
    std::fs::metadata(config::domain_path("game-controllers"))
        .and_then(|meta| meta.modified())
        .ok()
}

fn moving(pad: &Pad) -> bool {
    pad.rig.as_ref().is_some_and(|rig| rig.moving(&pad.profile))
}

fn wait(pads: &[Pad], opened: i32, timeout: i32) {
    let files: Vec<i32> = pads
        .iter()
        .flat_map(|pad| {
            [
                pad.real.file().as_raw_fd(),
                pad.copy.device().file().as_raw_fd(),
            ]
            .into_iter()
            .chain(pad.rig.iter().flat_map(rig::Rig::files))
        })
        .chain([opened])
        .collect();
    poll(&files, timeout);
}

fn poll(files: &[i32], timeout: i32) {
    let mut fds: Vec<libc::pollfd> = files
        .iter()
        .map(|&fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
}

fn watch(opened: i32, pad: &mut Pad) {
    if pad.watched.is_some() {
        return;
    }
    let Some(node) = pad.copy.sysname().ok().and_then(|sysname| {
        std::fs::read_dir(format!("/sys/devices/virtual/input/{sysname}"))
            .ok()?
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|name| name.starts_with("event"))
    }) else {
        return;
    };
    let Ok(path) = std::ffi::CString::new(format!("/dev/input/{node}")) else {
        return;
    };
    let mask = libc::IN_OPEN | libc::IN_CLOSE;
    let watched = unsafe { libc::inotify_add_watch(opened, path.as_ptr(), mask) };
    pad.watched = (watched >= 0).then_some(watched);
    pad.openers = openers_now(path.to_str().unwrap_or_default());
}

fn openers_now(node: &str) -> u32 {
    let processes = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    let open_files = processes
        .filter_map(|process| std::fs::read_dir(process.path().join("fd")).ok())
        .flatten()
        .flatten();
    open_files
        .filter(|file| {
            std::fs::read_link(file.path()).is_ok_and(|target| target.as_os_str() == node)
        })
        .count() as u32
}

fn count_openers(opened: i32, pads: &mut [Pad]) {
    let mut told = [0u8; 4096];
    loop {
        let read = unsafe { libc::read(opened, told.as_mut_ptr().cast(), told.len()) };
        let Some(read) = usize::try_from(read).ok().filter(|read| *read > 0) else {
            return;
        };
        let mut start = 0;
        while start + 16 <= read {
            let word = |at: usize| {
                told[start + at..start + at + 4]
                    .try_into()
                    .unwrap_or_default()
            };
            let watched = i32::from_ne_bytes(word(0));
            let mask = u32::from_ne_bytes(word(4));
            let named = u32::from_ne_bytes(word(12)) as usize;
            start += 16 + named;
            let Some(pad) = pads.iter_mut().find(|pad| pad.watched == Some(watched)) else {
                continue;
            };
            if mask & libc::IN_OPEN != 0 {
                pad.openers += 1;
            }
            if mask & libc::IN_CLOSE != 0 {
                pad.openers = pad.openers.saturating_sub(1);
            }
        }
    }
}

fn free_motion(pad: &mut Pad) {
    let free = pad.remap.motion_wanted(&pad.profile);
    if let Some(motion) = &pad.motion
        && free != pad.motion_free
        && motion.grab(!free).is_ok()
    {
        pad.motion_free = free;
    }
}

fn turn_off_when_idle(settings: &GameControllers, pad: &mut Pad, now: Duration) {
    let idle = Duration::from_secs(u64::from(settings.turn_off_minutes) * 60);
    let main = &pad.controller.main;
    if settings.turn_off_minutes == 0
        || main.id.bus != BUS_BLUETOOTH
        || main.uniq.is_empty()
        || now - pad.remap.used_at < idle
        || pad.off_asked == Some(pad.remap.used_at)
    {
        return;
    }
    pad.off_asked = Some(pad.remap.used_at);
    let address = main.uniq.clone();
    std::thread::spawn(move || {
        if let Err(error) = disconnect(&address) {
            eprintln!("an idle controller was not turned off: {error}");
        }
    });
}

fn disconnect(address: &str) -> zbus::Result<()> {
    let bus = zbus::blocking::Connection::system()?;
    let objects: HashMap<
        zbus::zvariant::OwnedObjectPath,
        HashMap<String, HashMap<String, zbus::zvariant::OwnedValue>>,
    > = bus
        .call_method(
            Some(BLUEZ),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )?
        .body()
        .deserialize()?;
    let device = objects.iter().find_map(|(path, interfaces)| {
        let known = interfaces.get(BLUEZ_DEVICE)?.get("Address")?;
        let known: &str = known.downcast_ref().ok()?;
        known.eq_ignore_ascii_case(address).then_some(path)
    });
    match device {
        Some(path) => bus
            .call_method(Some(BLUEZ), path, Some(BLUEZ_DEVICE), "Disconnect", &())
            .map(drop),
        None => Ok(()),
    }
}

fn rescan(
    pads: &mut Vec<Pad>,
    settings: &GameControllers,
    keys: &Virtual,
    now: Duration,
    fresh: bool,
    sent: &mut Vec<Sent>,
) -> bool {
    let present = controllers(&std::fs::read_to_string(DEVICES).unwrap_or_default());
    let connected = !present.is_empty();
    let [alone, parts] =
        gamepads::rig::joined(present, |wheel| settings.effective(wheel, "").wheel.joined);
    pads.retain(|pad| {
        alone.iter().chain(&parts).any(|controller| {
            controller.key == pad.controller.key
                && controller.main.event == pad.controller.main.event
        })
    });
    if let Some(pad) = wheel_of(pads) {
        if let Some(rig) = &mut pad.rig {
            rig.keep(&parts, &pad.profile, &pad.remap, now, sent);
        }
        deliver(pad, keys, sent);
    }
    let left_alone = |pads: &mut Vec<Pad>, controller: Controller| {
        if pads.iter().any(|pad| pad.controller.key == controller.key) {
            return;
        }
        match layered(controller, now, fresh) {
            Ok(pad) => pads.push(pad),
            Err(error) => eprintln!("a controller is left as it is: {error}"),
        }
    };
    for controller in alone {
        left_alone(pads, controller);
    }
    for part in parts {
        let joins = wheel_of(pads)
            .and_then(|pad| pad.rig.as_mut())
            .is_some_and(|rig| rig.takes(&part));
        if !joins {
            left_alone(pads, part);
            continue;
        }
        pads.retain(|pad| pad.controller.key != part.key);
        let Some(pad) = wheel_of(pads) else { continue };
        let Some(rig) = pad.rig.as_mut().filter(|rig| !rig.has(&part)) else {
            continue;
        };
        match rig.join(part, now) {
            Ok(()) => pad.shaped_for = None,
            Err(error) => eprintln!("a part of the wheel is left as it is: {error}"),
        }
    }
    let wheel = wheel_of(pads).map(|pad| pad.controller.key.clone());
    for pad in pads.iter_mut().filter(|pad| pad.rig.is_some()) {
        if pad.wheel != wheel {
            pad.wheel.clone_from(&wheel);
            pad.shaped_for = None;
        }
    }
    connected
}

fn wheel_of(pads: &mut [Pad]) -> Option<&mut Pad> {
    pads.iter_mut()
        .find(|pad| pad.controller.kind == gamepads::Kind::Wheel)
}

fn ranges(real: &Device, axes: &[u16]) -> io::Result<[AbsInfo; ABS_COUNT]> {
    let mut infos = [AbsInfo::default(); ABS_COUNT];
    for code in axes {
        if let Some(info) = infos.get_mut(usize::from(*code)) {
            *info = real.axis(*code)?;
        }
    }
    Ok(infos)
}

fn copy_of(
    controller: &Controller,
    keys: Vec<u16>,
    axes: &[u16],
    infos: &[AbsInfo; ABS_COUNT],
    effects: Vec<u16>,
) -> io::Result<Virtual> {
    let still = |code: &u16| AbsInfo {
        fuzz: 0,
        flat: 0,
        ..infos[usize::from(*code)]
    };
    Virtual::create(&Blueprint {
        name: controller.main.name.clone(),
        id: controller.main.id,
        phys: format!("{OWN_PHYS}/{}", controller.key),
        keys,
        axes: axes.iter().map(|code| (*code, still(code))).collect(),
        effects,
        ..Blueprint::default()
    })
}

fn copy_again(pad: &mut Pad) -> io::Result<()> {
    let Some(rig) = &mut pad.rig else {
        return Ok(());
    };
    pad.copy = copy_of(
        &pad.controller,
        rig.offered.keys.clone(),
        &rig.offered.axes,
        &rig.infos,
        rig.forces.offered.clone(),
    )?;
    rig.copied_again();
    for (_, id) in pad.effects.drain() {
        let _ = pad.real.erase(id);
    }
    pad.watched = None;
    pad.openers = 0;
    Ok(())
}

fn layered(controller: Controller, now: Duration, fresh: bool) -> io::Result<Pad> {
    let real = Device::open(controller.main.path(), true)?;
    let infos = ranges(&real, &controller.main.axes)?;
    let mut keys = controller.main.keys.clone();
    if controller.kind.is_rig() {
        keys.extend([BTN_GEAR_DOWN, BTN_GEAR_UP]);
    }
    if controller.kind == gamepads::Kind::Generic {
        keys.extend(gamepads::remap::IDENTIFIED.map(|(_, standard)| standard));
    }
    keys.sort_unstable();
    keys.dedup();
    let effects = match controller.main.vibrates {
        true => real.codes::<{ FF_COUNT / 8 }>(EV_FF)?.ones().collect(),
        false => Vec::new(),
    };
    let rig = controller
        .kind
        .is_rig()
        .then(|| rig::Rig::new(&controller, &keys, &infos, &effects));
    let copy = copy_of(&controller, keys, &controller.main.axes, &infos, effects)?;
    real.grab(true)?;
    let mut remap = Remap::new(controller.kind, &controller.main, infos);
    remap.used_at = now;
    let opened = |found: &Option<gamepads::devices::Found>| {
        found
            .as_ref()
            .and_then(|found| Device::open(found.path(), false).ok())
    };
    Ok(Pad {
        touchpad: opened(&controller.touchpad),
        motion: opened(&controller.motion),
        felt: Felt::new(&controller, fresh),
        controller,
        real,
        copy,
        remap,
        rig,
        wheel: None,
        profile: Profile::default(),
        shaped_for: None,
        number: None,
        lights_left: 0,
        effects: HashMap::new(),
        motion_free: true,
        watched: None,
        openers: 0,
        off_asked: None,
    })
}

fn light(pad: &mut Pad, connected: usize) {
    pad.lights_left -= 1;
    let reached = pad.felt.reach(&pad.controller);
    let lit = gamepads::lights::light(&pad.controller, &pad.profile.device, connected)
        .and_then(|_| gamepads::dualsense::set(&pad.controller, &pad.profile))
        .and(reached);
    if let Err(error) = lit
        && pad.lights_left == 0
    {
        eprintln!(
            "{} keeps its lights and triggers: {error}",
            pad.controller.name()
        );
    }
}

fn trigger_feel(profile: &Profile) -> (Adaptive, f32) {
    (profile.triggers.adaptive, profile.rumble.haptics)
}

fn gain(settings: &GameControllers, pad: &Pad) -> f32 {
    let profile = &pad.profile;
    match &pad.rig {
        Some(rig) => rig.forces.total(&profile.force),
        None if settings.vibration && profile.rumble.on => profile.rumble.intensity,
        None => 0.0,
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
            Sent::Pointer(x, y) => keys.emit(&[
                Event::new(EV_REL, REL_X, x),
                Event::new(EV_REL, REL_Y, y),
                Event::new(EV_SYN, 0, 0),
            ]),
            Sent::Scroll(across, down) => keys.emit(&[
                Event::new(EV_REL, REL_HWHEEL, across),
                Event::new(EV_REL, REL_WHEEL, down),
                Event::new(EV_SYN, 0, 0),
            ]),
            Sent::OpenHomeApp => open_app(GameControllers::load().home_app),
        };
    }
}

fn run(keys: &Virtual, action: PadAction) -> io::Result<()> {
    match action {
        PadAction::Screenshot => shortcut(keys, Action::SaveScreen),
        PadAction::Recording => toggle_recording(),
        PadAction::SaveReplay => shortcut(keys, Action::SaveReplay),
        PadAction::Haibara => shortcut(keys, Action::Search),
        PadAction::VolumeUp => tap(keys, &[KEY_VOLUMEUP]),
        PadAction::VolumeDown => tap(keys, &[KEY_VOLUMEDOWN]),
        PadAction::GameMode => {
            std::thread::spawn(toggle_game_mode);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn open_app(app_id: String) -> io::Result<()> {
    if app_id.is_empty() {
        return Ok(());
    }
    std::thread::spawn(move || {
        let opened = zbus::blocking::Connection::session().and_then(|bus| {
            bus.call_method(Some(DOCK), DOCK_PATH, Some(DOCK), "OpenApp", &(&app_id,))
        });
        if let Err(error) = opened {
            eprintln!("{app_id} was not opened: {error}");
        }
    });
    Ok(())
}

fn toggle_recording() -> io::Result<()> {
    std::thread::spawn(|| {
        let toggled = zbus::blocking::Connection::session().and_then(|bus| {
            bus.call_method(
                Some(SCREENSHOT),
                SCREENSHOT_PATH,
                Some(SCREENSHOT),
                "ToggleRecording",
                &(),
            )
        });
        if let Err(error) = toggled {
            eprintln!("the recording was not started or stopped: {error}");
        }
    });
    Ok(())
}

fn shortcut(keys: &Virtual, shortcut: Action) -> io::Result<()> {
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

fn toggle_game_mode() {
    static TOGGLING: Mutex<()> = Mutex::new(());
    let _toggling = TOGGLING.lock().unwrap_or_else(PoisonError::into_inner);
    let next = match config::GameMode::load().mode {
        GameModeChoice::On => GameModeChoice::Automatic,
        _ => GameModeChoice::On,
    };
    if let Err(error) = config::store("game-mode", "mode", next.key()) {
        eprintln!("Game Mode was not changed: {error}");
    }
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
        relative: vec![REL_X, REL_Y, REL_HWHEEL, REL_WHEEL],
        ..Blueprint::default()
    }
}
