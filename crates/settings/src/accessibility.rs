use bk::app::use_watched;
use bk::color_picker::ColorPicker;
use bk::menu::format_shortcut;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    Accessibility, AccessibilityFeature, Action, AppearanceConfig, COLOR_FILTER_INTENSITY,
    ColorFilter, DISPLAY_CONTRAST, Keyboard, MOUSE_KEYS_DELAY, MOUSE_KEYS_SPEED, MenuBar,
    POINTER_FILL, POINTER_OUTLINE, POINTER_SIZE, SLOW_KEYS_DELAY, StoredValue, ZOOM, domain_path,
    load_appearance,
};
use ctdesign::{Rgba, TEXT_SIZES};

use crate::controls::{BLUE, keep, saved, use_synced, with_percent};
use crate::freedesktop;
use crate::localize::{LOADER, tr};

const COLOR_PENCILS: &[u8] = include_bytes!("symbols/color-pencils.svg");
const COLOR_PENCILS_WIDTH: f32 = 349.0;
const COLOR_PENCILS_HEIGHT: f32 = 130.0;

const POINTER_SIZE_MARKS: usize = 7;

const ZOOM_PAGE: &str = "accessibility-zoom";
pub const DISPLAY_PAGE: &str = "accessibility-display";
const KEYBOARD_PAGE: &str = "accessibility-keyboard";
const POINTER_PAGE: &str = "accessibility-pointer";
const SHORTCUT_PAGE: &str = "accessibility-shortcut";
const MOTION_PAGE: &str = "accessibility-motion";
const TEXT_SIZE_PAGE: &str = "accessibility-text-size";

pub fn pane() -> Pane {
    let stored = use_watched(
        || {
            vec![
                domain_path("accessibility"),
                domain_path("appearance"),
                domain_path("menubar"),
                domain_path("keyboard"),
            ]
        },
        || {
            (
                Accessibility::load(),
                load_appearance(),
                MenuBar::load(),
                Keyboard::load(),
            )
        },
    );
    let (accessibility, appearance, menu_bar, keyboard) = stored.read().clone();
    let form = Form::new()
        .section(
            Section::titled(tr!("vision"))
                .row(Row::page(tr!("zoom"), ZOOM_PAGE).symbol(Symbol::MagnifyingGlass, BLUE))
                .row(Row::page(tr!("display"), DISPLAY_PAGE).symbol(Symbol::Display, BLUE))
                .row(Row::page(tr!("motion"), MOTION_PAGE).symbol(Symbol::PlayCircle, BLUE)),
        )
        .section(
            Section::titled(tr!("physical-and-motor"))
                .row(Row::page(tr!("keyboard"), KEYBOARD_PAGE).symbol(Symbol::Keyboard, BLUE))
                .row(
                    Row::page(tr!("pointer-control"), POINTER_PAGE)
                        .symbol(Symbol::ComputerMouseFill, BLUE),
                ),
        )
        .section(
            Section::titled(tr!("general")).row(
                Row::page(tr!("accessibility-shortcut"), SHORTCUT_PAGE)
                    .symbol(Symbol::Accessibility, BLUE),
            ),
        )
        .section(
            Section::titled(tr!("other-environments")).row(
                Row::page(tr!("freedesktop"), freedesktop::PAGE)
                    .symbol(Symbol::MacWindowOnRectangle, BLUE),
            ),
        );
    Pane::new(
        "accessibility",
        tr!("accessibility"),
        Symbol::Accessibility,
        BLUE,
        form,
    )
    .page(zoom_page(&accessibility, &appearance, &keyboard))
    .page(display_page(&accessibility, &appearance, &menu_bar).page(text_size_page(&appearance)))
    .page(motion_page(&appearance))
    .page(keyboard_page(&accessibility))
    .page(pointer_page(&accessibility))
    .page(shortcut_page(&accessibility, &keyboard))
    .page(freedesktop::page())
}

