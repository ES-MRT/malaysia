use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use config::{FoundMouse, MouseMemory, apply_to_mice, ask_mouse, save_on_mice, saved_on_mouse};
use zbus::blocking::{Connection, connection};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{fdo, interface};

use crate::check::{Report, choose};

const NAME: &str = "org.freedesktop.ratbag1";
const ROOT: &str = "/org/freedesktop/ratbag1";
const MODEL: &str = "usb:1038:1830:0";
const RATES: [u32; 4] = [125, 250, 500, 1000];
const SLOTS: usize = 4;
const SIGNAL: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
struct Slot {
    dpi: u32,
    disabled: bool,
}

#[derive(Debug)]
struct Stored {
    slots: Vec<Slot>,
    active: usize,
    default: usize,
    rate: u32,
    led: (u32, (u32, u32, u32), u32),
    dirty: bool,
    commits: usize,
    refuses: bool,
}

#[derive(Clone)]
struct Mouse(Arc<Mutex<Stored>>);

impl Mouse {
    fn stored(&self) -> MutexGuard<'_, Stored> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Stored)) {
        let mut stored = self.stored();
        change(&mut stored);
        stored.dirty = true;
    }
}

fn path(name: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(format!("{ROOT}/{name}")).expect("a plain path")
}

struct Manager;

#[interface(name = "org.freedesktop.ratbag1.Manager")]
impl Manager {
    #[zbus(property, name = "APIVersion")]
    fn api_version(&self) -> i32 {
        2
    }

    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![path("device/hidraw9")]
    }
}

struct Device(Mouse);

#[interface(name = "org.freedesktop.ratbag1.Device")]
impl Device {
    #[zbus(property)]
    fn model(&self) -> String {
        MODEL.to_owned()
    }

    #[zbus(property)]
    fn profiles(&self) -> Vec<OwnedObjectPath> {
        vec![path("profile/0"), path("profile/1")]
    }

    fn commit(&self) -> u32 {
        let mut stored = self.0.stored();
        stored.commits += 1;
        stored.dirty = stored.refuses;
        0
    }
}

struct Profile(Mouse, bool);

#[interface(name = "org.freedesktop.ratbag1.Profile")]
impl Profile {
    #[zbus(property)]
    fn is_active(&self) -> bool {
        self.1
    }

    #[zbus(property)]
    fn is_dirty(&self) -> bool {
        self.0.stored().dirty
    }

    #[zbus(property)]
    fn resolutions(&self) -> Vec<OwnedObjectPath> {
        (0..SLOTS)
            .map(|slot| path(&format!("resolution/{slot}")))
            .collect()
    }

    #[zbus(property)]
    fn leds(&self) -> Vec<OwnedObjectPath> {
        vec![path("led/0")]
    }

    #[zbus(property)]
    fn report_rates(&self) -> Vec<u32> {
        RATES.to_vec()
    }

    #[zbus(property)]
    fn report_rate(&self) -> u32 {
        self.0.stored().rate
    }

    #[zbus(property)]
    fn set_report_rate(&self, rate: u32) {
        self.0.change(|stored| stored.rate = rate);
    }
}

struct Resolution(Mouse, usize);

#[interface(name = "org.freedesktop.ratbag1.Resolution")]
impl Resolution {
    #[zbus(property)]
    fn capabilities(&self) -> Vec<u32> {
        vec![2]
    }

    #[zbus(property)]
    fn resolutions(&self) -> Vec<u32> {
        (100..=18000).step_by(100).collect()
    }

    #[zbus(property)]
    fn resolution(&self) -> OwnedValue {
        let dpi = Value::U32(self.0.stored().slots[self.1].dpi);
        Value::Value(Box::new(dpi))
            .try_to_owned()
            .expect("a number has no file descriptor")
    }

