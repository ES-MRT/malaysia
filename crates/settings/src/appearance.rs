use bk::app::use_watched;
use bk::choices::{ChoiceCards, ColorWell, RadioGroup};
use bk::color_picker::{ColorPanel, hex};
use bk::menu::MenuIcon;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::styles::{ChoiceCardsStyle, ColorWellStyle, ShadowStyle, SliderStyle};
use bk::theme::{resolved, resolved_with, use_appearance};
use config::{StoredValue, Wallpaper, WallpaperSpot, thumbnail_path};
use ctappearance::icon_style::{IconStyle, IconTone};
use ctappearance::{
    AppearanceConfig, ColorScheme, ScrollBarClick, ScrollBars, SidebarIconSize, TintParts,
    TintStrength, TrafficLightStyle, WindowColorMode, appearance_path, load_appearance,
};
use ctdesign::{
    ACCENT_SWATCHES, ACCENTS, HAIRLINE, ICON_PLATE, KNOB_SHADOW, MENU_POPOVER, Rgba, SETTINGS,
    SWITCH,
};
use design::TEXT_HIGHLIGHT_AUTOMATIC;
use services::portrait::covering;
use std::io::ErrorKind;
use std::path::PathBuf;
use torin::prelude::Position;

use crate::controls::{BLACK, WHITE, saved, use_synced, use_wallpaper_miniature};
use crate::localize::tr;
use crate::wallpaper::swatch;

const DOMAIN: &str = "appearance";
const AUTO: usize = 2;
const CARD_WIDTH: f32 = SETTINGS.card_width as f32;
const CARD_HEIGHT: f32 = SETTINGS.card_height as f32;
const CARD_SHADE: f32 = 0.34;
const CARD_BLUR: f32 = 3.5;
const SYSTEM_ITEM: (f32, f32, f32, f32) = (1.5, 1.75, 7.0, 5.25);
const MENU: (f32, f32, f32, f32) = (1.5, 7.5, 38.0, 13.0);
const MENU_INSET: f32 = 2.0;
const MENU_ROW: f32 = 5.0;
const MENU_RADIUS: f32 = 3.0;
const MENU_TINT: f32 = 0.36;
const MENU_EDGE: f32 = 0.2;
const WINDOW_TOP: f32 = 23.5;
const WINDOW_LEFT: f32 = 16.0;
const HALF_WINDOW_LEFT: f32 = 5.5;
const WINDOW_RADIUS: f32 = 9.0;
const WINDOW_FRAME: f32 = 2.5;
const PAPER: Rgba = Rgba::rgb8(248, 248, 248);
const PAGE_TINT: f32 = 0.03;
const LIGHT: f32 = 6.0;
const LIGHT_GAP: f32 = 4.0;
const LIGHT_INSET: f32 = 6.5;
const MUTING: f32 = 0.35;
const ACCENT_GAP: f32 = 10.0;
const ABOVE_THE_CIRCLES: i16 = 100;
const WEATHER_ICON: &[u8] = include_bytes!("symbols/weather.svg");
const WEATHER_ICON_DARK: &[u8] = include_bytes!("symbols/weather-dark.svg");
const ICON_TILE: f32 = SETTINGS.card_height as f32 * ICON_PLATE.body;
const ICON_STYLES: [(IconStyle, &str); 4] = [
    (IconStyle::Default, "default"),
    (IconStyle::Dark, "dark"),
    (IconStyle::Clear, "clear"),
    (IconStyle::Tinted, "tinted"),
];
const SCROLL_BARS: [(ScrollBars, &str); 3] = [
    (ScrollBars::Automatic, "automatic"),
    (ScrollBars::WhenScrolling, "when_scrolling"),
    (ScrollBars::Always, "always"),
];
const SIDEBAR_ICON_SIZES: [(SidebarIconSize, &str); 3] = [
    (SidebarIconSize::Small, "small"),
    (SidebarIconSize::Medium, "medium"),
    (SidebarIconSize::Large, "large"),
];
const SCROLL_CLICKS: [(ScrollBarClick, &str); 2] = [
    (ScrollBarClick::NextPage, "next_page"),
    (ScrollBarClick::ClickedSpot, "clicked_spot"),
];
const TRAFFIC_LIGHTS: [(TrafficLightStyle, &str); 3] = [
    (TrafficLightStyle::Standard, "standard"),
    (TrafficLightStyle::Accent, "accent"),
    (TrafficLightStyle::Wallpaper, "wallpaper"),
];
const STRENGTHS: [(TintStrength, &str); 4] = [
    (TintStrength::Subtle, "subtle"),
    (TintStrength::Normal, "normal"),
    (TintStrength::Strong, "strong"),
    (TintStrength::Intense, "intense"),
];
const MENU_ORDER: [&str; 8] = [
    "red", "orange", "yellow", "green", "blue", "purple", "pink", "graphite",
];
const PARTS: [&str; 5] = ["sidebars", "window", "groups", "controls", "menus"];