fn kept<T: Into<StoredValue>>(
    domain: &'static str,
    key: &'static str,
) -> impl Fn(T) -> std::io::Result<()> {
    move |value| keep(domain, key, value)
}

fn kept_feature(feature: AccessibilityFeature) -> impl Fn(bool) -> std::io::Result<()> {
    move |on| saved(feature.key(), feature.store(on))
}

#[derive(PartialEq)]
pub struct DisplayContrast(pub f32);

impl Component for DisplayContrast {
    fn render(&self) -> impl IntoElement {
        let contrast = use_synced(self.0, kept("accessibility", "display-contrast"));
        let slider = Slider::new(tr!("display-contrast"), contrast)
            .range(DISPLAY_CONTRAST)
            .labels(&[tr!("contrast-normal"), tr!("contrast-maximum")])
            .continuous(false);
        with_percent(slider, *contrast.read())
    }
}

fn opaque([r, g, b]: [f32; 3]) -> Rgba {
    Rgba { r, g, b, a: 1.0 }
}

fn use_color(key: &'static str, channels: [f32; 3]) -> State<Rgba> {
    use_synced(opaque(channels), move |color: Rgba| {
        keep("accessibility", key, vec![color.r, color.g, color.b])
    })
}

fn toggle(title: &'static str, on: State<bool>) -> Row {
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

fn zoom_page(
    accessibility: &Accessibility,
    appearance: &AppearanceConfig,
    keyboard: &Keyboard,
) -> Pane {
    let shortcuts = use_synced(
        AccessibilityFeature::Zoom.on(accessibility, appearance, keyboard),
        kept_feature(AccessibilityFeature::Zoom),
    );
    let scrolls = use_synced(
        accessibility.zoom_scroll,
        kept("accessibility", "zoom-scroll"),
    );
    let minimum = use_synced(
        accessibility.zoom_minimum,
        kept("accessibility", "zoom-minimum"),
    );
    let maximum = use_synced(
        accessibility.zoom_maximum,
        kept("accessibility", "zoom-maximum"),
    );
    let range = |title: &'static str, factor: State<f32>| {
        Row::new(title).control(Slider::new(title, factor).range(ZOOM).continuous(false))
    };
    let keys = keyboard
        .zoom_shortcuts()
        .filter(|shortcut| shortcut.on(keyboard))
        .fold(
            Section::new().row(toggle(tr!("zoom-use-shortcuts"), shortcuts)),
            |section, shortcut| {
                section.row(Row::value(
                    LOADER.get(&format!("shortcut-{}", shortcut.id)),
                    format_shortcut(shortcut.keys(keyboard)),
                ))
            },
        );
    let form = Form::new()
        .section(keys)
        .section(
            Section::new()
                .row(toggle(tr!("zoom-use-scroll"), scrolls))
                .row(Row::value(
                    tr!("zoom-scroll-modifier"),
                    format_shortcut("Control").trim_end_matches('+').to_owned(),
                )),
        )
        .section(
            Section::titled(tr!("zoom-range"))
                .row(range(tr!("zoom-maximum"), maximum))
                .row(range(tr!("zoom-minimum"), minimum)),
        );
    Pane::new(ZOOM_PAGE, tr!("zoom"), Symbol::MagnifyingGlass, BLUE, form)
}

