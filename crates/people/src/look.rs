use bk::choices::{ChoiceCards, PalettePicker, RadioGroup};
use bk::menu::MenuIcon;
use bk::prelude::*;
use bk::styles::{ChoiceCardsStyle, CornerStyle, PalettePickerStyle, Shape};
use bk::theme::{resolved, resolved_with, use_appearance};
use ctappearance::icon_style::{IconStyle, IconTone};
use ctappearance::{AppearanceConfig, TrafficLightStyle, WindowColorMode};
use ctdesign::{ACCENT_SWATCHES, ACCENTS, ICON_PLATE, MENU_POPOVER, Rgba, SETTINGS, SPACE_1};

use crate::localize::tr;

pub const ACCENT_GAP: f32 = 10.0;
const WEATHER_ICON: &[u8] = include_bytes!("symbols/weather.svg");
const WEATHER_ICON_DARK: &[u8] = include_bytes!("symbols/weather-dark.svg");
const ICON_TILE: f32 = SETTINGS.card_height as f32 * ICON_PLATE.body;
pub const ICON_STYLES: [(IconStyle, &str); 4] = [
    (IconStyle::Default, "default"),
    (IconStyle::Dark, "dark"),
    (IconStyle::Clear, "clear"),
    (IconStyle::Tinted, "tinted"),
];
pub const TRAFFIC_LIGHTS: [(TrafficLightStyle, &str); 3] = [
    (TrafficLightStyle::Standard, "standard"),
    (TrafficLightStyle::Accent, "accent"),
    (TrafficLightStyle::Wallpaper, "wallpaper"),
];

pub fn position<T: PartialEq>(table: &[(T, &str)], value: T) -> usize {
    table
        .iter()
        .position(|(entry, _)| *entry == value)
        .unwrap_or_default()
}

pub fn channels(color: Rgba) -> Vec<f64> {
    [color.r, color.g, color.b].map(f64::from).to_vec()
}

pub fn swatch_index(color: Option<[f32; 3]>) -> Option<usize> {
    let Some([r, g, b]) = color else {
        return Some(0);
    };
    let chosen = Rgba { r, g, b, a: 1.0 }.to_rgba8();
    ACCENT_SWATCHES
        .iter()
        .position(|(_, swatch)| swatch.to_rgba8() == chosen)
        .or(Some(ACCENT_SWATCHES.len()))
        .map(|index| index + 1)
}

pub fn swatch_color(index: usize) -> Option<Rgba> {
    ACCENT_SWATCHES
        .get(index.checked_sub(1)?)
        .map(|(_, color)| *color)
}

pub fn custom_accent(stored: Option<[f32; 3]>) -> Option<Rgba> {
    stored
        .filter(|_| swatch_index(stored) > Some(ACCENT_SWATCHES.len()))
        .map(|[r, g, b]| Rgba { r, g, b, a: 1.0 })
}

pub fn accent_circles(
    (title, multicolor): (&'static str, &'static str),
    stored: Option<[f32; 3]>,
    chosen: State<Option<usize>>,
    disabled: bool,
    after: Option<Rect>,
) -> Rect {
    let resolved = resolved();
    let mut swatches: Vec<_> = ACCENTS
        .iter()
        .map(|accent| {
            let colors = accent.colors(resolved.scheme.is_dark(), resolved.contrast);
            (accent.name, colors.control)
        })
        .collect();
    swatches.extend(custom_accent(stored).map(|color| (tr!("custom-accent"), color)));
    rect()
        .direction(Direction::Horizontal)
        .spacing(ACCENT_GAP)
        .child(
            PalettePicker::new(title, &swatches, chosen)
                .multicolor(multicolor)
                .style(|style| PalettePickerStyle {
                    spacing: ACCENT_GAP,
                    ..style
                })
                .disabled(disabled),
        )
        .maybe_child(after)
}

pub fn accent_row(
    stored: Option<[f32; 3]>,
    chosen: State<Option<usize>>,
    disabled: bool,
    after: Option<Rect>,
) -> Row {
    let titles = (tr!("color"), tr!("multicolor"));
    Row::new(tr!("color")).control(accent_circles(titles, stored, chosen, disabled, after))
}

pub fn tones(style: IconStyle) -> &'static [(IconTone, &'static str)] {
    match style {
        IconStyle::Default => &[],
        IconStyle::Dark => &[(IconTone::Dark, "dark"), (IconTone::Automatic, "automatic")],
        IconStyle::Clear | IconStyle::Tinted => &[
            (IconTone::Light, "light"),
            (IconTone::Dark, "dark"),
            (IconTone::Automatic, "automatic"),
        ],
    }
}

pub fn default_tone(style: IconStyle) -> (IconTone, &'static str) {
    match style {
        IconStyle::Dark => (IconTone::Dark, "dark"),
        _ => (IconTone::Automatic, "automatic"),
    }
}