fn save(key: &'static str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(key, config::store(DOMAIN, key, value))
}

fn position<T: PartialEq>(table: &[(T, &str)], value: T) -> usize {
    table
        .iter()
        .position(|(entry, _)| *entry == value)
        .unwrap_or_default()
}

fn channels(color: Rgba) -> Vec<f64> {
    [color.r, color.g, color.b].map(f64::from).to_vec()
}

fn swatch_index(color: Option<[f32; 3]>) -> Option<usize> {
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

fn save_swatch(key: &'static str, index: Option<usize>) -> std::io::Result<()> {
    match index {
        Some(0) => saved(key, config::unset(DOMAIN, key)),
        Some(index) => ACCENT_SWATCHES
            .get(index - 1)
            .map_or(Ok(()), |(_, color)| save(key, channels(*color))),
        None => Ok(()),
    }
}

fn choose_color(key: &'static str, shown: Rgba) {
    ColorPanel::show(shown, move |color: Rgba| {
        let _ = save(key, channels(color));
    });
}

fn accent_row(stored: Option<[f32; 3]>, chosen: State<Option<usize>>, disabled: bool) -> Rect {
    let resolved = resolved();
    let mut swatches: Vec<_> = ACCENTS
        .iter()
        .map(|accent| {
            let colors = accent.colors(resolved.scheme.is_dark(), resolved.contrast);
            (accent.name, colors.control)
        })
        .collect();
    let custom = stored.filter(|_| swatch_index(stored) > Some(ACCENT_SWATCHES.len()));
    if let Some([r, g, b]) = custom {
        swatches.push((tr!("custom-accent"), Rgba { r, g, b, a: 1.0 }));
    }
    let size = SETTINGS.swatch_size as f32;
    let last = swatches.len() as f32 * (size + ACCENT_GAP);
    let shown = custom.map_or(resolved.control_accent, |[r, g, b]| Rgba {
        r,
        g,
        b,
        a: 1.0,
    });
    let choose = match custom {
        Some(_) => rect()
            .layer(ABOVE_THE_CIRCLES)
            .position(Position::new_absolute().left(last).top(0.0))
            .width(Size::px(size))
            .height(Size::px(size)),
        None => swatch(size, ShapeStyle::Role(Role::SystemFill), None, false).child(
            Image::system(Symbol::Plus)
                .size(size / 2.0)
                .color(Palette::current().secondary_label),
        ),
    };
    let choose = choose
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(tr!("choose-color"))
        .map(disabled.then_some(SWITCH.disabled_opacity), Rect::opacity)
        .maybe(!disabled, |circle| {
            circle.on_press(move |_| choose_color("accent_color", shown))
        });
    rect()
        .direction(Direction::Horizontal)
        .spacing(ACCENT_GAP)
        .child(
            ColorWell::new(tr!("color"), &swatches, chosen)
                .multicolor(tr!("multicolor"))
                .style(|style| ColorWellStyle {
                    spacing: ACCENT_GAP,
                    ..style
                })
                .disabled(disabled),
        )
        .child(choose)
}

fn named_color(name: &str) -> Option<Rgba> {
    ACCENT_SWATCHES
        .iter()
        .find(|(swatch, _)| *swatch == name)
        .map(|(_, color)| *color)
}

fn menu_colors(stored: Option<[f32; 3]>) -> (Vec<(Option<&'static str>, Rgba)>, usize) {
    let mut colors: Vec<_> = MENU_ORDER
        .iter()
        .filter_map(|name| Some((Some(*name), named_color(name)?)))
        .collect();
    let Some([r, g, b]) = stored else {
        return (colors, 0);
    };
    let chosen = Rgba { r, g, b, a: 1.0 };
    let at = colors
        .iter()
        .position(|(_, color)| color.to_rgba8() == chosen.to_rgba8())
        .unwrap_or_else(|| {
            colors.push((None, chosen));
            colors.len() - 1
        });
    (colors, at + 1)
}

fn use_menu_color(key: &'static str, stored: Option<[f32; 3]>, automatic: Rgba) -> State<usize> {
    let (colors, chosen) = menu_colors(stored);
    use_synced(chosen, move |index: usize| {
        let Some(at) = index.checked_sub(1) else {
            return saved(key, config::unset(DOMAIN, key));
        };
        if let Some((_, color)) = colors.get(at) {
            return save(key, channels(*color));
        }
        let shown = stored.map_or(automatic, |[r, g, b]| Rgba { r, g, b, a: 1.0 });
        choose_color(key, shown);
        Err(ErrorKind::Interrupted.into())
    })
}

fn scheme_index(config: &AppearanceConfig) -> usize {
    match (config.automatic_scheme, config.color_scheme.is_dark()) {
        (true, _) => AUTO,
        (false, dark) => usize::from(dark),
    }
}

fn tones(style: IconStyle) -> &'static [(IconTone, &'static str)] {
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

fn default_tone(style: IconStyle) -> (IconTone, &'static str) {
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

fn tinted(config: &AppearanceConfig) -> bool {
    config.wallpaper_tinting || config.window_color == WindowColorMode::Accent
}

fn part<'a>(parts: &'a mut TintParts, name: &str) -> Option<&'a mut bool> {
    Some(match name {
        "sidebars" => &mut parts.sidebars,
        "window" => &mut parts.window,
        "groups" => &mut parts.groups,
        "controls" => &mut parts.controls,
        "menus" => &mut parts.menus,
        "bars" => &mut parts.bars,
        _ => return None,
    })
}