fn display_page(
    accessibility: &Accessibility,
    appearance: &AppearanceConfig,
    menu_bar: &MenuBar,
) -> Pane {
    let menu_bar_size = use_synced(usize::from(menu_bar.large_text), |index: usize| {
        keep("menubar", "large-text", index == 1)
    });
    let contrast = use_synced(appearance.contrast, kept("appearance", "contrast"));
    let transparency = use_synced(
        appearance.reduce_transparency,
        kept("appearance", "reduce_transparency"),
    );
    let without_color = use_synced(
        appearance.differentiate_without_color,
        kept("appearance", "differentiate_without_color"),
    );
    let button_shapes = use_synced(appearance.show_borders, kept("appearance", "show_borders"));
    let inverted = use_synced(
        accessibility.invert_colors,
        kept_feature(AccessibilityFeature::InvertColors),
    );
    let shake = use_synced(
        accessibility.shake_to_locate,
        kept("accessibility", "shake-to-locate"),
    );
    let pointer_size = use_synced(
        accessibility.pointer_size,
        kept("accessibility", "pointer-size"),
    );
    let mut pointer_outline =
        use_color("pointer-outline-color", accessibility.pointer_outline_color);
    let mut pointer_fill = use_color("pointer-fill-color", accessibility.pointer_fill_color);
    let filtered = use_synced(
        accessibility.color_filters,
        kept_feature(AccessibilityFeature::ColorFilters),
    );
    let chosen_filter = ColorFilter::ALL
        .iter()
        .position(|filter| *filter == accessibility.color_filter)
        .unwrap_or_default();
    let filter = use_synced(chosen_filter, |index: usize| {
        keep(
            "accessibility",
            "color-filter",
            ColorFilter::ALL[index].key(),
        )?;
        match Accessibility::load().color_filters && ColorFilter::ALL[index].shifts_hue() {
            true => keep("accessibility", "invert-colors", false),
            false => Ok(()),
        }
    });
    let tint = use_color("color-tint", accessibility.color_tint);
    let intensity = use_synced(
        accessibility.color_filter_intensity,
        kept("accessibility", "color-filter-intensity"),
    );
    let filter_types = [
        tr!("grayscale"),
        tr!("red-green-filter"),
        tr!("green-red-filter"),
        tr!("blue-yellow-filter"),
        tr!("color-tint-filter"),
    ];
    let mut filters = Section::titled(tr!("color-filters-section"))
        .illustration(
            VStack::new()
                .width(Size::fill())
                .padding((SPACE_4, 0.0, 0.0, 0.0))
                .cross_align(Alignment::Center)
                .child(Image::data(COLOR_PENCILS).frame(COLOR_PENCILS_WIDTH, COLOR_PENCILS_HEIGHT)),
        )
        .row(toggle(tr!("color-filters"), filtered))
        .row(
            Row::new(tr!("filter-type")).control(filter_types.into_iter().fold(
                PopUpButton::new(tr!("filter-type"), filter),
                PopUpButton::item,
            )),
        );
    if ColorFilter::ALL[*filter.read()] == ColorFilter::ColorTint {
        filters = filters.row(Row::new(tr!("tint")).control(ColorPicker::new(tr!("tint"), tint)));
    }
    let form = Form::new()
        .section(
            Section::titled(tr!("display"))
                .row(toggle(tr!("invert-colors"), inverted))
                .row(toggle(tr!("increase-contrast"), contrast))
                .row(toggle(tr!("reduce-transparency"), transparency))
                .row(toggle(tr!("differentiate-without-color"), without_color))
                .row(toggle(tr!("show-button-shapes"), button_shapes))
                .row(
                    Row::new(tr!("display-contrast"))
                        .detail(tr!("display-contrast-note"))
                        .control(DisplayContrast(accessibility.display_contrast)),
                ),
        )
        .section(
            Section::titled(tr!("text"))
                .row(Row::page(tr!("text-size"), TEXT_SIZE_PAGE))
                .row(
                    Row::new(tr!("menu-bar-size")).control(
                        PopUpButton::new(tr!("menu-bar-size"), menu_bar_size)
                            .item(tr!("menu-bar-size-default"))
                            .item(tr!("menu-bar-size-large")),
                    ),
                ),
        )
        .section(
            Section::titled(tr!("pointer"))
                .row(toggle(tr!("shake-to-locate"), shake).detail(tr!("shake-to-locate-note")))
                .row(
                    Row::new(tr!("pointer-size")).control(
                        Slider::new(tr!("pointer-size"), pointer_size)
                            .range(POINTER_SIZE)
                            .labels(&[tr!("pointer-size-normal"), tr!("pointer-size-large")])
                            .number_of_tick_marks(POINTER_SIZE_MARKS)
                            .continuous(false),
                    ),
                ),
        )
        .section(
            Section::new()
                .row(
                    Row::new(tr!("pointer-outline-color")).control(ColorPicker::new(
                        tr!("pointer-outline-color"),
                        pointer_outline,
                    )),
                )
                .row(
                    Row::new(tr!("pointer-fill-color"))
                        .control(ColorPicker::new(tr!("pointer-fill-color"), pointer_fill)),
                )
                .row(
                    Row::new("").control(Button::new(tr!("pointer-reset-colors")).on_press(
                        move |_| {
                            pointer_outline.set(opaque(POINTER_OUTLINE));
                            pointer_fill.set(opaque(POINTER_FILL));
                        },
                    )),
                ),
        )
        .section(
            filters
                .row(
                    Row::new(tr!("intensity")).control(
                        Slider::new(tr!("intensity"), intensity)
                            .range(COLOR_FILTER_INTENSITY)
                            .continuous(false)
                            .disabled(!*filtered.read()),
                    ),
                )
                .row(Row::page(tr!("displays"), "displays").detail(tr!("saturation-elsewhere"))),
        );
    Pane::new(DISPLAY_PAGE, tr!("display"), Symbol::Display, BLUE, form)
}

