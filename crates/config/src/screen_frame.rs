use ctappearance::preferences::{Setting, ValueKind};
use ctdesign::Rgba;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct ScreenFrame {
    pub shown: bool,
    pub dock: FrameDock,
    #[serde(flatten)]
    pub surface: EdgeSurface,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct EdgeSurface {
    pub color: EdgeColor,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_color: Option<[f32; 3]>,
    pub background: EdgeBackground,
    #[serde(deserialize_with = "transparency")]
    pub transparency: f32,
}

pub const EDGE_TRANSPARENCIES: std::ops::RangeInclusive<f32> = 0.0..=0.9;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeColor {
    #[default]
    Automatic,
    Light,
    Dark,
    Accent,
    Wallpaper,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum EdgeBackground {
    #[default]
    Blurred,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FrameDock {
    #[default]
    PartOfFrame,
    Independent,
}

pub(crate) const EDGE_COLORS: ValueKind = ValueKind::Choice(&[
    "automatic",
    "light",
    "dark",
    "accent",
    "wallpaper",
    "custom",
]);
pub(crate) const EDGE_BACKGROUNDS: ValueKind = ValueKind::Choice(&["blurred", "solid"]);
pub(crate) const EDGE_TRANSPARENCY: ValueKind = ValueKind::Number(
    *EDGE_TRANSPARENCIES.start() as f64,
    *EDGE_TRANSPARENCIES.end() as f64,
);

fn transparency<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, EDGE_TRANSPARENCIES)
}

impl ScreenFrame {
    pub const DOMAIN: &str = "screen-frame";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "shown",
            ValueKind::Switch,
            "A frame with round inner corners goes around each display; the menu bar is part of it.",
        ),
        Setting::new(
            "dock",
            ValueKind::Choice(&["part-of-frame", "independent"]),
            "The Dock joins the frame, or keeps its own glass a little further in.",
        ),
        Setting::new(
            "color",
            EDGE_COLORS,
            "Color of the frame: automatic is a neutral gray, wallpaper the picture's own, custom the one in custom-color.",
        ),
        Setting::new(
            "custom-color",
            ValueKind::Color,
            "Color of the frame while color is custom.",
        ),
        Setting::new(
            "background",
            EDGE_BACKGROUNDS,
            "The frame shows what is behind it blurred, or is solid.",
        ),
        Setting::new(
            "transparency",
            EDGE_TRANSPARENCY,
            "How much of what is behind shows through the frame while background is solid, from 0 to 0.9.",
        ),
    ];

    pub fn load() -> ScreenFrame {
        crate::load(ScreenFrame::DOMAIN)
    }

    pub fn holds_dock(&self) -> bool {
        self.shown && self.dock == FrameDock::PartOfFrame
    }

    pub fn width(&self) -> i32 {
        match self.shown {
            true => design::SCREEN_FRAME_WIDTH,
            false => 0,
        }
    }

    pub fn dock_inset(&self) -> i32 {
        match self.dock {
            FrameDock::PartOfFrame => 0,
            FrameDock::Independent => self.width(),
        }
    }
}

impl EdgeSurface {
    pub fn chosen_color(&self, accent: Rgba, wallpaper: Option<Rgba>) -> Option<Rgba> {
        match self.color {
            EdgeColor::Automatic => None,
            EdgeColor::Light => Some(design::SCREEN_FRAME_LIGHT),
            EdgeColor::Dark => Some(design::SCREEN_FRAME_DARK),
            EdgeColor::Accent => Some(accent),
            EdgeColor::Wallpaper => wallpaper,
            EdgeColor::Custom => Some(self.custom_color.map_or(accent, |channels| {
                let [r, g, b] = channels.map(|channel| channel.clamp(0.0, 1.0));
                Rgba { r, g, b, a: 1.0 }
            })),
        }
    }

    pub fn tint(&self, accent: Rgba, wallpaper: Option<Rgba>, transparency_reduced: bool) -> Rgba {
        let tint =
            self.chosen_color(accent, wallpaper)
                .map_or(design::SPACES_STRIP_TINT, |color| Rgba {
                    a: design::SCREEN_FRAME_OPACITY,
                    ..color
                });
        let a = match self.background {
            _ if transparency_reduced => 1.0,
            EdgeBackground::Solid => 1.0 - self.transparency,
            EdgeBackground::Blurred => tint.a,
        };
        Rgba { a, ..tint }
    }

    pub fn in_use(self) -> EdgeSurface {
        EdgeSurface {
            custom_color: self
                .custom_color
                .filter(|_| self.color == EdgeColor::Custom),
            transparency: match self.background {
                EdgeBackground::Blurred => 0.0,
                EdgeBackground::Solid => self.transparency,
            },
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENT: Rgba = Rgba::rgb8(0, 120, 249);

    fn surface(color: EdgeColor) -> EdgeSurface {
        EdgeSurface {
            color,
            ..EdgeSurface::default()
        }
    }

    #[test]
    fn an_edge_with_no_color_of_its_own_is_the_gray_of_the_expansion_bar() {
        for color in [EdgeColor::Automatic, EdgeColor::Wallpaper] {
            assert_eq!(
                surface(color).tint(ACCENT, None, false),
                design::SPACES_STRIP_TINT
            );
        }
    }

    #[test]
    fn an_edge_is_opaque_when_it_is_solid_or_transparency_is_reduced() {
        let accent = surface(EdgeColor::Accent);
        assert_eq!(
            accent.tint(ACCENT, None, false).a,
            design::SCREEN_FRAME_OPACITY
        );
        assert_eq!(accent.tint(ACCENT, None, true), ACCENT);
        let solid = EdgeSurface {
            background: EdgeBackground::Solid,
            ..accent
        };
        assert_eq!(solid.tint(ACCENT, None, false), ACCENT);
    }

    #[test]
    fn only_a_solid_edge_is_see_through_by_its_transparency_and_not_while_it_is_reduced() {
        let blurred = EdgeSurface {
            transparency: 0.4,
            ..surface(EdgeColor::Accent)
        };
        assert_eq!(
            blurred.tint(ACCENT, None, false).a,
            design::SCREEN_FRAME_OPACITY
        );
        let solid = EdgeSurface {
            background: EdgeBackground::Solid,
            ..blurred
        };
        assert!((solid.tint(ACCENT, None, false).a - 0.6).abs() < 1e-6);
        assert_eq!(solid.tint(ACCENT, None, true).a, 1.0);
    }

    #[test]
    fn two_edges_look_alike_when_only_what_they_do_not_use_differs() {
        let usual = surface(EdgeColor::Accent);
        let with_leftovers = EdgeSurface {
            custom_color: Some([1.0, 0.0, 0.0]),
            transparency: 0.4,
            ..usual
        };
        assert_eq!(with_leftovers.in_use(), usual);
        let solid = EdgeSurface {
            background: EdgeBackground::Solid,
            ..with_leftovers
        };
        assert_ne!(solid.in_use(), usual);
    }
}