fn save_part(name: &'static str, on: bool) -> std::io::Result<()> {
    let mut parts = load_appearance().tint_parts;
    if let Some(chosen) = part(&mut parts, name) {
        *chosen = on;
    }
    let kept: Vec<&str> = PARTS
        .iter()
        .chain(&["bars"])
        .copied()
        .filter(|name| part(&mut parts, name).is_some_and(|on| *on))
        .collect();
    save("tint_parts", kept)
}

fn radios(
    title: &'static str,
    selection: State<usize>,
    options: &[&'static str],
    disabled: bool,
) -> Row {
    Row::new(title).stacked().control(
        options
            .iter()
            .fold(RadioGroup::new(title, selection), |radios, option| {
                radios.option(*option)
            })
            .disabled(disabled),
    )
}

fn switch(title: &'static str, on: State<bool>, disabled: bool) -> Row {
    Row::new(title).control(
        Switch::new(title, on)
            .size(ControlSize::Mini)
            .disabled(disabled),
    )
}

pub fn pane() -> Pane {
    let config = use_watched(|| vec![appearance_path()], load_appearance);
    let config = config.read().clone();
    let style = config.icon_style;
    let scheme = use_synced(scheme_index(&config), |index: usize| {
        saved(
            "color_scheme",
            config::store_scheme(index == AUTO, index == 1),
        )
    });
    let glass = use_synced(config.glass_tint, |amount: f32| {
        save(
            "NSGlassTintAmount",
            (f64::from(amount) * 100.0).round() / 100.0,
        )
    });
    let accent = use_synced(swatch_index(config.accent_color), |index| {
        save_swatch("accent_color", index)
    });
    let wallpaper_accent = use_synced(config.wallpaper_accent, |on: bool| {
        save("wallpaper_accent", on)
    });
    let highlight = use_menu_color(
        "highlight_color",
        config.highlight_color,
        resolved().accent_colors.selected_text,
    );
    let icon_style = use_synced(position(&ICON_STYLES, style), |index: usize| {
        let (style, key) = ICON_STYLES[index];
        save("icon_style", key)?;
        save("icon_tone", default_tone(style).1)
    });
    let tone = use_synced(
        tones(style)
            .iter()
            .position(|(tone, _)| *tone == config.icon_tone)
            .unwrap_or_default(),
        |index: usize| {
            tones(load_appearance().icon_style)
                .get(index)
                .map_or(Ok(()), |(_, key)| save("icon_tone", *key))
        },
    );
    let (folder_title, automatic_folder) = match style {
        IconStyle::Tinted => (tr!("icon-widget-folder-color"), resolved().accent),
        _ => (
            tr!("folder-color"),
            named_color("blue").unwrap_or(resolved().accent),
        ),
    };
    let icon_color = use_menu_color("icon_color", config.icon_color, automatic_folder);
    let tint = use_synced(tinted(&config), |on: bool| {
        save("wallpaper_tinting", on)?;
        match on {
            true => Ok(()),
            false => save("window_color", "neutral"),
        }
    });
    let scroll_bars = use_synced(position(&SCROLL_BARS, config.scroll_bars), |index| {
        save("scroll_bars", SCROLL_BARS[index].1)
    });
    let scroll_click = use_synced(position(&SCROLL_CLICKS, config.scroll_bar_click), |index| {
        save("scroll_bar_click", SCROLL_CLICKS[index].1)
    });
    let lights = use_synced(position(&TRAFFIC_LIGHTS, config.traffic_lights), |index| {
        save("traffic_lights", TRAFFIC_LIGHTS[index].1)
    });
    let dark_tint = use_synced(config.dark_tint, |on: bool| {
        saved("dark_tint", config::store_dark_tint(on))
    });
    let accent_source = config.window_color == WindowColorMode::Accent;
    let source = use_synced(usize::from(accent_source), |index: usize| {
        save("window_color", ["neutral", "accent"][index])?;
        match index {
            0 => save("wallpaper_tinting", true),
            _ => Ok(()),
        }
    });
    let strength = use_synced(
        position(&STRENGTHS, config.tint_strength) as f32,
        |step: f32| save("tint_strength", STRENGTHS[step.round() as usize].1),
    );
    let in_light = use_synced(config.wallpaper_tinting_in_light, |on: bool| {
        save("wallpaper_tinting_in_light", on)
    });
    let mut parts = config.tint_parts;
    let checks = PARTS.map(|name| {
        let on = part(&mut parts, name).is_some_and(|on| *on);
        use_synced(on, move |on| save_part(name, on))
    });
    let bars = use_synced(config.tint_parts.bars, |on| save_part("bars", on));

    let sidebar_icons = use_synced(
        position(&SIDEBAR_ICON_SIZES, config.sidebar_icon_size),
        |index: usize| save("sidebar_icon_size", SIDEBAR_ICON_SIZES[index].1),
    );

    let untinted = !tinted(&config);
    let parts_row = Row::new(tr!("tint-parts")).stacked().control(
        VStack::new()
            .cross_align(Alignment::Start)
            .spacing(SPACE_1)
            .children(PARTS.iter().zip(checks).map(|(name, on)| {
                Checkbox::new(part_name(name), on)
                    .disabled(untinted)
                    .into_element()
            })),
    );
    let mut malaysia = Section::titled(tr!("malaysia")).row(switch(
        tr!("color-from-wallpaper"),
        wallpaper_accent,
        false,
    ));
    if !tones(style).is_empty() {
        malaysia = malaysia.row(Row::new(tr!("icon-tone")).control(tone_radios(style, tone)));
    }
    let malaysia = malaysia
        .row(switch(tr!("dark-tint"), dark_tint, false))
        .row(radios(
            tr!("tint-source"),
            source,
            &[tr!("tint-source-wallpaper"), tr!("tint-source-accent")],
            untinted,
        ))
        .row(
            Row::new(tr!("tint-intensity")).control(
                Slider::stepped(tr!("tint-intensity"), STRENGTHS.len(), strength)
                    .labels(&[tr!("tint-strength-subtle"), tr!("tint-strength-intense")])
                    .disabled(untinted),
            ),
        )
        .row(switch(
            tr!("tint-in-light"),
            in_light,
            untinted || accent_source,
        ))
        .row(parts_row)
        .row(switch(tr!("tint-menu-bar-and-dock"), bars, untinted));
    let form = Form::new()
        .section(
            Section::new()
                .row(Row::new(tr!("appearance")).control(scheme_cards(scheme)))
                .row(Row::new(tr!("liquid-glass")).control(liquid_glass(glass))),
        )
        .section(
            Section::titled(tr!("theme"))
                .row(Row::new(tr!("color")).control(accent_row(
                    config.accent_color,
                    accent,
                    *wallpaper_accent.read(),
                )))
                .row(Row::new(tr!("text-highlight-color")).control(color_popup(
                    tr!("text-highlight-color"),
                    automatic_highlight(),
                    config.highlight_color,
                    highlight,
                ))),
        )
        .section(
            Section::new()
                .row(Row::new(tr!("icon-widget-style")).control(icon_cards(icon_style)))
                .row(Row::new(folder_title).control(color_popup(
                    folder_title,
                    MenuIcon::Swatch(automatic_folder),
                    config.icon_color,
                    icon_color,
                ))),
        )
        .section(
            Section::titled(tr!("windows"))
                .row(Row::new(tr!("sidebar-icon-size")).control(sidebar_icon_popup(sidebar_icons)))
                .row(switch(tr!("tint-window-background"), tint, false))
                .row(Row::new(tr!("window-controls")).control(traffic_popup(lights))),
        )
        .section(
            Section::new()
                .row(radios(
                    tr!("show-scroll-bars"),
                    scroll_bars,
                    &[
                        tr!("scroll-bars-automatic"),
                        tr!("scroll-bars-when-scrolling"),
                        tr!("scroll-bars-always"),
                    ],
                    false,
                ))
                .row(radios(
                    tr!("scroll-bar-click"),
                    scroll_click,
                    &[
                        tr!("scroll-bar-click-next-page"),
                        tr!("scroll-bar-click-spot"),
                    ],
                    false,
                )),
        )
        .section(Section::new().header(MoreInAccessibility))
        .section(malaysia);
    Pane::new(
        "appearance",
        tr!("appearance"),
        Symbol::Appearance,
        BLACK,
        form,
    )
}

fn part_name(name: &str) -> &'static str {
    match name {
        "sidebars" => tr!("tint-part-sidebars"),
        "window" => tr!("tint-part-window"),
        "groups" => tr!("tint-part-groups"),
        "controls" => tr!("tint-part-controls"),
        _ => tr!("tint-part-menus"),
    }
}

