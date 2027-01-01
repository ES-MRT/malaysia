use ctappearance::preferences::{Setting, ValueKind};
use ctdesign::Rgba;
use serde::{Deserialize, Serialize};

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
}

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
            EdgeColor::Custom => self.custom_color.map(|channels| {
                let [r, g, b] = channels.map(|channel| channel.clamp(0.0, 1.0));
                Rgba { r, g, b, a: 1.0 }
            }),
        }
    }

    pub fn tint(&self, accent: Rgba, wallpaper: Option<Rgba>, transparency_reduced: bool) -> Rgba {
        let tint =
            self.chosen_color(accent, wallpaper)
                .map_or(design::SPACES_STRIP_TINT, |color| Rgba {
                    a: design::SCREEN_FRAME_OPACITY,
                    ..color
                });
        match transparency_reduced || self.background == EdgeBackground::Solid {
            true => Rgba { a: 1.0, ..tint },
            false => tint,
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
        for color in [
            EdgeColor::Automatic,
            EdgeColor::Wallpaper,
            EdgeColor::Custom,
        ] {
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
}