    #[zbus(property)]
    fn set_resolution(&self, value: OwnedValue) -> zbus::Result<()> {
        let Value::Value(inner) = &*value else {
            return Err(zbus::Error::IncorrectEndian);
        };
        let dpi = u32::try_from(&**inner)?;
        self.0.change(|stored| stored.slots[self.1].dpi = dpi);
        Ok(())
    }

    #[zbus(property)]
    fn is_disabled(&self) -> bool {
        self.0.stored().slots[self.1].disabled
    }

    #[zbus(property)]
    fn set_is_disabled(&self, disabled: bool) -> zbus::Result<()> {
        let used = {
            let stored = self.0.stored();
            [stored.active, stored.default].contains(&self.1)
        };
        if disabled && used {
            return Err(zbus::Error::Unsupported);
        }
        self.0
            .change(|stored| stored.slots[self.1].disabled = disabled);
        Ok(())
    }

    fn set_active(&self) -> fdo::Result<u32> {
        if self.0.stored().slots[self.1].disabled {
            return Err(fdo::Error::Failed("the level is disabled".to_owned()));
        }
        self.0.change(|stored| stored.active = self.1);
        Ok(0)
    }

    fn set_default(&self) -> fdo::Result<u32> {
        if self.0.stored().slots[self.1].disabled {
            return Err(fdo::Error::Failed("the level is disabled".to_owned()));
        }
        self.0.change(|stored| stored.default = self.1);
        Ok(0)
    }
}

struct Led(Mouse);

#[interface(name = "org.freedesktop.ratbag1.Led")]
impl Led {
    #[zbus(property)]
    fn modes(&self) -> Vec<u32> {
        vec![0, 1, 3]
    }

    #[zbus(property)]
    fn mode(&self) -> u32 {
        self.0.stored().led.0
    }

    #[zbus(property)]
    fn set_mode(&self, mode: u32) {
        self.0.change(|stored| stored.led.0 = mode);
    }

    #[zbus(property)]
    fn color(&self) -> (u32, u32, u32) {
        self.0.stored().led.1
    }

    #[zbus(property)]
    fn set_color(&self, color: (u32, u32, u32)) {
        self.0.change(|stored| stored.led.1 = color);
    }

    #[zbus(property)]
    fn brightness(&self) -> u32 {
        self.0.stored().led.2
    }

    #[zbus(property)]
    fn set_brightness(&self, brightness: u32) {
        self.0.change(|stored| stored.led.2 = brightness);
    }
}

fn serve() -> zbus::Result<(Connection, Mouse)> {
    let slot = Slot {
        dpi: 800,
        disabled: false,
    };
    let mouse = Mouse(Arc::new(Mutex::new(Stored {
        slots: vec![slot; SLOTS],
        active: 3,
        default: 3,
        rate: 1000,
        led: (1, (0, 0, 255), 255),
        dirty: false,
        commits: 0,
        refuses: false,
    })));
    let mut bus = connection::Builder::system()?
        .name(NAME)?
        .serve_at(ROOT, Manager)?
        .serve_at(path("device/hidraw9"), Device(mouse.clone()))?
        .serve_at(path("profile/0"), Profile(mouse.clone(), false))?
        .serve_at(path("profile/1"), Profile(mouse.clone(), true))?
        .serve_at(path("led/0"), Led(mouse.clone()))?;
    for slot in 0..SLOTS {
        bus = bus.serve_at(
            path(&format!("resolution/{slot}")),
            Resolution(mouse.clone(), slot),
        )?;
    }
    Ok((bus.build()?, mouse))
}

pub fn hold(seconds: u64) -> Result<(), String> {
    let (_bus, mouse) = serve().map_err(|error| error.to_string())?;
    std::thread::sleep(Duration::from_secs(seconds));
    println!("{:?}", mouse.stored());
    Ok(())
}

pub fn check() -> Result<(), String> {
    run()
        .map_err(|error| error.to_string())
        .and_then(Report::outcome)
}