fn scheme_cards(selection: State<usize>) -> ChoiceCards {
    ChoiceCards::new(tr!("appearance"), selection)
        .style(|style| ChoiceCardsStyle {
            card_shadows: vec![ShadowStyle {
                color: Rgba {
                    a: CARD_SHADE,
                    ..BLACK
                },
                x: 0.0,
                y: 0.0,
                blur: CARD_BLUR,
                spread: 0.0,
                inner: false,
            }],
            ..style
        })
        .option(tr!("scheme-light"), SchemePreview { dark: Some(false) })
        .option(tr!("scheme-dark"), SchemePreview { dark: Some(true) })
        .option(tr!("scheme-auto"), SchemePreview { dark: None })
}

#[derive(PartialEq)]
struct SchemePreview {
    dark: Option<bool>,
}

impl Component for SchemePreview {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.dark.map_or(2, u64::from))
    }

    fn render(&self) -> impl IntoElement {
        let miniature = use_wallpaper_miniature();
        let scene = |dark: bool, left: f32| {
            rect()
                .width(Size::px(CARD_WIDTH))
                .height(Size::px(CARD_HEIGHT))
                .maybe_child(
                    backdrop(miniature.clone(), dark)
                        .map(|miniature| covering(miniature, CARD_WIDTH, CARD_HEIGHT)),
                )
                .child(
                    rect()
                        .position(Position::new_absolute())
                        .child(SchemeWindows { dark, left }),
                )
        };
        let half = |dark: bool| {
            rect()
                .width(Size::px(CARD_WIDTH / 2.0))
                .height(Size::px(CARD_HEIGHT))
                .overflow(Overflow::Clip)
                .child(scene(dark, HALF_WINDOW_LEFT))
        };
        let card = match self.dark {
            Some(dark) => scene(dark, WINDOW_LEFT).into_element(),
            None => HStack::new()
                .spacing(0.0)
                .child(half(false))
                .child(half(true))
                .into_element(),
        };
        rect()
            .width(Size::px(CARD_WIDTH))
            .height(Size::px(CARD_HEIGHT))
            .overflow(Overflow::Clip)
            .child(card)
    }
}

