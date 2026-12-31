use bk::prelude::*;
use bk::sidebar::SymbolTile;
use bk::styles::{CornerStyle, FormStyle, Shape, SymbolTileStyle};
use bk::theme::resolved;
use ctappearance::icon_style::IconStyle;
use ctappearance::{AppearanceConfig, WindowColorMode, load_appearance, load_dominant};
use ctdesign::{Rgba, SETTINGS, SPACE_2, SPACE_4};
use design::{
    DESKTOP_BACKGROUND, GREETINGS_COLORS_BARS, GREETINGS_COLORS_BUTTON, GREETINGS_COLORS_DOCK,
    GREETINGS_COLORS_DOCK_RADIUS, GREETINGS_COLORS_DOCK_TOP, GREETINGS_COLORS_HIGHLIGHT,
    GREETINGS_COLORS_ICON, GREETINGS_COLORS_ICON_GAP, GREETINGS_COLORS_ICON_RADIUS,
    GREETINGS_COLORS_ICON_SYMBOL, GREETINGS_COLORS_LIGHT, GREETINGS_COLORS_LIGHT_INSET,
    GREETINGS_COLORS_LIGHT_PITCH, GREETINGS_COLORS_PREVIEW_HEIGHT, GREETINGS_COLORS_SELECTED_ROW,
    GREETINGS_COLORS_SIDEBAR, GREETINGS_COLORS_WINDOW, GREETINGS_COLORS_WINDOW_RADIUS,
    GREETINGS_COLORS_WINDOW_TOP, GREETINGS_GLASS_RADIUS, GREETINGS_THUMBNAIL_GAP,
    GREETINGS_THUMBNAIL_WIDTH,
};
use people::look::{
    self, ICON_STYLES, TRAFFIC_LIGHTS, channels, position, swatch_color, swatch_index, tones,
};
use torin::prelude::Position;

use super::{DARK_MINIATURE, LIGHT_MINIATURE, store};

use crate::shared::base::thumbnails::wallpaper_picture;

const DOMAIN: &str = "appearance";
const WIDTH: f32 = 3.0 * GREETINGS_THUMBNAIL_WIDTH + 2.0 * GREETINGS_THUMBNAIL_GAP;
const OVER_WHAT_IS_BEHIND: i16 = 1;
const SOURCES: [(WindowColorMode, &str); 2] = [
    (WindowColorMode::Neutral, "neutral"),
    (WindowColorMode::Accent, "accent"),
];
const APPS: [Rgba; 7] = [
    SETTINGS.tile_blue,
    SETTINGS.tile_orange,
    SETTINGS.tile_green,
    SETTINGS.tile_indigo,
    SETTINGS.tile_pink,
    SETTINGS.tile_cyan,
    SETTINGS.tile_black,
];
const AFTER_THE_LINE: [Rgba; 2] = [SETTINGS.tile_red, SETTINGS.tile_gray];

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Colors {
    first: State<AppearanceConfig>,
    accent: State<Option<usize>>,
    lights: State<usize>,
    tint: State<bool>,
    source: State<usize>,
    icons: State<usize>,
    tones: [State<usize>; ICON_STYLES.len()],
}

pub(super) fn use_colors(config: &AppearanceConfig) -> Colors {
    Colors {
        first: use_state(|| config.clone()),
        accent: use_state(|| swatch_index(config.accent_color)),
        lights: use_state(|| position(&TRAFFIC_LIGHTS, config.traffic_lights)),
        tint: use_state(|| look::tinted(config)),
        source: use_state(|| position(&SOURCES, config.window_color)),
        icons: use_state(|| position(&ICON_STYLES, config.icon_style)),
        tones: ICON_STYLES.map(|(style, _)| {
            let tone = match style == config.icon_style {
                true => config.icon_tone,
                false => look::default_tone(style).0,
            };
            use_state(|| position(tones(style), tone))
        }),
    }
}