fn text_size_page(appearance: &AppearanceConfig) -> Pane {
    let chosen = TEXT_SIZES
        .iter()
        .position(|size| *size == appearance.text_size)
        .unwrap_or_default();
    let step = use_synced(chosen as f32, |step: f32| {
        keep("appearance", "text_size", TEXT_SIZES[step as usize])
    });
    let form = Form::new().section(
        Section::new().row(
            Row::new(tr!("text-size-preferred"))
                .control(
                    Slider::stepped(tr!("text-size-preferred"), TEXT_SIZES.len(), step)
                        .labels(&[tr!("text-size-default"), tr!("text-size-largest")]),
                )
                .stacked(),
        ),
    );
    Pane::new(
        TEXT_SIZE_PAGE,
        tr!("text-size"),
        Symbol::Display,
        BLUE,
        form,
    )
}

fn motion_page(appearance: &AppearanceConfig) -> Pane {
    let reduced = use_synced(
        appearance.reduced_motion,
        kept("appearance", "reduced_motion"),
    );
    let steady_cursor = use_synced(
        appearance.prefer_non_blinking_cursor,
        kept("appearance", "prefer_non_blinking_cursor"),
    );
    let form = Form::new().section(
        Section::new()
            .row(toggle(tr!("reduce-motion"), reduced))
            .row(toggle(tr!("prefer-non-blinking-cursor"), steady_cursor)),
    );
    Pane::new(MOTION_PAGE, tr!("motion"), Symbol::PlayCircle, BLUE, form)
}

fn keyboard_page(accessibility: &Accessibility) -> Pane {
    let sticky = use_synced(
        accessibility.sticky_keys,
        kept("accessibility", "sticky-keys"),
    );
    let by_shift = use_synced(
        accessibility.sticky_keys_shortcut,
        kept("accessibility", "sticky-keys-shortcut"),
    );
    let displayed = use_synced(
        accessibility.sticky_keys_display,
        kept("accessibility", "sticky-keys-display"),
    );
    let slow = use_synced(accessibility.slow_keys, kept("accessibility", "slow-keys"));
    let delay = use_synced(
        accessibility.slow_keys_delay,
        kept("accessibility", "slow-keys-delay"),
    );
    let form = Form::new()
        .section(
            Section::new()
                .row(toggle(tr!("sticky-keys"), sticky).detail(tr!("sticky-keys-detail")))
                .row(toggle(tr!("sticky-keys-shortcut"), by_shift))
                .row(toggle(tr!("sticky-keys-display"), displayed)),
        )
        .section(
            Section::new()
                .row(toggle(tr!("slow-keys"), slow).detail(tr!("slow-keys-detail")))
                .row(
                    Row::new(tr!("acceptance-delay")).control(
                        Slider::new(tr!("acceptance-delay"), delay)
                            .range(SLOW_KEYS_DELAY)
                            .labels(&[tr!("delay-short"), tr!("delay-long")])
                            .continuous(false),
                    ),
                ),
        );
    Pane::new(KEYBOARD_PAGE, tr!("keyboard"), Symbol::Keyboard, BLUE, form)
}

