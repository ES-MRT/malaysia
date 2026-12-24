use crate::bus::{get, properties, system};

const GEOCLUE: &str = "org.freedesktop.GeoClue2";
const MANAGER_PATH: &str = "/org/freedesktop/GeoClue2/Manager";
const MANAGER: &str = "org.freedesktop.GeoClue2.Manager";

pub fn available() -> bool {
    system()
        .and_then(|bus| properties(&bus, GEOCLUE, MANAGER_PATH, MANAGER))
        .ok()
        .and_then(|manager| get::<u32>(&manager, "AvailableAccuracyLevel"))
        .is_some_and(|level| level > 0)
}

pub fn installed() -> bool {
    system()
        .and_then(|bus| properties(&bus, GEOCLUE, MANAGER_PATH, MANAGER))
        .is_ok()
}