impl Colors {
    fn chosen(self) -> AppearanceConfig {
        let icons = *self.icons.read();
        let style = ICON_STYLES[icons].0;
        let tint = *self.tint.read();
        let source = SOURCES[*self.source.read()].0;
        let mut config = load_appearance();
        config.accent_color = match self.accent.read().unwrap_or_default() {
            0 => None,
            index => swatch_color(index)
                .map(|Rgba { r, g, b, .. }| [r, g, b])
                .or(self.first.peek().accent_color),
        };
        config.traffic_lights = TRAFFIC_LIGHTS[*self.lights.read()].0;
        config.wallpaper_tinting = tint;
        config.window_color = match tint {
            true => source,
            false => WindowColorMode::Neutral,
        };
        config.icon_style = style;
        config.icon_tone = tones(style)
            .get(*self.tones[icons].read())
            .map_or(look::default_tone(style).0, |(tone, _)| *tone);
        config
    }

    pub(super) fn put_back(self) {
        write(&self.first.peek());
    }
}

fn write(wanted: &AppearanceConfig) {
    let stored = load_appearance();
    if wanted.accent_color != stored.accent_color {
        match wanted.accent_color {
            Some([r, g, b]) => store(DOMAIN, "accent_color", channels(Rgba { r, g, b, a: 1.0 })),
            None => {
                if let Err(error) = config::unset(DOMAIN, "accent_color") {
                    eprintln!("greetings did not save {DOMAIN}.accent_color: {error}");
                }
            }
        }
    }
    if wanted.wallpaper_tinting != stored.wallpaper_tinting {
        store(DOMAIN, "wallpaper_tinting", wanted.wallpaper_tinting);
    }
    for ((key, name), (_, before)) in names(wanted).into_iter().zip(names(&stored)) {
        if name != before {
            store(DOMAIN, key, name);
        }
    }
}

