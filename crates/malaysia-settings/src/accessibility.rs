use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{Accessibility, ColorFilter, DISPLAY_CONTRAST, StoredValue};

use crate::controls::BLUE;
use crate::localize::tr;

const DISPLAY_PAGE: &str = "accessibility-display";

pub fn pane() -> Pane {
    let form = Form::new().section(
        Section::titled(tr!("vision"))
            .row(Row::page(tr!("display"), DISPLAY_PAGE).symbol(Symbol::Display, BLUE)),
    );
    Pane::new(
        "accessibility",
        tr!("accessibility"),
        Symbol::Accessibility,
        BLUE,
        form,
    )
    .page(display_page())
}

fn display_page() -> Pane {
    let settings = Accessibility::load();
    let chosen_filter = ColorFilter::ALL
        .iter()
        .position(|filter| *filter == settings.color_filter)
        .unwrap_or_default();
    let inverted = use_state(|| settings.invert_colors);
    let contrast = use_state(|| settings.display_contrast);
    let filtered = use_state(|| settings.color_filters);
    let filter = use_state(|| chosen_filter);
    let intensity = use_state(|| settings.color_filter_intensity);
    let mut saved = use_state(|| {
        (
            settings.invert_colors,
            settings.display_contrast,
            settings.color_filters,
            chosen_filter,
            settings.color_filter_intensity,
        )
    });
    use_side_effect(move || {
        let wanted = (
            *inverted.read(),
            *contrast.read(),
            *filtered.read(),
            *filter.read(),
            *intensity.read(),
        );
        let before = *saved.peek();
        if wanted == before {
            return;
        }
        saved.set(wanted);
        let changes: [Option<(&str, StoredValue)>; 5] = [
            (wanted.0 != before.0).then(|| ("invert-colors", wanted.0.into())),
            (wanted.1 != before.1).then(|| ("display-contrast", wanted.1.into())),
            (wanted.2 != before.2).then(|| ("color-filters", wanted.2.into())),
            (wanted.3 != before.3)
                .then(|| ("color-filter", ColorFilter::ALL[wanted.3].key().into())),
            (wanted.4 != before.4).then(|| ("color-filter-intensity", wanted.4.into())),
        ];
        for (key, value) in changes.into_iter().flatten() {
            if let Err(error) = Accessibility::store(key, value) {
                eprintln!("{key} was not saved: {error}");
            }
        }
    });
    let switch = |label: &'static str, on: State<bool>| {
        Row::new(label).control(Switch::new(label, on).size(ControlSize::Mini))
    };
    let filter_types = [
        tr!("grayscale"),
        tr!("red-green-filter"),
        tr!("green-red-filter"),
        tr!("blue-yellow-filter"),
    ];
    let form = Form::new()
        .section(
            Section::titled(tr!("display"))
                .row(switch(tr!("invert-colors"), inverted))
                .row(
                    Row::new(tr!("display-contrast")).control(
                        Slider::new(tr!("display-contrast"), contrast)
                            .range(DISPLAY_CONTRAST)
                            .labels(&[tr!("contrast-normal"), tr!("contrast-maximum")])
                            .continuous(false),
                    ),
                ),
        )
        .section(
            Section::titled(tr!("color-filters-section"))
                .row(switch(tr!("color-filters"), filtered))
                .row(
                    Row::new(tr!("filter-type")).control(filter_types.into_iter().fold(
                        PopUpButton::new(tr!("filter-type"), filter),
                        PopUpButton::item,
                    )),
                )
                .row(
                    Row::new(tr!("intensity")).control(
                        Slider::new(tr!("intensity"), intensity)
                            .continuous(false)
                            .disabled(!*filtered.read()),
                    ),
                ),
        );
    Pane::new(DISPLAY_PAGE, tr!("display"), Symbol::Display, BLUE, form)
}
