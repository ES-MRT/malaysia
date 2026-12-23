use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use freya_core::prelude::*;
use futures_channel::oneshot;
use malaysia_config::City;
use serde::Deserialize;

use crate::menubar::clock::use_clock;

pub(super) const SERVICE: &str = "https://open-meteo.com/";
const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
const HOURLY: &str = "temperature_2m,apparent_temperature,precipitation_probability,weather_code,is_day,wind_speed_10m,uv_index";
const DAILY: &str = "weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset";
const FORECAST_DAYS: usize = 10;
const TIMEOUT_SECONDS: &str = "20";
const FRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(5 * 60);
pub(super) const HOURS: usize = 6;
pub(super) const DAYS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sky {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl Sky {
    fn of_wmo_code(code: u8) -> Sky {
        match code {
            0 | 1 => Sky::Clear,
            2 => Sky::PartlyCloudy,
            45 | 48 => Sky::Fog,
            51..=57 => Sky::Drizzle,
            61..=67 | 80..=82 => Sky::Rain,
            71..=77 | 85 | 86 => Sky::Snow,
            95..=99 => Sky::Storm,
            _ => Sky::Cloudy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hour {
    pub at: i64,
    pub sky: Sky,
    pub is_day: bool,
    pub celsius: f32,
    pub feels_like: f32,
    pub wind: f32,
    pub rain_chance: Option<f32>,
    pub uv_index: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Day {
    pub at: i64,
    pub sky: Sky,
    pub low: f32,
    pub high: f32,
    pub sunrise: i64,
    pub sunset: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Weather {
    pub offset: i64,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}

#[derive(Deserialize)]
struct Report {
    utc_offset_seconds: i64,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<i64>,
    temperature_2m: Vec<f32>,
    apparent_temperature: Vec<f32>,
    precipitation_probability: Vec<Option<f32>>,
    weather_code: Vec<u8>,
    is_day: Vec<u8>,
    wind_speed_10m: Vec<f32>,
    uv_index: Vec<Option<f32>>,
}

#[derive(Deserialize)]
struct Daily {
    time: Vec<i64>,
    weather_code: Vec<u8>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
    sunrise: Vec<i64>,
    sunset: Vec<i64>,
}

fn from_now_on<T>(
    times: &[i64],
    now: i64,
    count: usize,
    entry: impl Fn(usize) -> Option<T>,
) -> Option<Vec<T>> {
    let current = times.partition_point(|&time| time <= now).checked_sub(1)?;
    (current..current + count).map(entry).collect()
}

fn read(report: &[u8], now: i64) -> Option<Weather> {
    let Report {
        utc_offset_seconds: offset,
        hourly,
        daily,
    } = serde_json::from_slice(report).ok()?;
    let hours = from_now_on(&hourly.time, now, HOURS, |hour| {
        Some(Hour {
            at: hourly.time.get(hour)? + offset,
            sky: Sky::of_wmo_code(*hourly.weather_code.get(hour)?),
            is_day: *hourly.is_day.get(hour)? == 1,
            celsius: *hourly.temperature_2m.get(hour)?,
            feels_like: *hourly.apparent_temperature.get(hour)?,
            wind: *hourly.wind_speed_10m.get(hour)?,
            rain_chance: *hourly.precipitation_probability.get(hour)?,
            uv_index: *hourly.uv_index.get(hour)?,
        })
    })?;
    let days = from_now_on(&daily.time, now, DAYS, |day| {
        Some(Day {
            at: daily.time.get(day)? + offset,
            sky: Sky::of_wmo_code(*daily.weather_code.get(day)?),
            low: *daily.temperature_2m_min.get(day)?,
            high: *daily.temperature_2m_max.get(day)?,
            sunrise: daily.sunrise.get(day)? + offset,
            sunset: daily.sunset.get(day)? + offset,
        })
    })?;
    Some(Weather {
        offset,
        hours,
        days,
    })
}

fn saved_at(city: City) -> Option<PathBuf> {
    let cache = ctappearance::xdg::cache_home()?;
    Some(cache.join(format!("malaysia/weather/{}.json", city.key())))
}

fn saved(city: City) -> Option<Weather> {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    read(&fs::read(saved_at(city)?).ok()?, now.ok()?.as_secs() as i64)
}

fn download(city: City, path: &Path) -> std::io::Result<()> {
    let (latitude, longitude) = city.coordinates();
    let zone = city.zone();
    let partial = path.with_extension(std::process::id().to_string());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let status = Command::new("curl")
        .args(["--silent", "--fail", "--proto", "=https"])
        .args(["--max-time", TIMEOUT_SECONDS, "--output"])
        .arg(&partial)
        .arg(format!(
            "{FORECAST}?latitude={latitude}&longitude={longitude}&timezone={zone}&timeformat=unixtime&forecast_days={FORECAST_DAYS}&hourly={HOURLY}&daily={DAILY}"
        ))
        .status()?;
    if status.success() {
        return fs::rename(partial, path);
    }
    let _ = fs::remove_file(partial);
    Err(std::io::Error::other(format!("curl: {status}")))
}

fn refreshed(city: City) -> Option<Weather> {
    static ASKED: LazyLock<Mutex<HashMap<City, SystemTime>>> = LazyLock::new(Mutex::default);
    let within = |at: SystemTime, period| at.elapsed().is_ok_and(|age| age < period);
    let path = saved_at(city)?;
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = fs::metadata(&path)
        .and_then(|saved| saved.modified())
        .is_ok_and(|at| within(at, FRESH));
    if !fresh && !asked.get(&city).is_some_and(|&at| within(at, RETRY)) {
        asked.insert(city, SystemTime::now());
        if let Err(error) = download(city, &path) {
            eprintln!("the weather was not updated: {error}");
        }
    }
    drop(asked);
    saved(city)
}

pub(super) fn use_weather(city: City) -> State<Option<Weather>> {
    let clock = use_clock();
    let mut weather = use_state(|| saved(city));
    use_side_effect(move || {
        clock.read();
        let (done, refresh) = oneshot::channel();
        std::thread::spawn(move || done.send(refreshed(city)));
        spawn(async move {
            if let Ok(refreshed) = refresh.await {
                weather.set_if_modified(refreshed);
            }
        });
    });
    weather
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;
    const DAY: i64 = 24 * HOUR;

    fn report() -> Vec<u8> {
        let hours: Vec<i64> = (0..10 * 24).map(|hour| hour * HOUR).collect();
        let days: Vec<i64> = (0..10).map(|day| day * DAY).collect();
        let counted = |count: usize| (0..count).collect::<Vec<_>>();
        serde_json::json!({
            "utc_offset_seconds": 0,
            "hourly": {
                "time": hours,
                "temperature_2m": counted(240),
                "apparent_temperature": counted(240),
                "precipitation_probability": vec![None::<f32>; 240],
                "weather_code": vec![61; 240],
                "is_day": vec![1; 240],
                "wind_speed_10m": counted(240),
                "uv_index": counted(240),
            },
            "daily": {
                "time": days,
                "weather_code": vec![0; 10],
                "temperature_2m_max": counted(10),
                "temperature_2m_min": counted(10),
                "sunrise": days,
                "sunset": days,
            },
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn a_saved_forecast_is_read_from_the_present_hour_and_day_on() {
        let weather = read(&report(), 2 * DAY + 5 * HOUR + 60).expect("it covers that hour");
        assert_eq!(weather.hours[0].celsius, 53.0);
        assert_eq!(weather.hours[0].sky, Sky::Rain);
        assert_eq!(weather.days[0].at, 2 * DAY);
    }

    #[test]
    fn a_forecast_that_no_longer_reaches_five_days_ahead_is_not_shown() {
        assert!(read(&report(), 5 * DAY + HOUR).is_some());
        assert!(read(&report(), 6 * DAY + HOUR).is_none());
        assert!(read(&report(), 40 * DAY).is_none());
    }
}