fn backdrop(miniature: Option<Vec<u8>>, dark: bool) -> Option<Vec<u8>> {
    let has_variants =
        |file: &PathBuf| thumbnail_path(file, true).is_some_and(|path| path.exists());
    let wallpaper = Wallpaper::load_on(&WallpaperSpot::main_display());
    let variant = wallpaper.animated_still(dark).or_else(|| {
        let file = wallpaper.picture.filter(has_variants)?;
        thumbnail_path(&file, dark)
    });
    variant
        .and_then(|path| std::fs::read(path).ok())
        .or(miniature)
}

#[derive(PartialEq)]
struct SchemeWindows {
    dark: bool,
    left: f32,
}

impl Component for SchemeWindows {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(u64::from(self.dark))
    }

    fn render(&self) -> impl IntoElement {
        let dark = self.dark;
        use_appearance(move |config| {
            config.automatic_scheme = false;
            config.color_scheme = match (dark, config.dark_tint) {
                (false, _) => ColorScheme::Light,
                (true, false) => ColorScheme::Dark,
                (true, true) => ColorScheme::DarkTint,
            };
        });
        let resolved = resolved();
        let accent = resolved.control_accent;
        let (paper, ink, glow) = match dark {
            true => (BLACK, WHITE, 0.2),
            false => (PAPER, BLACK, 0.45),
        };
        let placed = |(left, top, width, height): (f32, f32, f32, f32)| {
            rect()
                .position(Position::new_absolute().left(left).top(top))
                .width(Size::px(width))
                .height(Size::px(height))
        };
        let system_item = placed(SYSTEM_ITEM)
            .center()
            .corner_radius(SYSTEM_ITEM.3 / 2.0)
            .background(color(Rgba { a: glow, ..WHITE }))
            .child(
                Image::system(Symbol::DesktopComputer)
                    .size(SYSTEM_ITEM.3)
                    .color(WHITE),
            );
        let menu = placed(MENU)
            .padding(MENU_INSET)
            .corner_radius(MENU_RADIUS)
            .background(color(paper.blend(accent, MENU_TINT)))
            .border(Border::new().width(HAIRLINE / 2.0).fill(color(Rgba {
                a: MENU_EDGE,
                ..WHITE
            })))
            .shadow(Shadow::from(ShadowStyle::from(KNOB_SHADOW)))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(MENU_ROW))
                    .corner_radius(MENU_RADIUS - MENU_INSET)
                    .background(color(accent)),
            );
        let traffic = &resolved.traffic_lights;
        let lights = [traffic.close.base, traffic.minimize.base, traffic.zoom.base].map(|fill| {
            rect()
                .width(Size::px(LIGHT))
                .height(Size::px(LIGHT))
                .corner_radius(LIGHT / 2.0)
                .background(color(muted(fill)))
        });
        let page = HStack::new()
            .width(Size::px(CARD_WIDTH))
            .height(Size::px(CARD_HEIGHT))
            .padding(LIGHT_INSET)
            .spacing(LIGHT_GAP)
            .main_align(Alignment::Start)
            .cross_align(Alignment::Start)
            .corner_radius(WINDOW_RADIUS - WINDOW_FRAME)
            .background(color(paper.blend(accent, PAGE_TINT)))
            .border(
                Border::new()
                    .width(HAIRLINE / 2.0)
                    .fill(color(paper.blend(ink, PAGE_TINT))),
            )
            .children(lights);
        let window = placed((self.left, WINDOW_TOP, CARD_WIDTH, CARD_HEIGHT))
            .padding(WINDOW_FRAME)
            .corner_radius(WINDOW_RADIUS)
            .background(color(paper))
            .shadow(Shadow::from(ShadowStyle::from(KNOB_SHADOW)))
            .child(page);
        rect()
            .width(Size::px(CARD_WIDTH))
            .height(Size::px(CARD_HEIGHT))
            .child(system_item)
            .child(menu)
            .child(window)
    }
}