fn found() -> io::Result<FoundMouse> {
    let mut mouse = config::mice(&config::input_devices())
        .into_iter()
        .find(|mouse| mouse.model_key() == "1038:1830")
        .ok_or_else(|| io::Error::other("no 1038:1830 mouse in /proc/bus/input/devices"))?;
    ask_mouse(&mut mouse);
    Ok(mouse)
}

fn run() -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("mouse-lab-ratbag-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    unsafe {
        std::env::set_var("MALAYSIA_CONFIG_DIR", &folder);
        std::env::set_var("XDG_STATE_HOME", folder.join("state"));
    }
    let mut report = Report::default();
    report.expect(
        "without the service, Settings says that it is needed",
        found()?.abilities.memory,
        MouseMemory::NeedsRatbag,
    );
    let own = |key, value: config::StoredValue| choose(0x1038, 0x1830, key, value);
    own("speed-levels", vec![450, 1600].into())?;
    own("save-on-mouse", true.into())?;
    save_on_mice(true);
    let (bus, mouse) = serve().map_err(io::Error::other)?;
    let steel = found()?;
    report.expect(
        "a change made without the service waits for it and is not a failure",
        saved_on_mouse(&steel).failed,
        false,
    );
    own("save-on-mouse", false.into())?;
    report.expect(
        "the levels, rates and lights are the ones the service lists",
        (
            steel.abilities.levels,
            &steel.abilities.report_rates,
            steel.abilities.lights,
            steel.abilities.memory,
        ),
        (SLOTS, &RATES.to_vec(), true, MouseMemory::Always),
    );
    own("speed-level", 1.into())?;
    own("report-rate", 500.into())?;
    own("light-effect", "breathe".into())?;
    own("light-brightness", 0.5.into())?;
    apply_to_mice(true);
    save_on_mice(true);
    report.expect(
        "nothing is written until saving is chosen",
        mouse.stored().commits,
        0,
    );
    own("save-on-mouse", true.into())?;
    apply_to_mice(true);
    save_on_mice(true);
    {
        let stored = mouse.stored();
        report.expect(
            "two levels at the nearest step, and the other two off",
            stored
                .slots
                .iter()
                .map(|slot| (slot.dpi, slot.disabled))
                .collect::<Vec<_>>(),
            [(400, false), (1600, false), (800, true), (800, true)],
        );
        report.expect(
            "level 2 in use and by default, 500 Hz",
            (stored.active, stored.default, stored.rate),
            (1, 1, 500),
        );
        report.expect("breathing at half", (stored.led.0, stored.led.2), (3, 127));
        report.expect("one write", (stored.commits, stored.dirty), (1, false));
    }
    save_on_mice(true);
    report.expect(
        "the same choice is not written again",
        mouse.stored().commits,
        1,
    );
    mouse.stored().refuses = true;
    own("speed-level", 0.into())?;
    save_on_mice(true);
    save_on_mice(true);
    report.expect(
        "a refused write is told and not tried again",
        (mouse.stored().commits, saved_on_mouse(&steel).failed),
        (2, true),
    );
    mouse.stored().refuses = false;
    own("speed-levels", vec![450, 1700, 2000].into())?;
    save_on_mice(true);
    report.expect(
        "another change is tried",
        (mouse.stored().commits, saved_on_mouse(&steel).failed),
        (3, false),
    );
    let (sender, probed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        config::watch_ratbag(|| {
            let _ = sender.send(());
        })
    });
    let manager = bus
        .object_server()
        .interface::<_, Manager>(ROOT)
        .map_err(io::Error::other)?;
    let heard = (0..20).any(|_| {
        let emitter: &SignalEmitter = manager.signal_emitter();
        let _ = zbus::block_on(manager.get().devices_changed(emitter));
        probed.recv_timeout(SIGNAL / 20).is_ok()
    });
    report.expect(
        "the service probing the mice is heard, so ours are set again",
        heard,
        true,
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(report)
}
