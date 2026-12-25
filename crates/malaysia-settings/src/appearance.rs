use bk::app::use_watched;
use bk::choices::{ChoiceCards, ColorWell, RadioGroup};
use bk::menu::MenuIcon;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::styles::{ChoiceCardsStyle, ShadowStyle};
use bk::theme::{resolved, resolved_with, use_appearance};
use ctappearance::icon_style::{IconStyle, IconTone};
use ctappearance::{
    AppearanceConfig, ColorScheme, ScrollBarClick, ScrollBars, SidebarIconSize, TintParts,
    TintStrength, TrafficLightStyle, WindowColorMode, appearance_path, load_appearance,
};
use ctdesign::{ACCENT_SWATCHES, HAIRLINE, ICON_PLATE, KNOB_SHADOW, MENU_POPOVER, Rgba, SETTINGS};
use cursetools::portrait::covering;
use malaysia_config::{StoredValue, Wallpaper, fluid_ink_thumbnail, thumbnail_path};
use std::path::PathBuf;
use torin::prelude::Position;

use crate::controls::{BLACK, WHITE, saved, use_synced, use_wallpaper_miniature};
use crate::localize::tr;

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
const WEATHER_ICON: &[u8] = include_bytes!("symbols/weather.svg");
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
const PARTS: [&str; 5] = ["sidebars", "window", "groups", "controls", "menus"];

fn save(key: &'static str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(key, malaysia_config::store(DOMAIN, key, value))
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
        .map(|index| index + 1)
}

fn save_swatch(key: &'static str, index: Option<usize>) -> std::io::Result<()> {
    match index {
        Some(0) => saved(key, malaysia_config::unset(DOMAIN, key)),
        Some(index) => save(key, channels(ACCENT_SWATCHES[index - 1].1)),
        None => Ok(()),
    }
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
            malaysia_config::store_scheme(index == AUTO, index == 1),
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
    let highlight = use_synced(
        swatch_index(config.highlight_color).unwrap_or_default(),
        |index: usize| save_swatch("highlight_color", Some(index)),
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
    let icon_color = use_synced(
        swatch_index(config.icon_color).unwrap_or_default(),
        |index: usize| save_swatch("icon_color", Some(index)),
    );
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
        saved("dark_tint", malaysia_config::store_dark_tint(on))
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
                .row(
                    Row::new(tr!("color")).control(
                        ColorWell::accents(tr!("color"), accent)
                            .multicolor(tr!("multicolor"))
                            .disabled(*wallpaper_accent.read()),
                    ),
                )
                .row(Row::new(tr!("text-highlight-color")).control(swatch_popup(
                    tr!("text-highlight-color"),
                    tr!("accent-color"),
                    resolved().accent_colors.selected_text,
                    highlight,
                ))),
        )
        .section(
            Section::new()
                .row(Row::new(tr!("icon-widget-style")).control(icon_cards(icon_style)))
                .row(Row::new(tr!("folder-color")).control(swatch_popup(
                    tr!("folder-color"),
                    tr!("automatic"),
                    resolved().accent,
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
    let wallpaper = Wallpaper::load();
    let variant = match wallpaper.ink().is_some() {
        true => fluid_ink_thumbnail(&wallpaper.fluid_ink, wallpaper.fluid_ink.dark(dark)),
        false => wallpaper
            .picture
            .filter(has_variants)
            .and_then(|file| thumbnail_path(&file, dark)),
    };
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
                .continuous(false),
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

fn swatch_popup(
    title: &'static str,
    first: &'static str,
    first_swatch: Rgba,
    selection: State<usize>,
) -> PopUpButton {
    ACCENT_SWATCHES.iter().fold(
        PopUpButton::new(title, selection)
            .icon_item(first, MenuIcon::Swatch(first_swatch))
            .separator(),
        |popup, (name, swatch)| {
            popup.icon_item(bk::choices::swatch_name(name), MenuIcon::Swatch(*swatch))
        },
    )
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
                Image::data(WEATHER_ICON)
                    .app_icon()
                    .size(ICON_TILE / ICON_PLATE.body),
            )
    }
}