fn muted(fill: Rgba) -> Rgba {
    let level = fill.luma();
    let toward = |channel: f32| channel + MUTING * (level - channel);
    Rgba {
        r: toward(fill.r),
        g: toward(fill.g),
        b: toward(fill.b),
        ..fill
    }
}

fn liquid_glass(amount: State<f32>) -> HStack {
    HStack::new()
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .child(glass_end(
            Symbol::CapsuleOnRectangle,
            tr!("liquid-glass-clear"),
        ))
        .child(
            Slider::new(tr!("liquid-glass"), amount)
                .range(0.0..=1.0)
                .continuous(false)
                .style(|style| SliderStyle {
                    width: style.width - SPACE_4,
                    ..style
                }),
        )
        .child(glass_end(
            Symbol::CapsuleOnRectangleFill,
            tr!("liquid-glass-tinted"),
        ))
}

fn glass_end(glyph: Symbol, name: &'static str) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Image)
        .a11y_alt(name)
        .child(Image::system(glyph).font(BODY))
}

fn color_popup(
    title: &'static str,
    automatic: MenuIcon,
    stored: Option<[f32; 3]>,
    selection: State<usize>,
) -> PopUpButton {
    menu_colors(stored)
        .0
        .into_iter()
        .fold(
            PopUpButton::new(title, selection)
                .icon_item(tr!("automatic"), automatic)
                .separator(),
            |popup, (name, color)| {
                let name = name.map_or(tr!("custom-color"), bk::choices::swatch_name);
                popup.icon_item(name, MenuIcon::Swatch(color))
            },
        )
        .separator()
        .item(tr!("choose-color"))
}

