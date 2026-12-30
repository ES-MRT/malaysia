use std::io;
use std::time::Duration;

use zbus::blocking::proxy::{Builder, Proxy};
use zbus::blocking::{Connection, connection};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::hidpp::{BREATHING, CYCLE, DISABLED, Look, nearest};
use crate::mouse_memory::Wanted;
use crate::{FoundMouse, MouseAbilities, MouseMemory};

const NAME: &str = "org.freedesktop.ratbag1";
const ROOT: &str = "/org/freedesktop/ratbag1";
const MANAGER: &str = "org.freedesktop.ratbag1.Manager";
const DEVICE: &str = "org.freedesktop.ratbag1.Device";
const PROFILE: &str = "org.freedesktop.ratbag1.Profile";
const RESOLUTION: &str = "org.freedesktop.ratbag1.Resolution";
const LED: &str = "org.freedesktop.ratbag1.Led";
const VERSION: i32 = 2;
const CAN_DISABLE: u32 = 2;
const LED_OFF: u32 = 0;
const LED_ON: u32 = 1;
const LED_CYCLE: u32 = 2;
const LED_BREATHING: u32 = 3;
const ANSWER: Duration = Duration::from_secs(10);
const PROBE_TRIES: usize = 5;
const PROBE_PAUSE: Duration = Duration::from_millis(200);
const COMMIT_TRIES: usize = 50;
const COMMIT_PAUSE: Duration = Duration::from_millis(100);
const VENDORS: [u16; 9] = [
    0x04d9, 0x0b05, 0x1038, 0x1d50, 0x1e7d, 0x1ea7, 0x258a, 0x28da, 0x3794,
];

pub struct RatbagMouse {
    bus: Connection,
    device: Proxy<'static>,
    profile: Proxy<'static>,
}

pub fn knows(vendor: u16) -> bool {
    VENDORS.contains(&vendor)
}

fn at(
    bus: &Connection,
    path: impl TryInto<OwnedObjectPath, Error: Into<zbus::Error>>,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    Builder::new(bus)
        .destination(NAME)?
        .path(path.try_into().map_err(Into::into)?)?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
}

fn open() -> zbus::Result<(Connection, Proxy<'static>)> {
    let bus = connection::Builder::system()?
        .method_timeout(ANSWER)
        .build()?;
    let manager = at(&bus, OwnedObjectPath::try_from(ROOT)?, MANAGER)?;
    match manager.get_property::<i32>("APIVersion")? {
        VERSION => Ok((bus, manager)),
        _ => Err(zbus::Error::Unsupported),
    }
}

fn is(model: &str, mouse: &FoundMouse) -> bool {
    let mut parts = model.split(':').skip(1);
    let mut number = || u16::from_str_radix(parts.next()?, 16).ok();
    (number(), number()) == (Some(mouse.vendor), Some(mouse.product))
}

fn children(
    bus: &Connection,
    parent: &Proxy,
    list: &str,
    interface: &'static str,
) -> zbus::Result<Vec<Proxy<'static>>> {
    parent
        .get_property::<Vec<OwnedObjectPath>>(list)?
        .into_iter()
        .map(|path| at(bus, path, interface))
        .collect()
}

fn find(
    bus: &Connection,
    manager: &Proxy,
    mouse: &FoundMouse,
) -> zbus::Result<Option<(Proxy<'static>, Proxy<'static>)>> {
    for device in children(bus, manager, "Devices", DEVICE)? {
        if is(&device.get_property::<String>("Model")?, mouse) {
            for profile in children(bus, &device, "Profiles", PROFILE)? {
                if profile.get_property("IsActive")? {
                    return Ok(Some((device, profile)));
                }
            }
        }
    }
    Ok(None)
}

fn abilities(
    bus: &Connection,
    manager: &Proxy,
    mouse: &FoundMouse,
) -> zbus::Result<MouseAbilities> {
    for _ in 0..PROBE_TRIES {
        let Some((_, profile)) = find(bus, manager, mouse)? else {
            std::thread::sleep(PROBE_PAUSE);
            continue;
        };
        let mut levels = 0;
        for resolution in children(bus, &profile, "Resolutions", RESOLUTION)? {
            levels += usize::from(!speeds(&resolution)?.is_empty());
        }
        let mut report_rates = profile.get_property::<Vec<u32>>("ReportRates")?;
        report_rates.sort_unstable();
        let mut lights = false;
        for led in children(bus, &profile, "Leds", LED)? {
            lights |= led.get_property::<Vec<u32>>("Modes")?.contains(&LED_ON);
        }
        return Ok(MouseAbilities {
            levels,
            report_rates,
            lights,
            memory: MouseMemory::Always,
            ..MouseAbilities::default()
        });
    }
    Ok(MouseAbilities::default())
}