fn pointer_page(accessibility: &Accessibility) -> Pane {
    let on = use_synced(
        accessibility.mouse_keys,
        kept("accessibility", "mouse-keys"),
    );
    let by_option = use_synced(
        accessibility.mouse_keys_shortcut,
        kept("accessibility", "mouse-keys-shortcut"),
    );
    let delay = use_synced(
        accessibility.mouse_keys_delay,
        kept("accessibility", "mouse-keys-delay"),
    );
    let speed = use_synced(
        accessibility.mouse_keys_speed,
        kept("accessibility", "mouse-keys-speed"),
    );
    let form = Form::new().section(
        Section::new()
            .row(toggle(tr!("mouse-keys"), on).detail(tr!("mouse-keys-detail")))
            .row(toggle(tr!("mouse-keys-shortcut"), by_option))
            .row(
                Row::new(tr!("initial-delay")).control(
                    Slider::new(tr!("initial-delay"), delay)
                        .range(MOUSE_KEYS_DELAY)
                        .labels(&[tr!("delay-short"), tr!("delay-long")])
                        .continuous(false),
                ),
            )
            .row(
                Row::new(tr!("maximum-speed")).control(
                    Slider::new(tr!("maximum-speed"), speed)
                        .range(MOUSE_KEYS_SPEED)
                        .labels(&[tr!("speed-slow"), tr!("speed-fast")])
                        .continuous(false),
                ),
            ),
    );
    Pane::new(
        POINTER_PAGE,
        tr!("pointer-control"),
        Symbol::ComputerMouseFill,
        BLUE,
        form,
    )
}

#[derive(PartialEq)]
struct FeatureChoice {
    feature: AccessibilityFeature,
    title: String,
    chosen: bool,
}

impl Component for FeatureChoice {
    fn render(&self) -> impl IntoElement {
        let feature = self.feature;
        let chosen = use_synced(self.chosen, move |chosen| {
            let before = Accessibility::load().shortcut_features;
            let features: Vec<_> = AccessibilityFeature::ALL
                .into_iter()
                .filter(|other| match *other == feature {
                    true => chosen,
                    false => before.contains(other),
                })
                .map(AccessibilityFeature::key)
                .collect();
            keep("accessibility", "shortcut-features", features)
        });
        Switch::new(self.title.clone(), chosen).size(ControlSize::Mini)
    }
}

fn shortcut_page(accessibility: &Accessibility, keyboard: &Keyboard) -> Pane {
    let keys = keyboard
        .keys_of(Action::AccessibilityShortcuts)
        .map(format_shortcut);
    let features = AccessibilityFeature::ALL.into_iter().fold(
        Section::titled(tr!("accessibility-shortcut-features")),
        |section, feature| {
            let title = LOADER.get(feature.key());
            section.row(Row::new(title.clone()).control(FeatureChoice {
                feature,
                title,
                chosen: accessibility.shortcut_features.contains(&feature),
            }))
        },
    );
    let form = Form::new().section(match keys {
        Some(keys) => features.footer(tr!("accessibility-shortcut-detail", keys = keys)),
        None => features,
    });
    Pane::new(
        SHORTCUT_PAGE,
        tr!("accessibility-shortcut-title"),
        Symbol::Accessibility,
        BLUE,
        form,
    )
}
