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
            "Widgets of each display, by display id, each {kind, size: small, medium, large or extra-large, at: [x, y] in points, cities: time zones of a clock, album: a folder in Pictures}; the widget gallery changes them.",
        )
        .read_only(),
    ];

    pub fn load() -> Widgets {
        crate::load(DOMAIN)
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
            notification_center: vec![Widget::new(WidgetKind::Calendar, WidgetSize::Small)],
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
    #[serde(default, skip_serializing_if = "Album::is_every_photo")]
    pub album: Album,
}

impl Widget {
    pub fn new(kind: WidgetKind, size: WidgetSize) -> Widget {
        Widget {
            kind,
            size,
            at: (0.0, 0.0),
            cities: Cities::default(),
            album: Album::default(),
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(try_from = "String", into = "&'static str")]
pub struct City(usize);

impl City {
    pub fn all() -> impl Iterator<Item = City> {
        (0..CITIES.len()).map(City)
    }

    pub fn zone(self) -> &'static str {
        CITIES[self.0]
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

type Folder = &'static str;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(from = "String", into = "Folder")]
pub struct Album(Folder);

impl Album {
    pub fn is_every_photo(&self) -> bool {
        self.0.is_empty()
    }

    pub fn folder(self) -> Folder {
        self.0
    }
}

impl From<String> for Album {
    fn from(folder: String) -> Album {
        static FOLDERS: Mutex<Vec<Folder>> = Mutex::new(Vec::new());
        let mut folders = FOLDERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let known = folders.iter().find(|known| **known == folder).copied();
        Album(known.unwrap_or_else(|| {
            let folder = String::leak(folder);
            folders.push(folder);
            folder
        }))
    }
}

impl From<Album> for Folder {
    fn from(album: Album) -> Folder {
        album.0
    }
}

const NEW_YORK: usize = 18;
const TOKYO: usize = 38;
const SYDNEY: usize = 40;
const PARIS: usize = 48;
const CITIES: [&str; 52] = [
    "Africa/Cairo",
    "Africa/Casablanca",
    "Africa/Johannesburg",
    "Africa/Lagos",
    "Africa/Nairobi",
    "America/Anchorage",
    "America/Bogota",
    "America/Buenos_Aires",
    "America/Caracas",
    "America/Chicago",
    "America/Denver",
    "America/Guatemala",
    "America/Halifax",
    "America/Havana",
    "America/Lima",
    "America/Los_Angeles",
    "America/Mexico_City",
    "America/Montevideo",
    "America/New_York",
    "America/Panama",
    "America/Santiago",
    "America/Sao_Paulo",
    "America/Tijuana",
    "America/Toronto",
    "America/Vancouver",
    "Asia/Bangkok",
    "Asia/Dubai",
    "Asia/Hong_Kong",
    "Asia/Jakarta",
    "Asia/Jerusalem",
    "Asia/Karachi",
    "Asia/Kolkata",
    "Asia/Kuala_Lumpur",
    "Asia/Manila",
    "Asia/Seoul",
    "Asia/Shanghai",
    "Asia/Singapore",
    "Asia/Taipei",
    "Asia/Tokyo",
    "Australia/Perth",
    "Australia/Sydney",
    "Europe/Athens",
    "Europe/Berlin",
    "Europe/Istanbul",
    "Europe/Lisbon",
    "Europe/London",
    "Europe/Madrid",
    "Europe/Moscow",
    "Europe/Paris",
    "Europe/Rome",
    "Pacific/Auckland",
    "Pacific/Honolulu",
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
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 9] = [
        WidgetKind::Battery,
        WidgetKind::Calendar,
        WidgetKind::Date,
        WidgetKind::Clock,
        WidgetKind::City,
        WidgetKind::CityDigital,
        WidgetKind::WorldClock,
        WidgetKind::Photos,
        WidgetKind::Album,
    ];

    pub fn sizes(self) -> &'static [WidgetSize] {
        use WidgetSize::{ExtraLarge, Large, Medium, Small};
        match self {
            WidgetKind::Date | WidgetKind::Clock | WidgetKind::City | WidgetKind::CityDigital => {
                &[Small]
            }
            WidgetKind::Calendar | WidgetKind::WorldClock => &[Small, Medium],
            WidgetKind::Battery => &[Small, Medium, Large],
            WidgetKind::Photos | WidgetKind::Album => &[Small, Medium, Large, ExtraLarge],
        }
    }

    pub fn cities(self) -> usize {
        match self {
            WidgetKind::City | WidgetKind::CityDigital => 1,
            WidgetKind::WorldClock => 4,
            _ => 0,
        }
    }
}

fn valid(widgets: Vec<toml::Value>) -> Vec<Widget> {
    widgets
        .into_iter()
        .filter_map(|widget| widget.try_into().ok())
        .collect()
}

fn valid_widgets<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Widget>, D::Error> {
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
             { kind = \"stocks\", size = \"small\", at = [0.0, 0.0] }]\nHDMI-A-1 = 3\n",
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
                        album: "Trips".to_owned().into(),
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