fn names(config: &AppearanceConfig) -> [(&'static str, &'static str); 4] {
    fn name<T: PartialEq>(table: &[(T, &'static str)], value: T) -> &'static str {
        table[position(table, value)].1
    }
    [
        (
            "traffic_lights",
            name(&TRAFFIC_LIGHTS, config.traffic_lights),
        ),
        ("window_color", name(&SOURCES, config.window_color)),
        ("icon_style", name(&ICON_STYLES, config.icon_style)),
        ("icon_tone", name(tones(IconStyle::Clear), config.icon_tone)),
    ]
}

#[derive(PartialEq)]
pub(super) struct ColorsStep {
    pub(super) colors: Colors,
}

impl Component for ColorsStep {
    fn render(&self) -> impl IntoElement {
        let colors = self.colors;
        use_side_effect(move || write(&colors.chosen()));
        let icons = *colors.icons.read();
        let style = ICON_STYLES[icons].0;
        let (title, sources) = look::tint_source(colors.source);
        let sources = sources
            .style(|style| RadioGroupStyle {
                axis: Axis::Horizontal,
                ..style
            })
            .disabled(!*colors.tint.read());
        let windows = Section::new()
            .row(look::window_controls_row(colors.lights))
            .row(
                Row::new(title).control(
                    HStack::new()
                        .cross_align(Alignment::Center)
                        .spacing(SPACE_4)
                        .child(sources)
                        .child(Switch::new(title, colors.tint).size(ControlSize::Mini)),
                ),
            );
        let mut looks = Section::new().row(look::icon_style_row(colors.icons));
        if !tones(style).is_empty() {
            looks = looks.row(look::tone_row(style, colors.tones[icons]));
        }
        VStack::new()
            .width(Size::px(WIDTH))
            .height(Size::fill())
            .spacing(SPACE_2)
            .child(Preview)
            .child(
                ScrollView::new().expanded().child(
                    Form::new()
                        .style(|style| FormStyle {
                            padding: [0.0; 4],
                            section_spacing: SPACE_2,
                            ..style
                        })
                        .section(Section::new().row(look::accent_row(
                            colors.first.peek().accent_color,
                            colors.accent,
                            false,
                            None,
                        )))
                        .section(windows)
                        .section(looks),
                ),
            )
    }
}

#[derive(PartialEq)]
struct Preview;

impl Component for Preview {
    fn render(&self) -> impl IntoElement {
        let desktop = use_hook(wallpaper_picture);
        let dominant = use_hook(load_dominant);
        let look = resolved();
        let look = dominant.map_or(look, |dominant| look.behind_window(dominant));
        let accent = look.control_accent;
        let fill = || ShapeStyle::Role(Role::SystemFill);
        let lights = &look.traffic_lights;
        let [light_left, light_top] = GREETINGS_COLORS_LIGHT_INSET;
        let [width, height] = GREETINGS_COLORS_WINDOW;
        let window = rect()
            .position(centered(width, GREETINGS_COLORS_WINDOW_TOP))
            .layer(OVER_WHAT_IS_BEHIND)
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(GREETINGS_COLORS_WINDOW_RADIUS)
            .overflow(Overflow::Clip)
            .background(color(look.surfaces.content))
            .child(
                rect()
                    .width(Size::px(GREETINGS_COLORS_SIDEBAR))
                    .height(Size::fill())
                    .background(color(
                        look.sidebar
                            .glass
                            .map_or(look.sidebar.bg, |glass| glass.solid),
                    )),
            )
            .children(
                [lights.close.base, lights.minimize.base, lights.zoom.base]
                    .into_iter()
                    .enumerate()
                    .map(|(index, light)| {
                        bar([
                            light_left + index as f32 * GREETINGS_COLORS_LIGHT_PITCH,
                            light_top,
                            GREETINGS_COLORS_LIGHT,
                            GREETINGS_COLORS_LIGHT,
                        ])
                        .background(color(light))
                        .into_element()
                    }),
            )
            .children(
                GREETINGS_COLORS_BARS
                    .iter()
                    .map(|area| bar(*area).background_style(fill()).into_element()),
            )
            .child(bar(GREETINGS_COLORS_SELECTED_ROW).background(color(accent)))
            .child(bar(GREETINGS_COLORS_HIGHLIGHT).background(color(look.text_highlight)))
            .child(bar(GREETINGS_COLORS_BUTTON).background(color(accent)));
        rect()
            .width(Size::fill())
            .height(Size::px(GREETINGS_COLORS_PREVIEW_HEIGHT))
            .corner_radius(GREETINGS_GLASS_RADIUS)
            .overflow(Overflow::Clip)
            .background(color(DESKTOP_BACKGROUND))
            .maybe_child(desktop.map(|desktop| {
                image(desktop)
                    .width(Size::px(WIDTH))
                    .height(Size::px(GREETINGS_COLORS_PREVIEW_HEIGHT))
                    .aspect_ratio(AspectRatio::Max)
                    .image_cover(ImageCover::Center)
            }))
            .child(window)
            .child(dock(look.scheme.is_dark()))
    }
}

fn centered(width: f32, top: f32) -> Position {
    Position::new_absolute()
        .left((WIDTH - width) / 2.0)
        .top(top)
}

fn bar([left, top, width, height]: [f32; 4]) -> Rect {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .layer(OVER_WHAT_IS_BEHIND)
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(height / 2.0)
}

fn dock(dark: bool) -> Rect {
    let miniature = match dark {
        true => DARK_MINIATURE,
        false => LIGHT_MINIATURE,
    };
    let [width, height] = GREETINGS_COLORS_DOCK;
    let icons = |tints: &[Rgba]| -> Vec<Element> {
        tints
            .iter()
            .enumerate()
            .map(|(index, tint)| app(index, *tint))
            .collect()
    };
    rect()
        .position(centered(width, GREETINGS_COLORS_DOCK_TOP))
        .layer(OVER_WHAT_IS_BEHIND)
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(GREETINGS_COLORS_DOCK_RADIUS)
        .direction(Direction::Horizontal)
        .center()
        .spacing(GREETINGS_COLORS_ICON_GAP)
        .background(color(miniature.dock))
        .children(icons(&APPS))
        .child(
            rect()
                .width(Size::px(1.0))
                .height(Size::px(GREETINGS_COLORS_ICON))
                .background(color(miniature.icon)),
        )
        .children(icons(&AFTER_THE_LINE))
}

fn app(index: usize, tint: Rgba) -> Element {
    let symbol = match index % 2 {
        0 => Symbol::StopFill,
        _ => Symbol::CircleFill,
    };
    SymbolTile::new(symbol, tint)
        .style(|style| SymbolTileStyle {
            size: GREETINGS_COLORS_ICON,
            symbol_size: GREETINGS_COLORS_ICON_SYMBOL,
            shape: Shape::RoundedRectangle {
                radius: GREETINGS_COLORS_ICON_RADIUS,
                style: CornerStyle::Continuous,
            },
            ..style
        })
        .into_element()
}
