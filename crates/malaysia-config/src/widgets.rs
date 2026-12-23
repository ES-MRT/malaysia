use std::collections::BTreeMap;
use std::io;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

const DOMAIN: &str = "widgets";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Widgets {
    pub on_desktop: bool,
    pub dim: DimWidgets,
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
            "displays",
            ValueKind::Table,
            "Widgets of each display, by display id, each {kind, size: small or medium, at: [x, y] in points}; the widget gallery changes them.",
        )
        .read_only(),
    ];

    pub fn load() -> Widgets {
        crate::load(DOMAIN)
    }

    pub fn store_display(display: &str, widgets: &[Widget]) -> io::Result<()> {
        let widgets = toml::Value::try_from(widgets).map_err(io::Error::other)?;
        crate::store_at(DOMAIN, &["displays", display], widgets)
    }
}

impl Default for Widgets {
    fn default() -> Widgets {
        Widgets {
            on_desktop: true,
            dim: DimWidgets::Automatically,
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
    pub at: (f32, f32),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetKind {
    Calendar,
    Clock,
    Battery,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetSize {
    Small,
    Medium,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 3] = [WidgetKind::Calendar, WidgetKind::Clock, WidgetKind::Battery];

    pub fn sizes(self) -> &'static [WidgetSize] {
        match self {
            WidgetKind::Clock => &[WidgetSize::Small],
            WidgetKind::Calendar | WidgetKind::Battery => &[WidgetSize::Small, WidgetSize::Medium],
        }
    }
}

fn valid_displays<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Vec<Widget>>, D::Error> {
    let displays: BTreeMap<String, Vec<toml::Value>> = crate::valid_entries(deserializer)?;
    Ok(displays
        .into_iter()
        .map(|(display, widgets)| {
            let valid = widgets
                .into_iter()
                .filter_map(|widget| widget.try_into().ok())
                .collect();
            (display, valid)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_widget_is_left_out_and_the_others_keep_their_display() {
        let read: Widgets = toml::from_str(
            "dim = \"never\"\n[displays]\n\"DEL U27 @DP-1\" = [\
             { kind = \"clock\", size = \"small\", at = [16.0, 16.0] },\
             { kind = \"stocks\", size = \"small\", at = [0.0, 0.0] }]\nHDMI-A-1 = 3\n",
        )
        .unwrap();
        assert_eq!(
            read.displays,
            BTreeMap::from([(
                "DEL U27 @DP-1".to_owned(),
                vec![Widget {
                    kind: WidgetKind::Clock,
                    size: WidgetSize::Small,
                    at: (16.0, 16.0),
                }]
            )])
        );
        assert_eq!(read.dim, DimWidgets::Never);
        assert!(read.on_desktop);
    }
}