fn automatic_highlight() -> MenuIcon {
    let resolved = resolved();
    if !resolved.automatic_accent {
        return MenuIcon::Swatch(resolved.accent_colors.selected_text);
    }
    let [left, right] = TEXT_HIGHLIGHT_AUTOMATIC.map(hex);
    MenuIcon::svg(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><linearGradient id="g"><stop stop-color="{left}"/><stop offset="1" stop-color="{right}"/></linearGradient><circle cx="8" cy="8" r="8" fill="url(#g)"/></svg>"#
    ))
}

fn sidebar_icon_popup(selection: State<usize>) -> PopUpButton {
    PopUpButton::new(tr!("sidebar-icon-size"), selection)
        .item(tr!("sidebar-icon-small"))
        .item(tr!("sidebar-icon-medium"))
        .item(tr!("sidebar-icon-large"))
}

#[derive(PartialEq)]
struct MoreInAccessibility;

impl Component for MoreInAccessibility {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        HStack::new()
            .width(Size::fill())
            .main_align(Alignment::End)
            .child(
                Button::new(tr!("more-in-accessibility")).on_press(move |_| {
                    if let Some(link) = link {
                        link.open("accessibility");
                    }
                }),
            )
    }
}

fn traffic_popup(selection: State<usize>) -> PopUpButton {
    TRAFFIC_LIGHTS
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
        )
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

fn icon_cards(selection: State<usize>) -> ChoiceCards {
    ICON_STYLES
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
        )
}

fn tone_radios(style: IconStyle, selection: State<usize>) -> RadioGroup {
    tones(style).iter().fold(
        RadioGroup::new(tr!("icon-tone"), selection).style(|style| RadioGroupStyle {
            axis: Axis::Horizontal,
            ..style
        }),
        |radios, (tone, _)| radios.option(tone_name(style, *tone)),
    )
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
    fn the_menu_lists_macos_colors_and_a_custom_one_only_while_it_is_chosen() {
        let (colors, chosen) = menu_colors(None);
        let names: Vec<_> = colors.iter().filter_map(|(name, _)| *name).collect();
        assert_eq!((names.as_slice(), chosen), (MENU_ORDER.as_slice(), 0));

        let green = named_color("green").unwrap();
        let (colors, chosen) = menu_colors(Some([green.r, green.g, green.b]));
        assert_eq!((colors.len(), chosen), (8, 4));

        let (colors, chosen) = menu_colors(Some([0.1, 0.2, 0.3]));
        assert_eq!((colors.len(), chosen), (9, 9));
        assert_eq!(colors[8].0, None);
    }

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
