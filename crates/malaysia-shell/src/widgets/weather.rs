use std::time::SystemTime;

use freya_core::prelude::*;
use malaysia_config::City;
use serde::Deserialize;

use super::net::{FRESH, fetched, saved, use_refreshed};

const FORECAST: &str = "https://api.open-meteo.com/v1/forecast";
const AIR: &str = "https://air-quality-api.open-meteo.com/v1/air-quality";
const HOURLY: &str = "temperature_2m,apparent_temperature,precipitation_probability,weather_code,is_day,wind_speed_10m,uv_index";
const DAILY: &str = "weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset";
const FORECAST_DAYS: usize = 11;
const QUARTERS_ASKED: usize = 24;
pub(super) const QUARTERS: usize = 4;
pub(super) const HOURS: usize = 12;
pub(super) const DAYS: usize = 6;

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
    pub rain: Option<Vec<f32>>,
}

#[derive(Deserialize)]
struct Report {
    utc_offset_seconds: i64,
    hourly: Hourly,
    daily: Daily,
    minutely_15: Option<Quarters>,
}

#[derive(Deserialize)]
struct Quarters {
    time: Vec<i64>,
    precipitation: Vec<Option<f32>>,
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
        minutely_15,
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
    let rain = minutely_15.and_then(|quarters| {
        from_now_on(&quarters.time, now, QUARTERS, |quarter| {
            *quarters.precipitation.get(quarter)?
        })
    });
    Some(Weather {
        offset,
        hours,
        days,
        rain,
    })
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

fn file(service: &str, city: City) -> String {
    format!("{service}/{}.json", city.key())
}

fn place(city: City) -> String {
    let (latitude, longitude) = city.coordinates();
    format!("latitude={latitude}&longitude={longitude}&timeformat=unixtime")
}

fn weather(city: City) -> Option<Weather> {
    let (place, zone) = (place(city), city.zone());
    let url = format!(
        "{FORECAST}?{place}&timezone={zone}&forecast_days={FORECAST_DAYS}&hourly={HOURLY}&daily={DAILY}&minutely_15=precipitation&forecast_minutely_15={QUARTERS_ASKED}"
    );
    read(&fetched(&url, &file("weather", city), FRESH)?, now())
}

pub(super) fn use_weather(city: City) -> State<Option<Weather>> {
    let first = move || read(&saved(&file("weather", city))?, now());
    use_refreshed(first, move || weather(city)).0
}

#[derive(Deserialize)]
struct AirReport {
    hourly: HourlyAir,
}

#[derive(Deserialize)]
struct HourlyAir {
    time: Vec<i64>,
    #[serde(alias = "european_aqi", alias = "us_aqi")]
    index: Vec<Option<f32>>,
}

fn air(city: City) -> Option<f32> {
    let index = match is_european(city) {
        true => "european_aqi",
        false => "us_aqi",
    };
    let url = format!("{AIR}?{}&forecast_days=2&hourly={index}", place(city));
    let report = fetched(&url, &file("air", city), FRESH)?;
    let AirReport { hourly } = serde_json::from_slice(&report).ok()?;
    let mut now = from_now_on(&hourly.time, now(), 1, |hour| *hourly.index.get(hour)?)?;
    now.pop()
}

pub(super) fn is_european(city: City) -> bool {
    city.region() == "Europe"
}

pub(super) fn use_air(city: City) -> State<Option<f32>> {
    use_refreshed(|| None, move || air(city)).0
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;
    const DAY: i64 = 24 * HOUR;

    fn report() -> Vec<u8> {
        let hours: Vec<i64> = (0..10 * 24).map(|hour| hour * HOUR).collect();
        let days: Vec<i64> = (0..FORECAST_DAYS as i64).map(|day| day * DAY).collect();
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
                "weather_code": vec![0; FORECAST_DAYS],
                "temperature_2m_max": counted(FORECAST_DAYS),
                "temperature_2m_min": counted(FORECAST_DAYS),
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
