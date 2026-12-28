use std::path::{Path, PathBuf};

use crate::displays::{NightShift, local_time};

const DAY: f64 = 86_400.0;
const J2000: f64 = 946_728_000.0;
const HORIZON: f64 = -0.833;
const TILT: f64 = 23.4397;
const PERIHELION: f64 = 102.9372;
const ALL_NIGHT: (u16, u16) = (0, 24 * 60);
const ALL_DAY: (u16, u16) = (0, 0);

#[derive(Debug, PartialEq)]
enum Sun {
    Sets { sunrise: i64, sunset: i64 },
    StaysUp,
    StaysDown,
}

fn sine(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

fn sun(now: i64, (latitude, longitude): (f64, f64)) -> Sun {
    let west = -longitude / 360.0;
    let day = ((now as f64 - J2000) / DAY - west).round() + west;
    let anomaly = (357.5291 + 0.985_600_28 * day).rem_euclid(360.0);
    let center = 1.9148 * sine(anomaly) + 0.02 * sine(2.0 * anomaly) + 0.0003 * sine(3.0 * anomaly);
    let along = anomaly + center + 180.0 + PERIHELION;
    let noon = day + 0.0053 * sine(anomaly) - 0.0069 * sine(2.0 * along);
    let declination = (sine(along) * sine(TILT)).asin();
    let latitude = latitude.to_radians();
    let angle =
        (sine(HORIZON) - latitude.sin() * declination.sin()) / (latitude.cos() * declination.cos());
    let at = |day: f64| (J2000 + day * DAY).round() as i64;
    match angle {
        ..=-1.0 => Sun::StaysUp,
        1.0.. => Sun::StaysDown,
        angle => {
            let half = angle.acos().to_degrees() / 360.0;
            Sun::Sets {
                sunrise: at(noon - half),
                sunset: at(noon + half),
            }
        }
    }
}

fn degrees(text: &str) -> Option<f64> {
    let digits = text.get(1..)?;
    let whole = digits
        .len()
        .checked_sub(if digits.len() > 5 { 4 } else { 2 })?;
    let part = |from: usize, to: usize| {
        digits
            .get(from..to)
            .map_or(Some(0.0), |part| part.parse().ok())
    };
    let value =
        part(0, whole)? + part(whole, whole + 2)? / 60.0 + part(whole + 2, whole + 4)? / 3600.0;
    Some(if text.starts_with('-') { -value } else { value })
}

fn coordinates(table: &str, zone: &str) -> Option<(f64, f64)> {
    let place = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut fields = line.split('\t').skip(1);
            let place = fields.next()?;
            (fields.next()? == zone).then_some(place)
        })?;
    let longitude = place.rfind(['+', '-']).filter(|at| *at > 0)?;
    Some((degrees(&place[..longitude])?, degrees(&place[longitude..])?))
}

fn zones(linked: Option<PathBuf>, written: Option<String>) -> Vec<String> {
    let linked = linked.and_then(|file| Some(file.to_str()?.split_once("zoneinfo/")?.1.to_owned()));
    let written = written.map(|zone| zone.trim().to_owned());
    linked.into_iter().chain(written).collect()
}

fn here() -> Option<(f64, f64)> {
    let table = ["/etc/zoneinfo", "/usr/share/zoneinfo"]
        .iter()
        .find_map(|zones| std::fs::read_to_string(Path::new(zones).join("zone.tab")).ok())?;
    zones(
        std::fs::read_link("/etc/localtime").ok(),
        std::fs::read_to_string("/etc/timezone").ok(),
    )
    .iter()
    .find_map(|zone| coordinates(&table, zone))
}

impl NightShift {
    pub fn lacks_the_sun(&self, now: i64) -> bool {
        self.sunset_to_sunrise && night_here(now).is_none()
    }
}

pub fn night_here(now: i64) -> Option<(u16, u16)> {
    let minute = |time| {
        let local = local_time(time);
        (local.tm_hour * 60 + local.tm_min) as u16
    };
    Some(match sun(now, here()?) {
        Sun::Sets { sunrise, sunset } => (minute(sunset), minute(sunrise)),
        Sun::StaysUp => ALL_DAY,
        Sun::StaysDown => ALL_NIGHT,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECEMBER_21: i64 = 1_797_854_400;
    const JUNE_21: i64 = 1_782_043_200;

    #[test]
    fn the_sun_of_a_known_city_sets_within_two_minutes_of_the_almanac() {
        let Sun::Sets { sunrise, sunset } = sun(DECEMBER_21, (51.5085, -0.1257)) else {
            panic!("the sun sets in London");
        };
        let midnight = DECEMBER_21 - 12 * 3600;
        assert!((sunrise - midnight - (8 * 60 + 4) * 60).abs() < 120);
        assert!((sunset - midnight - (15 * 60 + 53) * 60).abs() < 120);
    }

    #[test]
    fn beyond_the_polar_circle_the_sun_may_not_set_or_not_rise() {
        let tromso = (69.65, 18.96);
        assert_eq!(sun(JUNE_21, tromso), Sun::StaysUp);
        assert_eq!(sun(DECEMBER_21, tromso), Sun::StaysDown);
    }

    #[test]
    fn the_zone_comes_from_the_link_of_the_local_time_and_then_from_the_written_name() {
        let linked = PathBuf::from("/etc/zoneinfo/America/Mexico_City");
        let written = "Europe/Madrid\n".to_owned();
        assert_eq!(
            zones(Some(linked), Some(written.clone())),
            ["America/Mexico_City", "Europe/Madrid"]
        );
        let copied = PathBuf::from("/etc/localtime.real");
        assert_eq!(zones(Some(copied), Some(written)), ["Europe/Madrid"]);
        assert!(zones(None, None).is_empty());
    }

    #[test]
    fn a_zone_gives_its_city_with_or_without_seconds() {
        let table = "# comment\nMX\t+1924-09909\tAmerica/Mexico_City\tCentral Mexico\n\
                     US\t+340308-1181434\tAmerica/Los_Angeles\tPacific\n";
        let close = |zone, (latitude, longitude): (f64, f64)| {
            let (north, east) = coordinates(table, zone).unwrap();
            (north - latitude).abs() < 0.001 && (east - longitude).abs() < 0.001
        };
        assert!(close("America/Mexico_City", (19.4, -99.15)));
        assert!(close("America/Los_Angeles", (34.0522, -118.2428)));
        assert_eq!(coordinates(table, "UTC"), None);
    }
}