pub fn ask(mouse: &mut FoundMouse) {
    mouse.abilities = match open() {
        Ok((bus, manager)) => abilities(&bus, &manager, mouse).unwrap_or_else(|error| {
            tracing::warn!(%error, "ratbagd did not say what the mouse has");
            MouseAbilities::default()
        }),
        Err(_) => MouseAbilities {
            memory: MouseMemory::NeedsRatbag,
            ..MouseAbilities::default()
        },
    };
}

fn speeds(resolution: &Proxy) -> zbus::Result<Vec<u32>> {
    resolution.get_property("Resolutions")
}

fn set_speed(resolution: &Proxy, wanted: u32) -> zbus::Result<()> {
    let speed = nearest(&speeds(resolution)?, wanted);
    let now: OwnedValue = resolution.get_property("Resolution")?;
    let shape = match &*now {
        Value::Value(inner) => inner,
        shape => shape,
    };
    let speed = match shape {
        Value::Structure(_) => Value::from((speed, speed)),
        _ => Value::U32(speed),
    };
    Ok(resolution.set_property("Resolution", Value::Value(Box::new(speed)))?)
}

fn set_levels(bus: &Connection, profile: &Proxy, wanted: &Wanted) -> zbus::Result<()> {
    let resolutions = children(bus, profile, "Resolutions", RESOLUTION)?;
    let (used, spare) = resolutions.split_at(wanted.levels.len().min(resolutions.len()));
    for (resolution, speed) in used.iter().zip(&wanted.levels) {
        if resolution.get_property("IsDisabled")? {
            resolution.set_property("IsDisabled", false)?;
        }
        set_speed(resolution, *speed)?;
    }
    if let Some(level) = used.get(wanted.level).or(used.last()) {
        level.call_method("SetActive", &())?;
        level.call_method("SetDefault", &())?;
    }
    for resolution in spare {
        if resolution
            .get_property::<Vec<u32>>("Capabilities")?
            .contains(&CAN_DISABLE)
        {
            resolution.set_property("IsDisabled", true)?;
        }
    }
    Ok(())
}

fn set_light(led: &Proxy, look: Look) -> zbus::Result<()> {
    let modes: Vec<u32> = led.get_property("Modes")?;
    let wanted = match look.effect {
        DISABLED => LED_OFF,
        CYCLE => LED_CYCLE,
        BREATHING => LED_BREATHING,
        _ => LED_ON,
    };
    let Some(mode) = [wanted, LED_ON]
        .into_iter()
        .find(|mode| modes.contains(mode))
    else {
        return Ok(());
    };
    led.set_property("Mode", mode)?;
    if mode != LED_OFF {
        let [red, green, blue] = look.color.map(u32::from);
        led.set_property("Color", (red, green, blue))?;
        led.set_property("Brightness", u32::from(look.intensity) * 255 / 100)?;
    }
    Ok(())
}

pub fn reach(mouse: &FoundMouse) -> Option<RatbagMouse> {
    let (bus, manager) = open().ok()?;
    let (device, profile) = find(&bus, &manager, mouse).ok()??;
    Some(RatbagMouse {
        bus,
        device,
        profile,
    })
}

pub fn save(mouse: &RatbagMouse, wanted: &Wanted) -> io::Result<()> {
    commit(mouse, wanted).map_err(io::Error::other)
}

fn commit(mouse: &RatbagMouse, wanted: &Wanted) -> zbus::Result<()> {
    let RatbagMouse {
        bus,
        device,
        profile,
    } = mouse;
    if !wanted.levels.is_empty() {
        set_levels(bus, profile, wanted)?;
    }
    if let Some(rate) = wanted.report_rate {
        let offered: Vec<u32> = profile.get_property("ReportRates")?;
        profile.set_property("ReportRate", nearest(&offered, rate))?;
    }
    if let Some(look) = wanted.lights {
        for led in children(bus, profile, "Leds", LED)? {
            set_light(&led, look)?;
        }
    }
    device.call_method("Commit", &())?;
    for _ in 0..COMMIT_TRIES {
        if !profile.get_property("IsDirty")? {
            return Ok(());
        }
        std::thread::sleep(COMMIT_PAUSE);
    }
    Err(zbus::Error::Failure(
        "the mouse did not take the changes".to_owned(),
    ))
}

pub fn watch_ratbag(probed: impl Fn()) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path(ROOT)?
        .add_arg(MANAGER)?
        .build();
    for _ in zbus::blocking::MessageIterator::for_match_rule(rule, &bus, None)? {
        probed();
    }
    Ok(())
}
