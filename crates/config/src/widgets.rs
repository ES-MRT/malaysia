use std::collections::BTreeMap;
use std::io;
use std::sync::Mutex;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

const DOMAIN: &str = "widgets";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Widgets {
    pub on_desktop: bool,
    pub dim: DimWidgets,
    #[serde(deserialize_with = "valid_widgets")]
    pub notification_center: Vec<Widget>,
    #[serde(deserialize_with = "valid_displays")]
    pub displays: BTreeMap<String, Vec<Widget>>,
}

impl Widgets {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "on-desktop",
            ValueKind::Switch,
            "The desktop shows its widgets.",
        ),
        Setting::new(
            "dim",
            ValueKind::Choice(&["automatically", "always", "never"]),
            "When the desktop's widgets lose their colors: automatically does it while a window is focused.",
        ),
        Setting::new(
            "notification-center",
            ValueKind::List,
            "Widgets of Notification Center from top to bottom, each {kind, size}, as in displays; the widget gallery changes them.",
        )
        .read_only(),
        Setting::new(
            "displays",
            ValueKind::Table,
            "Widgets of each display, by display id, each {kind, size: small, medium, large or extra-large, at: [x, y] in points, cities: time zones of a clock or a forecast, source: what it shows, such as an album, a news site or a note}; the widget gallery changes them.",
        )
        .read_only(),
    ];

    pub fn load() -> Widgets {
        crate::load(DOMAIN)
    }

    pub fn any(&self, kind: WidgetKind) -> bool {
        let placed = self.displays.values().flatten();
        placed
            .chain(&self.notification_center)
            .any(|widget| widget.kind == kind)
    }

    pub fn store_display(display: &str, widgets: &[Widget]) -> io::Result<()> {
        store(&["displays", display], widgets)
    }

    pub fn store_notification_center(widgets: &[Widget]) -> io::Result<()> {
        store(&["notification-center"], widgets)
    }
}

fn store(path: &[&str], widgets: &[Widget]) -> io::Result<()> {
    let widgets = toml::Value::try_from(widgets).map_err(io::Error::other)?;
    crate::store_at(DOMAIN, path, widgets)
}

