use zbus::blocking::Connection;

use crate::bus::{call_authorized, get, properties, system};

const TIMEDATED: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";
const MICROSECONDS: i64 = 1_000_000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clock {
    pub zone: String,
    pub automatic: bool,
    pub can_be_automatic: bool,
}

pub fn clock(bus: &Connection) -> zbus::Result<Clock> {
    let clock = properties(bus, TIMEDATED, PATH, TIMEDATED)?;
    Ok(Clock {
        zone: get(&clock, "Timezone").unwrap_or_default(),
        automatic: get(&clock, "NTP").unwrap_or_default(),
        can_be_automatic: get(&clock, "CanNTP").unwrap_or_default(),
    })
}

pub fn zones() -> (Vec<String>, Option<String>) {
    let Ok(bus) = system() else {
        return (Vec::new(), None);
    };
    let zones = bus
        .call_method(Some(TIMEDATED), PATH, Some(TIMEDATED), "ListTimezones", &())
        .and_then(|reply| reply.body().deserialize::<Vec<String>>())
        .unwrap_or_default();
    let current = clock(&bus).ok().map(|clock| clock.zone);
    (zones, current.filter(|zone| !zone.is_empty()))
}

fn change<B>(bus: &Connection, method: &str, body: &B) -> zbus::Result<()>
where
    B: zbus::export::serde::Serialize + zbus::zvariant::DynamicType,
{
    call_authorized(bus, TIMEDATED, PATH, TIMEDATED, method, body)
}

pub fn set_zone(bus: &Connection, zone: &str) -> zbus::Result<()> {
    change(bus, "SetTimezone", &(zone, true))
}

pub fn set_automatic(bus: &Connection, automatic: bool) -> zbus::Result<()> {
    change(bus, "SetNTP", &(automatic, true))
}

pub fn set_local_time(
    bus: &Connection,
    [year, month, day, hour, minute]: [i32; 5],
) -> zbus::Result<()> {
    let mut local: libc::tm = unsafe { std::mem::zeroed() };
    local.tm_year = year - 1900;
    local.tm_mon = month - 1;
    local.tm_mday = day;
    local.tm_hour = hour;
    local.tm_min = minute;
    local.tm_isdst = -1;
    let seconds = unsafe { libc::mktime(&mut local) };
    change(bus, "SetTime", &(seconds * MICROSECONDS, false, true))
}