fn tone_name(style: IconStyle, tone: IconTone) -> &'static str {
    match (style, tone) {
        (IconStyle::Dark, IconTone::Dark) => tr!("icon-tone-always"),
        (_, IconTone::Light) => tr!("icon-tone-light"),
        (_, IconTone::Dark) => tr!("icon-tone-dark"),
        (_, IconTone::Automatic) => tr!("icon-tone-auto"),
    }
}

pub fn tinted(config: &AppearanceConfig) -> bool {
    config.wallpaper_tinting || config.window_color == WindowColorMode::Accent
}

pub fn tint_source(selection: State<usize>) -> (&'static str, RadioGroup) {
    let title = tr!("tint-source");
    let sources = RadioGroup::new(title, selection)
        .option(tr!("tint-source-wallpaper"))
        .option(tr!("tint-source-accent"));
    (title, sources)
}

pub fn window_controls_row(selection: State<usize>) -> Row {
    let popup = TRAFFIC_LIGHTS
        .iter()
        .zip([
            tr!("window-controls-standard"),
            tr!("window-controls-accent"),
            tr!("window-controls-wallpaper"),
        ])
        .fold(
            PopUpButton::new(tr!("window-controls"), selection),
            |popup, ((style, _), label)| {
                let looks = resolved_with(|config| config.traffic_lights = *style).traffic_lights;
                let lights = [looks.close.base, looks.minimize.base, looks.zoom.base];
                popup.icon_item(label, MenuIcon::Svg(lights_svg(lights).into()))
            },
        );
    Row::new(tr!("window-controls")).control(popup)
}

fn lights_svg(lights: [Rgba; 3]) -> String {
    let height = MENU_POPOVER.swatch_grid_size;
    let dot = MENU_POPOVER.swatch_grid_dot;
    let gap = MENU_POPOVER.swatch_grid_gap;
    let width = 3.0 * dot + 2.0 * gap;
    let top = (height - dot) / 2.0;
    let circles: String = lights
        .iter()
        .enumerate()
        .map(|(index, light)| {
            let left = index as f32 * (dot + gap);
            let [r, g, b, _] = light.to_rgba8();
            format!(
                r#"<circle cx="{}" cy="{}" r="{}" fill="rgb({r},{g},{b})"/>"#,
                left + dot / 2.0,
                top + dot / 2.0,
                dot / 2.0
            )
        })
        .collect();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{circles}</svg>"#
    )
}

pub fn icon_style_row(selection: State<usize>) -> Row {
    let cards = ICON_STYLES
        .iter()
        .zip([
            tr!("icon-style-default"),
            tr!("icon-style-dark"),
            tr!("icon-style-clear"),
            tr!("icon-style-tinted"),
        ])
        .fold(
            ChoiceCards::new(tr!("icon-widget-style"), selection).style(|style| ChoiceCardsStyle {
                card_size: (ICON_TILE, ICON_TILE),
                card_shape: Shape::RoundedRectangle {
                    radius: ICON_TILE * ICON_PLATE.corner,
                    style: CornerStyle::Continuous,
                },
                card_border: None,
                selection_gap: SPACE_1 / 2.0,
                ..style
            }),
            |cards, ((style, _), caption)| cards.option(caption, IconCard { style: *style }),
        );
    Row::new(tr!("icon-widget-style")).control(cards)
}

pub fn tone_row(style: IconStyle, selection: State<usize>) -> Row {
    let radios = tones(style).iter().fold(
        RadioGroup::new(tr!("icon-tone"), selection).style(|style| RadioGroupStyle {
            axis: Axis::Horizontal,
            ..style
        }),
        |radios, (tone, _)| radios.option(tone_name(style, *tone)),
    );
    Row::new(tr!("icon-tone")).control(radios)
}

#[derive(PartialEq)]
struct IconCard {
    style: IconStyle,
}

impl Component for IconCard {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.style as u64)
    }

    fn render(&self) -> impl IntoElement {
        let style = self.style;
        let tone = default_tone(style).0;
        use_appearance(move |config| {
            config.icon_style = style;
            config.icon_tone = tone;
        });
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(
                match style {
                    IconStyle::Dark => Image::data(WEATHER_ICON_DARK),
                    _ => Image::data(WEATHER_ICON).app_icon(),
                }
                .size(ICON_TILE / ICON_PLATE.body),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_outside_the_eight_is_the_ninth_circle() {
        assert_eq!(swatch_index(None), Some(0));
        let red = ACCENT_SWATCHES[3].1;
        assert_eq!(swatch_index(Some([red.r, red.g, red.b])), Some(4));
        assert_eq!(swatch_index(Some([0.1, 0.2, 0.3])), Some(9));
        assert!(
            ACCENTS
                .iter()
                .map(|accent| accent.name)
                .eq(ACCENT_SWATCHES.iter().map(|(name, _)| *name))
        );
    }
}
