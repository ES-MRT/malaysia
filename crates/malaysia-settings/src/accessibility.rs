use bk::app::use_watched;
use bk::color_picker::ColorPicker;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::{Rgba, TEXT_SIZES};
use malaysia_config::{
    Accessibility, AppearanceConfig, COLOR_FILTER_INTENSITY, ColorFilter, DISPLAY_CONTRAST,
    POINTER_SIZE, StoredValue, domain_path, load_appearance,
};

use crate::controls::BLUE;
use crate::localize::tr;

const DISPLAY_PAGE: &str = "accessibility-display";
const MOTION_PAGE: &str = "accessibility-motion";
const TEXT_SIZE_PAGE: &str = "accessibility-text-size";

pub fn pane() -> Pane {
    let stored = use_watched(
        || vec![domain_path("accessibility"), domain_path("appearance")],
        || (Accessibility::load(), load_appearance()),
    );
    let (accessibility, appearance) = stored.read().clone();
    let form = Form::new().section(
        Section::titled(tr!("vision"))
            .row(Row::page(tr!("display"), DISPLAY_PAGE).symbol(Symbol::Display, BLUE))
            .row(Row::page(tr!("motion"), MOTION_PAGE).symbol(Symbol::PlayCircle, BLUE)),
    );
    Pane::new(
        "accessibility",
        tr!("accessibility"),
        Symbol::Accessibility,
        BLUE,
        form,
    )
    .page(display_page(&accessibility, &appearance).page(text_size_page(&appearance)))
    .page(motion_page(&appearance))
}

pub fn use_setting<T: Copy + PartialEq + 'static>(
    stored: T,
    save: impl Fn(T) + 'static,
) -> State<T> {
    let mut last = use_state(|| stored);
    let mut shown = use_state(|| stored);
    if *last.peek() != stored {
        last.set(stored);
        shown.set(stored);
    }
    use_side_effect(move || {
        let wanted = *shown.read();
        if wanted != *last.peek() {
            last.set(wanted);
            save(wanted);
        }
    });
    shown
}

fn keep(domain: &str, key: &str, value: impl Into<StoredValue>) {
    if let Err(error) = malaysia_config::store(domain, key, value) {
        eprintln!("{key} was not saved: {error}");
    }
}

fn kept<T: Into<StoredValue>>(domain: &'static str, key: &'static str) -> impl Fn(T) {
    move |value| keep(domain, key, value)
}

fn shifts_hue(filter: ColorFilter) -> bool {
    filter != ColorFilter::Grayscale
}

fn toggle(title: &'static str, on: State<bool>) -> Row {
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

fn display_page(accessibility: &Accessibility, appearance: &AppearanceConfig) -> Pane {
    let contrast = use_setting(appearance.contrast, kept("appearance", "contrast"));
    let transparency = use_setting(
        appearance.reduce_transparency,
        kept("appearance", "reduce_transparency"),
    );
    let without_color = use_setting(
        appearance.differentiate_without_color,
        kept("appearance", "differentiate_without_color"),
    );
    let button_shapes = use_setting(appearance.show_borders, kept("appearance", "show_borders"));
    let inverted = use_setting(accessibility.invert_colors, |on| {
        keep("accessibility", "invert-colors", on);
        let accessibility = Accessibility::load();
        if on && accessibility.color_filters && shifts_hue(accessibility.color_filter) {
            keep("accessibility", "color-filters", false);
        }
    });
    let display_contrast = use_setting(
        accessibility.display_contrast,
        kept("accessibility", "display-contrast"),
    );
    let shake = use_setting(
        accessibility.shake_to_locate,
        kept("accessibility", "shake-to-locate"),
    );
    let pointer_size = use_setting(
        accessibility.pointer_size,
        kept("accessibility", "pointer-size"),
    );
    let filtered = use_setting(accessibility.color_filters, |on| {
        keep("accessibility", "color-filters", on);
        if on && shifts_hue(Accessibility::load().color_filter) {
            keep("accessibility", "invert-colors", false);
        }
    });
    let chosen_filter = ColorFilter::ALL
        .iter()
        .position(|filter| *filter == accessibility.color_filter)
        .unwrap_or_default();
    let filter = use_setting(chosen_filter, |index: usize| {
        keep(
            "accessibility",
            "color-filter",
            ColorFilter::ALL[index].key(),
        );
        if Accessibility::load().color_filters && shifts_hue(ColorFilter::ALL[index]) {
            keep("accessibility", "invert-colors", false);
        }
    });
    let [r, g, b] = accessibility.color_tint;
    let tint = use_setting(Rgba { r, g, b, a: 1.0 }, |tint: Rgba| {
        keep("accessibility", "color-tint", vec![tint.r, tint.g, tint.b]);
    });
    let intensity = use_setting(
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
                    Row::new(tr!("display-contrast")).control(
                        Slider::new(tr!("display-contrast"), display_contrast)
                            .range(DISPLAY_CONTRAST)
                            .labels(&[tr!("contrast-normal"), tr!("contrast-maximum")])
                            .continuous(false),
                    ),
                ),
        )
        .section(Section::titled(tr!("text")).row(Row::page(tr!("text-size"), TEXT_SIZE_PAGE)))
        .section(
            Section::titled(tr!("pointer"))
                .row(toggle(tr!("shake-to-locate"), shake))
                .row(
                    Row::new(tr!("pointer-size")).control(
                        Slider::new(tr!("pointer-size"), pointer_size)
                            .range(POINTER_SIZE)
                            .labels(&[tr!("pointer-size-normal"), tr!("pointer-size-large")])
                            .continuous(false),
                    ),
                ),
        )
        .section(
            filters.row(
                Row::new(tr!("intensity")).control(
                    Slider::new(tr!("intensity"), intensity)
                        .range(COLOR_FILTER_INTENSITY)
                        .continuous(false)
                        .disabled(!*filtered.read()),
                ),
            ),
        );
    Pane::new(DISPLAY_PAGE, tr!("display"), Symbol::Display, BLUE, form)
}

fn text_size_page(appearance: &AppearanceConfig) -> Pane {
    let chosen = TEXT_SIZES
        .iter()
        .position(|size| *size == appearance.text_size)
        .unwrap_or_default();
    let step = use_setting(chosen as f32, |step: f32| {
        keep("appearance", "text_size", TEXT_SIZES[step as usize]);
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
    let reduced = use_setting(
        appearance.reduced_motion,
        kept("appearance", "reduced_motion"),
    );
    let steady_cursor = use_setting(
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
