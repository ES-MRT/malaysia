use bk::app::use_watched;
use bk::choices::{ChoiceCards, ColorWell, RadioGroup};
use bk::menu::MenuIcon;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::theme::{resolved, use_appearance};
use bk::traffic::TrafficLights;
use ctappearance::icon_style::{IconStyle, IconTone};
use ctappearance::{
    AppearanceConfig, ColorScheme, ScrollBarClick, ScrollBars, SidebarIconSize, TintParts,
    TintStrength, TrafficLightStyle, WindowColorMode, appearance_path, load_appearance,
};
use ctdesign::{ACCENT_SWATCHES, ICON_PLATE, Rgba, SETTINGS};
use malaysia_config::StoredValue;

use crate::controls::GRAY;
use crate::localize::tr;

const DOMAIN: &str = "appearance";
const AUTO: usize = 2;
const SETTINGS_ICON: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../data/icons/hicolor/scalable/apps/org.malaysia.Settings.svg"
));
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

fn saved(key: &str, stored: std::io::Result<()>) {
    if let Err(error) = stored {
        eprintln!("{key} was not saved: {error}");
    }
}

fn save(key: &'static str, value: impl Into<StoredValue>) {
    saved(key, malaysia_config::store(DOMAIN, key, value));
}

fn use_synced<T: PartialEq + Clone + 'static>(current: T, store: impl Fn(T) + 'static) -> State<T> {
    let mut shown = use_state(|| current.clone());
    let mut last = use_state(|| current.clone());
    if *last.peek() != current {
        last.set(current.clone());
        shown.set(current);
    }
    use_side_effect(move || {
        let wanted = shown.read().clone();
        if wanted != *last.peek() {
            last.set(wanted.clone());
            store(wanted);
        }
    });
    shown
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

fn save_swatch(key: &'static str, index: Option<usize>) {
    match index {
        Some(0) => saved(key, malaysia_config::unset(DOMAIN, key)),
        Some(index) => save(key, channels(ACCENT_SWATCHES[index - 1].1)),
        None => {}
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

fn save_part(name: &'static str, on: bool) {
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
    save("tint_parts", kept);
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
        save("icon_style", ICON_STYLES[index].1)
    });
    let tone = use_synced(
        tones(style)
            .iter()
            .position(|(tone, _)| *tone == config.icon_tone)
            .unwrap_or_default(),
        |index: usize| {
            if let Some((_, key)) = tones(load_appearance().icon_style).get(index) {
                save("icon_tone", *key);
            }
        },
    );
    let icon_color = use_synced(
        swatch_index(config.icon_color).unwrap_or_default(),
        |index: usize| save_swatch("icon_color", Some(index)),
    );
    let tint = use_synced(tinted(&config), |on: bool| {
        save("wallpaper_tinting", on);
        if !on {
            save("window_color", "neutral");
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
        save("window_color", ["neutral", "accent"][index]);
        if index == 0 {
            save("wallpaper_tinting", true);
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
        .row(Row::new(tr!("window-controls")).control(traffic_popup(lights)))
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
                .row(
                    Row::new(tr!("icon-widget-style"))
                        .control(icon_cards(icon_style, config.icon_tone)),
                )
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
                .row(switch(tr!("tint-window-background"), tint, false)),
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
        Symbol::CircleHalf,
        GRAY,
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
        match self.dark {
            Some(dark) => rect()
                .width(Size::fill())
                .height(Size::fill())
                .child(SchemeWindow { dark })
                .into_element(),
            None => HStack::new()
                .width(Size::fill())
                .height(Size::fill())
                .child(half(false))
                .child(half(true))
                .into_element(),
        }
    }
}

fn half(dark: bool) -> Rect {
    rect()
        .width(Size::percent(50.0))
        .height(Size::fill())
        .overflow(Overflow::Clip)
        .child(SchemeWindow { dark })
}

#[derive(PartialEq)]
struct SchemeWindow {
    dark: bool,
}

impl Component for SchemeWindow {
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
        let line = |width: f32, fill: Rgba| {
            rect()
                .width(Size::percent(width))
                .height(Size::px(SPACE_2))
                .corner_radius(SPACE_1)
                .background(color(fill))
        };
        VStack::new()
            .width(Size::fill())
            .height(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .cross_align(Alignment::Start)
            .background(color(resolved.surfaces.window))
            .child(TrafficLights::new())
            .child(line(60.0, resolved.control_accent))
            .child(line(80.0, resolved.surfaces.control))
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
    PopUpButton::new(tr!("window-controls"), selection)
        .item(tr!("window-controls-standard"))
        .item(tr!("window-controls-accent"))
        .item(tr!("window-controls-wallpaper"))
}

fn icon_cards(selection: State<usize>, tone: IconTone) -> ChoiceCards {
    ICON_STYLES
        .iter()
        .zip([
            tr!("icon-style-default"),
            tr!("icon-style-dark"),
            tr!("icon-style-clear"),
            tr!("icon-style-tinted"),
        ])
        .fold(
            ChoiceCards::new(tr!("icon-widget-style"), selection),
            |cards, ((style, _), caption)| {
                cards.option(
                    caption,
                    IconCard {
                        style: *style,
                        tone,
                    },
                )
            },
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
    tone: IconTone,
}

impl Component for IconCard {
    fn render_key(&self) -> DiffKey {
        DiffKey::U64(self.style as u64 * 3 + self.tone as u64)
    }

    fn render(&self) -> impl IntoElement {
        let (style, tone) = (self.style, self.tone);
        use_appearance(move |config| {
            config.icon_style = style;
            config.icon_tone = tone;
        });
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(
                Image::data(SETTINGS_ICON)
                    .app_icon()
                    .size(SETTINGS.card_height as f32 * ICON_PLATE.body),
            )
    }
}