impl Default for Widgets {
    fn default() -> Widgets {
        Widgets {
            on_desktop: true,
            dim: DimWidgets::Automatically,
            notification_center: Vec::new(),
            displays: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum DimWidgets {
    #[default]
    Automatically,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Widget {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    #[serde(default)]
    pub at: (f32, f32),
    #[serde(default, skip_serializing_if = "Cities::are_usual")]
    pub cities: Cities,
    #[serde(default, alias = "album", skip_serializing_if = "Source::is_usual")]
    pub source: Source,
}

impl Widget {
    pub fn new(kind: WidgetKind, size: WidgetSize) -> Widget {
        let mut cities = Cities::default();
        if kind.is_weather()
            && let Some(here) = City::of_this_computer()
        {
            cities.0[0] = here;
        }
        Widget {
            kind,
            size,
            at: (0.0, 0.0),
            cities,
            source: Source::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Cities(pub [City; 4]);

impl Cities {
    fn are_usual(&self) -> bool {
        *self == Cities::default()
    }
}

impl Default for Cities {
    fn default() -> Cities {
        Cities([NEW_YORK, TOKYO, SYDNEY, PARIS].map(City))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(try_from = "String", into = "&'static str")]
pub struct City(usize);

impl City {
    pub fn all() -> impl Iterator<Item = City> {
        (0..CITIES.len()).map(City)
    }

    pub fn zone(self) -> &'static str {
        CITIES[self.0].0
    }

    pub fn coordinates(self) -> (f32, f32) {
        let (_, latitude, longitude) = CITIES[self.0];
        (latitude, longitude)
    }

    pub fn of_this_computer() -> Option<City> {
        let zone = std::fs::read_link("/etc/localtime").ok()?;
        let (_, zone) = zone.to_str()?.split_once("zoneinfo/")?;
        City::all().find(|city| city.zone() == zone)
    }

    pub fn region(self) -> &'static str {
        self.zone().split('/').next().unwrap_or_default()
    }

    pub fn key(self) -> &'static str {
        self.zone().rsplit('/').next().unwrap_or_default()
    }
}

impl TryFrom<String> for City {
    type Error = String;

    fn try_from(zone: String) -> Result<City, String> {
        City::all()
            .find(|city| city.zone() == zone)
            .ok_or_else(|| format!("{zone} is not a city of the clocks"))
    }
}

impl From<City> for &'static str {
    fn from(city: City) -> &'static str {
        city.zone()
    }
}

type Name = &'static str;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(from = "String", into = "Name")]
pub struct Source(Name);

impl Source {
    pub fn is_usual(&self) -> bool {
        self.0.is_empty()
    }

    pub fn name(self) -> Name {
        self.0
    }
}

impl From<String> for Source {
    fn from(name: String) -> Source {
        static NAMES: Mutex<Vec<Name>> = Mutex::new(Vec::new());
        let mut names = NAMES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let known = names.iter().find(|known| **known == name).copied();
        Source(known.unwrap_or_else(|| {
            let name = String::leak(name);
            names.push(name);
            name
        }))
    }
}

impl From<Source> for Name {
    fn from(source: Source) -> Name {
        source.0
    }
}

const NEW_YORK: usize = 18;
const TOKYO: usize = 38;
const SYDNEY: usize = 40;
const PARIS: usize = 48;
const CITIES: [(&str, f32, f32); 52] = [
    ("Africa/Cairo", 30.05, 31.25),
    ("Africa/Casablanca", 33.65, -7.58),
    ("Africa/Johannesburg", -26.25, 28.00),
    ("Africa/Lagos", 6.45, 3.40),
    ("Africa/Nairobi", -1.28, 36.82),
    ("America/Anchorage", 61.22, -149.90),
    ("America/Bogota", 4.60, -74.08),
    ("America/Buenos_Aires", -34.60, -58.45),
    ("America/Caracas", 10.50, -66.93),
    ("America/Chicago", 41.85, -87.65),
    ("America/Denver", 39.74, -104.98),
    ("America/Guatemala", 14.63, -90.52),
    ("America/Halifax", 44.65, -63.60),
    ("America/Havana", 23.13, -82.37),
    ("America/Lima", -12.05, -77.05),
    ("America/Los_Angeles", 34.05, -118.24),
    ("America/Mexico_City", 19.40, -99.15),
    ("America/Montevideo", -34.91, -56.21),
    ("America/New_York", 40.71, -74.01),
    ("America/Panama", 8.97, -79.53),
    ("America/Santiago", -33.45, -70.67),
    ("America/Sao_Paulo", -23.53, -46.62),
    ("America/Tijuana", 32.53, -117.02),
    ("America/Toronto", 43.65, -79.38),
    ("America/Vancouver", 49.27, -123.12),
    ("Asia/Bangkok", 13.75, 100.52),
    ("Asia/Dubai", 25.30, 55.30),
    ("Asia/Hong_Kong", 22.28, 114.15),
    ("Asia/Jakarta", -6.17, 106.80),
    ("Asia/Jerusalem", 31.78, 35.22),
    ("Asia/Karachi", 24.87, 67.05),
    ("Asia/Kolkata", 22.53, 88.37),
    ("Asia/Kuala_Lumpur", 3.17, 101.70),
    ("Asia/Manila", 14.59, 120.97),
    ("Asia/Seoul", 37.55, 126.97),
    ("Asia/Shanghai", 31.23, 121.47),
    ("Asia/Singapore", 1.28, 103.85),
    ("Asia/Taipei", 25.05, 121.50),
    ("Asia/Tokyo", 35.65, 139.74),
    ("Australia/Perth", -31.95, 115.85),
    ("Australia/Sydney", -33.87, 151.22),
    ("Europe/Athens", 37.97, 23.72),
    ("Europe/Berlin", 52.50, 13.37),
    ("Europe/Istanbul", 41.02, 28.97),
    ("Europe/Lisbon", 38.72, -9.13),
    ("Europe/London", 51.51, -0.13),
    ("Europe/Madrid", 40.40, -3.68),
    ("Europe/Moscow", 55.76, 37.62),
    ("Europe/Paris", 48.87, 2.33),
    ("Europe/Rome", 41.90, 12.48),
    ("Pacific/Auckland", -36.87, 174.77),
    ("Pacific/Honolulu", 21.31, -157.86),
];

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetKind {
    Battery,
    Calendar,
    Date,
    Clock,
    City,
    CityDigital,
    WorldClock,
    Photos,
    Album,
    Forecast,
    DailyForecast,
    WeatherDetails,
    SunriseAndSunset,
    UvIndex,
    NextHourRain,
    AirQuality,
    Symbol,
    Watchlist,
    News,
    Podcasts,
    NowPlaying,
    TopAlbums,
    Movies,
    UpNext,
    Events,
    Reminders,
    Note,
    Notes,
    QuickNote,
    Contact,
    Journal,
    ReadingList,
    Shortcuts,
    ScreenTime,
    Tips,
    Vinyl,
    Cover,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetSize {
    Circle,
    Rectangle,
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 37] = [
        WidgetKind::Battery,
        WidgetKind::Calendar,
        WidgetKind::Date,
        WidgetKind::Clock,
        WidgetKind::City,
        WidgetKind::CityDigital,
        WidgetKind::WorldClock,
        WidgetKind::Photos,
        WidgetKind::Album,
        WidgetKind::Forecast,
        WidgetKind::DailyForecast,
        WidgetKind::WeatherDetails,
        WidgetKind::SunriseAndSunset,
        WidgetKind::UvIndex,
        WidgetKind::NextHourRain,
        WidgetKind::AirQuality,
        WidgetKind::Symbol,
        WidgetKind::Watchlist,
        WidgetKind::News,
        WidgetKind::Podcasts,
        WidgetKind::NowPlaying,
        WidgetKind::TopAlbums,
        WidgetKind::Movies,
        WidgetKind::UpNext,
        WidgetKind::Events,
        WidgetKind::Reminders,
        WidgetKind::Note,
        WidgetKind::Notes,
        WidgetKind::QuickNote,
        WidgetKind::Contact,
        WidgetKind::Journal,
        WidgetKind::ReadingList,
        WidgetKind::Shortcuts,
        WidgetKind::ScreenTime,
        WidgetKind::Tips,
        WidgetKind::Vinyl,
        WidgetKind::Cover,
    ];

    pub fn sizes(self) -> &'static [WidgetSize] {
        use WidgetSize::{ExtraLarge, Large, Medium, Small};
        match self {
            WidgetKind::Date
            | WidgetKind::Clock
            | WidgetKind::City
            | WidgetKind::CityDigital
            | WidgetKind::DailyForecast
            | WidgetKind::WeatherDetails
            | WidgetKind::SunriseAndSunset
            | WidgetKind::UvIndex
            | WidgetKind::NextHourRain
            | WidgetKind::AirQuality
            | WidgetKind::QuickNote => &[Small],
            WidgetKind::Calendar
            | WidgetKind::WorldClock
            | WidgetKind::Symbol
            | WidgetKind::NowPlaying
            | WidgetKind::Journal
            | WidgetKind::Tips => &[Small, Medium],
            WidgetKind::Battery
            | WidgetKind::UpNext
            | WidgetKind::Contact
            | WidgetKind::Note
            | WidgetKind::Shortcuts
            | WidgetKind::ScreenTime
            | WidgetKind::Vinyl
            | WidgetKind::Cover => &[Small, Medium, Large],
            WidgetKind::Watchlist
            | WidgetKind::Podcasts
            | WidgetKind::TopAlbums
            | WidgetKind::Movies
            | WidgetKind::Events
            | WidgetKind::Notes
            | WidgetKind::ReadingList => &[Medium, Large, ExtraLarge],
            WidgetKind::Photos
            | WidgetKind::Album
            | WidgetKind::Forecast
            | WidgetKind::News
            | WidgetKind::Reminders => &[Small, Medium, Large, ExtraLarge],
        }
    }

    pub fn lock_sizes(self) -> &'static [WidgetSize] {
        use WidgetSize::{Circle, Rectangle};
        match self {
            WidgetKind::Forecast | WidgetKind::Battery => &[Circle, Rectangle],
            WidgetKind::Date
            | WidgetKind::City
            | WidgetKind::UvIndex
            | WidgetKind::AirQuality
            | WidgetKind::SunriseAndSunset => &[Circle],
            WidgetKind::UpNext
            | WidgetKind::Reminders
            | WidgetKind::NextHourRain
            | WidgetKind::NowPlaying
            | WidgetKind::Symbol => &[Rectangle],
            _ => &[],
        }
    }

    pub fn cities(self) -> usize {
        match self {
            WidgetKind::City | WidgetKind::CityDigital => 1,
            WidgetKind::WorldClock => 4,
            weather if weather.is_weather() => 1,
            _ => 0,
        }
    }

    pub fn is_weather(self) -> bool {
        matches!(
            self,
            WidgetKind::Forecast
                | WidgetKind::DailyForecast
                | WidgetKind::WeatherDetails
                | WidgetKind::SunriseAndSunset
                | WidgetKind::UvIndex
                | WidgetKind::NextHourRain
                | WidgetKind::AirQuality
        )
    }
}

fn valid(widgets: Vec<toml::Value>) -> Vec<Widget> {
    widgets
        .into_iter()
        .filter_map(|widget| widget.try_into().ok())
        .collect()
}

pub(crate) fn valid_widgets<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Widget>, D::Error> {
    Vec::deserialize(deserializer).map(valid)
}

fn valid_displays<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Vec<Widget>>, D::Error> {
    let displays: BTreeMap<String, Vec<toml::Value>> = crate::valid_entries(deserializer)?;
    Ok(displays
        .into_iter()
        .map(|(display, widgets)| (display, valid(widgets)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_widget_is_left_out_and_the_others_keep_their_place() {
        let read: Widgets = toml::from_str(
            "dim = \"never\"\n\
             notification-center = [{ kind = \"world-clock\", size = \"medium\", \
             cities = [\"Asia/Tokyo\", \"Europe/Madrid\", \"Asia/Seoul\", \"Europe/Rome\"] },\
             { kind = \"city\", size = \"small\", cities = [\"Mars/Base\"] }]\n\
             [displays]\n\"DEL U27 @DP-1\" = [\
             { kind = \"clock\", size = \"small\", at = [16.0, 16.0] },\
             { kind = \"album\", size = \"extra-large\", album = \"Trips\" },\
             { kind = \"home\", size = \"small\", at = [0.0, 0.0] }]\nHDMI-A-1 = 3\n",
        )
        .unwrap();
        assert_eq!(
            read.displays,
            BTreeMap::from([(
                "DEL U27 @DP-1".to_owned(),
                vec![
                    Widget {
                        at: (16.0, 16.0),
                        ..Widget::new(WidgetKind::Clock, WidgetSize::Small)
                    },
                    Widget {
                        source: "Trips".to_owned().into(),
                        ..Widget::new(WidgetKind::Album, WidgetSize::ExtraLarge)
                    }
                ]
            )])
        );
        let [world_clock] = read.notification_center[..] else {
            panic!("{:?}", read.notification_center);
        };
        assert_eq!(world_clock.cities.0.map(City::key)[1], "Madrid");
        assert_eq!(
            Cities::default().0.map(City::key),
            ["New_York", "Tokyo", "Sydney", "Paris"]
        );
        assert_eq!(read.dim, DimWidgets::Never);
        assert!(read.on_desktop);
    }
}
