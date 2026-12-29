use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::patterns::settings::Pane;
use bk::platform::Timers;
use bk::prelude::*;
use bk::views::feedback::Alert;
use config::{
    Accessibility, ColorRange, Displays, Hdr, ImageFit, Layout, OWN_COLOR_PROFILE, Offer,
    RefreshRate, SATURATION, SDR_BRIGHTNESS, SRGB_COLOR_PROFILE, TEMPERATURE,
    color_profile_choices, domain_path, import_color_profile, offers,
};
use ctdesign::{SETTINGS, TABLE};
use services::backlight::{self, Backlight};
use services::computer;

use crate::accessibility::DisplayContrast;
use crate::arrange::{Arrangement, Screen, current_layout, hint, main_at_origin, turned};
use crate::controls::{
    BLUE, between_symbols, done_sheet, saved, unavailable, use_synced, with_percent,
};
use crate::localize::tr;
use crate::monitor::{Kind, Picture};
use crate::night_shift::NightShiftSheet;

const MILLIHERTZ: u32 = 1000;
const THUMBNAILS: usize = 5;
const VIRTUAL: &str = "Virtual";
const NESTED: &str = "winit";
const ROTATIONS: [u16; 4] = [0, 90, 180, 270];
const BRIGHTNESS_TICK: Duration = Duration::from_secs(1);
const OFFERS_TICK: Duration = Duration::from_millis(250);
const KEEP_SECONDS: u32 = 15;
const TEMPERATURE_MIDDLE: f32 = 0.05;

pub fn pane(
    offered: &BTreeMap<String, Offer>,
    screens: Vec<Screen>,
    selected: State<Option<String>>,
) -> Pane {
    let stored = use_watched(|| vec![domain_path("displays")], Displays::load);
    let stored = stored.read().clone();
    let contrast = use_watched(
        || vec![domain_path("accessibility")],
        || Accessibility::load().display_contrast,
    );
    let contrast = *contrast.read();
    let show_all = use_state(|| false);
    let chosen = selected
        .read()
        .clone()
        .and_then(|identity| offered.iter().find(|(_, offer)| offer.identity == identity))
        .or_else(|| offered.iter().find(|(_, offer)| offer.main))
        .or_else(|| offered.iter().next());
    let form = match chosen {
        None => unavailable(tr!("displays-unavailable")),
        Some((display, offer)) => display_form(
            &stored,
            offered,
            (display, offer),
            screens,
            selected,
            show_all,
            contrast,
        ),
    };
    [
        tr!("resolutions-as-list"),
        tr!("color-range"),
        tr!("color-depth"),
        tr!("saturation"),
        tr!("contrast"),
        tr!("sdr-brightness"),
        tr!("hdr"),
        tr!("temperature"),
        tr!("image-fit"),
        tr!("signal"),
    ]
    .into_iter()
    .fold(
        Pane::new("displays", tr!("displays"), Symbol::SunMaxFill, BLUE, form),
        Pane::topic,
    )
}

pub fn use_offers() -> BTreeMap<String, Offer> {
    let offered = use_state(offers);
    let ticks = use_hook(|| {
        Timers::get().every(OFFERS_TICK, move || {
            let mut offered = offered;
            offered.set_if_modified(offers());
        })
    });
    use_drop(move || ticks.invalidate());
    offered.read().clone()
}

fn display_form(
    stored: &Displays,
    offered: &BTreeMap<String, Offer>,
    (display, offer): (&String, &Offer),
    screens: Vec<Screen>,
    selected: State<Option<String>>,
    show_all: State<bool>,
    contrast: f32,
) -> Form {
    let (_, layout) = current_layout();
    let choices = choices(offer);
    let chosen = stored
        .refresh_of(&offer.identity, display)
        .and_then(|rate| choices.iter().position(|(known, _)| *known == rate))
        .unwrap_or_default();
    let scale = stored
        .scale_of(&offer.identity, display)
        .unwrap_or(offer.automatic_scale);
    let scales: Vec<f64> = offer.scales.iter().rev().copied().collect();
    let size = stored
        .mode_of(&offer.identity, display)
        .unwrap_or((offer.width, offer.height));
    let others: Vec<(String, String)> = offered
        .iter()
        .filter(|(_, other)| other.identity != offer.identity)
        .map(|(name, other)| (other.identity.clone(), display_name(offered, name)))
        .collect();
    let used = match layout.mirror.get(&offer.identity) {
        Some(source) => {
            2 + others
                .iter()
                .position(|(identity, _)| identity == source)
                .unwrap_or_default()
        }
        None if offer.main => 0,
        None => 1,
    };
    let arranged = screens.clone();
    let source = layout.mirror.get(&offer.identity);
    let stage = Arrangement {
        screens,
        chosen: Some(source.unwrap_or(&offer.identity).clone()),
        choose: Callback::new(move |wanted: Option<String>| {
            if wanted.is_some() {
                let mut selected = selected;
                selected.set_if_modified(wanted);
            }
        }),
        hint: hint(tr!("arrange-help")).into_element(),
        carried: None,
    };
    let form = Form::new().pinned(Section::new().header(stage));
    let choice = (!layout.mirror.is_empty()).then(|| {
        Row::new(tr!("display")).control(DisplayChoice {
            displays: offered
                .iter()
                .map(|(name, offer)| (offer.identity.clone(), display_name(offered, name)))
                .collect(),
            chosen: offered.keys().position(|name| name == display),
            selected,
        })
    });
    let form = match others.is_empty() {
        true => form,
        false => form.section(choice.into_iter().fold(Section::new(), Section::row).row(
            Row::new(tr!("use-as")).control(UseAs {
                display: offer.identity.clone(),
                others,
                chosen: used,
            }),
        )),
    };
    let form = form.section(
        Section::new()
            .illustration(Resolution {
                listed: stored.resolutions_as_list || offer.automatic_scale <= 1.0,
                display: offer.identity.clone(),
                labels: scale_labels(offer, &scales),
                list_labels: list_labels(offer, &scales),
                captions: scale_captions(offer, &scales),
                chosen: closest_position(&scales, scale),
                automatic: closest_position(&scales, offer.automatic_scale),
                aspect: offer.width as f32 / offer.height.max(1) as f32,
                scales,
                sizes: offer.sizes.clone(),
                size: offer
                    .sizes
                    .iter()
                    .position(|known| *known == size)
                    .unwrap_or_default(),
                show_all,
            })
            .row(
                Row::new(tr!("show-all-resolutions"))
                    .detail(tr!("scaled-resolution-note"))
                    .control(
                        Switch::new(tr!("show-all-resolutions"), show_all).size(ControlSize::Mini),
                    ),
            ),
    );
    let form = match backlight::of_connector(display) {
        Some(backlight) => form.section(Section::new().row(Row::new(tr!("brightness")).control(
            Brightness {
                display: display.clone(),
                backlight,
            },
        ))),
        None => form,
    };
    let varies = choices
        .get(chosen)
        .is_some_and(|(rate, _)| *rate == RefreshRate::Variable);
    let hdr = match offer.hdr {
        true => stored.hdr_of(&offer.identity, display),
        false => Hdr::Off,
    };
    let form = form
        .section(
            Section::new().row(
                Row::new(tr!("color-profile")).control(
                    ColorProfileChoice {
                        display: offer.identity.clone(),
                        own: offer.own_color_profile.clone(),
                        chosen: stored
                            .color_profile_of(&offer.identity, display)
                            .unwrap_or_else(|| SRGB_COLOR_PROFILE.to_owned()),
                    }
                    .disabled(hdr == Hdr::On),
                ),
            ),
        )
        .section(
            Section::new().row(Row::new(tr!("refresh-rate")).control(RefreshChoice {
                display: offer.identity.clone(),
                choices,
                chosen,
            })),
        )
        .section(
            Section::new().row(
                Row::new(tr!("rotation")).control(RotationChoice {
                    display: offer.identity.clone(),
                    screens: arranged,
                    chosen: ROTATIONS
                        .iter()
                        .position(|degrees| {
                            Some(*degrees) == stored.rotation_of(&offer.identity, display)
                        })
                        .unwrap_or_default(),
                }),
            ),
        );
    let form =
        match offer.hdr {
            true => form.section(
                Section::new().row(Row::new(tr!("hdr")).detail(tr!("hdr-note")).control(
                    HdrChoice {
                        display: offer.identity.clone(),
                        chosen: hdr,
                    },
                )),
            ),
            false => form,
        }
        .section(
            Section::new().row(
                Row::new(tr!("temperature"))
                    .detail(tr!("temperature-note"))
                    .control(Temperature {
                        display: offer.identity.clone(),
                        temperature: stored.temperature_of(&offer.identity, display),
                    }),
            ),
        );
    match offer.image_fits.len() > 1 {
        true => form.section(
            Section::new().row(
                Row::new(tr!("image-fit"))
                    .detail(tr!("image-fit-note"))
                    .control(ImageFitChoice {
                        display: offer.identity.clone(),
                        fits: offer.image_fits.clone(),
                        chosen: stored.image_fit_of(&offer.identity, display),
                    }),
            ),
        ),
        false => form,
    }
    .section(
        Section::new()
            .row(Row::value(tr!("signal"), signal(offer, varies)).detail(tr!("signal-note"))),
    )
    .section(Section::new().header(MoreSettings {
        color: advanced_color(stored, (display, offer), hdr, contrast),
    }))
}

fn advanced_color(
    stored: &Displays,
    (display, offer): (&String, &Offer),
    hdr: Hdr,
    contrast: f32,
) -> Section {
    let mut section = Section::new();
    if offer.color_range {
        let range = stored.color_range_of(&offer.identity, display);
        section = section.row(
            Row::new(tr!("color-range"))
                .detail(tr!("color-range-note"))
                .control(ColorRangeChoice {
                    display: offer.identity.clone(),
                    chosen: range,
                }),
        );
    }
    if offer.color_depths.len() > 1 && hdr != Hdr::On {
        section = section.row(Row::new(tr!("color-depth")).control(ColorDepthChoice {
            display: offer.identity.clone(),
            depths: offer.color_depths.clone(),
            chosen: stored.color_depth_of(&offer.identity, display),
        }));
    }
    section = section
        .row(
            Row::new(tr!("saturation"))
                .detail(tr!("saturation-note"))
                .control(Saturation {
                    display: offer.identity.clone(),
                    saturation: stored.saturation_of(&offer.identity, display),
                }),
        )
        .row(
            Row::new(tr!("contrast"))
                .detail(tr!("contrast-note"))
                .control(DisplayContrast(contrast)),
        );
    match hdr != Hdr::Off {
        true => section.row(
            Row::new(tr!("sdr-brightness"))
                .detail(tr!("sdr-brightness-note"))
                .control(SdrBrightness {
                    display: offer.identity.clone(),
                    nits: stored.sdr_brightness_of(&offer.identity, display),
                }),
        ),
        false => section,
    }
}

fn kind(connector: &str, offer: &Offer) -> Kind {
    match backlight::built_in(connector) {
        true if computer::all_in_one() => Kind::AllInOne,
        true => Kind::Laptop,
        false if offer.television => Kind::Television,
        false if connector.starts_with(VIRTUAL) || connector == NESTED => Kind::Virtual,
        false => Kind::Monitor,
    }
}

pub fn display_name(offered: &BTreeMap<String, Offer>, connector: &str) -> String {
    let own = |connector: &str, offer: &Offer| match kind(connector, offer) {
        Kind::Laptop | Kind::AllInOne => tr!("built-in-display").to_owned(),
        _ if !offer.name.is_empty() => offer.name.clone(),
        Kind::Virtual => tr!("virtual-display").to_owned(),
        _ => connector.to_owned(),
    };
    let Some(offer) = offered.get(connector) else {
        return connector.to_owned();
    };
    let name = own(connector, offer);
    let shared = offered
        .iter()
        .any(|(other, offer)| other != connector && own(other, offer) == name);
    match shared {
        true => format!("{name} ({connector})"),
        false => name,
    }
}

pub fn screens(
    offered: &BTreeMap<String, Offer>,
    pictures: &BTreeMap<String, Picture>,
) -> Vec<Screen> {
    let stored = Displays::load();
    let mirror = current_layout().1.mirror;
    let mut screens: Vec<Screen> = offered
        .iter()
        .filter(|(_, offer)| !mirror.contains_key(&offer.identity))
        .map(|(display, offer)| {
            let scale = stored
                .scale_of(&offer.identity, display)
                .unwrap_or(offer.automatic_scale);
            let logical = |length: i32| (f64::from(length) / scale).round() as i32;
            let turn = i32::from(offer.rotation);
            let (width, height) = match turn {
                90 | 270 => (offer.height, offer.width),
                _ => (offer.width, offer.height),
            };
            let mirrors = offered
                .iter()
                .filter(|(_, other)| mirror.get(&other.identity) == Some(&offer.identity))
                .map(|(name, _)| display_name(offered, name));
            Screen {
                label: std::iter::once(display_name(offered, display))
                    .chain(mirrors)
                    .collect::<Vec<_>>()
                    .join(" + "),
                identity: offer.identity.clone(),
                size: (logical(width), logical(height)),
                turn,
                at: offer.at,
                main: offer.main,
                kind: kind(display, offer),
                picture: pictures.get(&offer.identity).cloned(),
            }
        })
        .collect();
    screens.sort_by_key(|screen| screen.at);
    screens
}

fn choices(offer: &Offer) -> Vec<(RefreshRate, String)> {
    let fastest = offer
        .rates
        .first()
        .map_or(0, |rate| rate.div_ceil(MILLIHERTZ));
    let variable = offer.variable.then(|| {
        let label = match offer.variable_minimum {
            Some(minimum) => tr!(
                "refresh-variable-range",
                minimum = minimum,
                maximum = fastest
            ),
            None => tr!("refresh-variable").to_owned(),
        };
        [
            (RefreshRate::Variable, label),
            (
                RefreshRate::VariableFullScreen,
                tr!("refresh-variable-full-screen").to_owned(),
            ),
        ]
    });
    variable
        .into_iter()
        .flatten()
        .chain(offer.rates.iter().map(|rate| {
            (
                RefreshRate::Millihertz(*rate),
                tr!("refresh-hertz", rate = hertz(*rate)),
            )
        }))
        .collect()
}

fn closest_position(scales: &[f64], scale: f64) -> usize {
    (0..scales.len())
        .min_by(|&a, &b| {
            (scales[a] - scale)
                .abs()
                .total_cmp(&(scales[b] - scale).abs())
        })
        .unwrap_or_default()
}

fn scale_labels(offer: &Offer, scales: &[f64]) -> Vec<String> {
    let last = scales.len().saturating_sub(1);
    scales
        .iter()
        .enumerate()
        .map(|(position, &scale)| {
            let width = (f64::from(offer.width) / scale).round() as i64;
            let height = (f64::from(offer.height) / scale).round() as i64;
            let size = tr!("scale-looks-like", width = width, height = height);
            let size = match position {
                0 if last > 0 => tr!("scale-larger-text", size = size),
                position if position == last && last > 0 => tr!("scale-more-space", size = size),
                _ => size,
            };
            match scale == offer.automatic_scale {
                true => tr!("scale-default", size = size),
                false => size,
            }
        })
        .collect()
}

fn list_labels(offer: &Offer, scales: &[f64]) -> Vec<String> {
    scales
        .iter()
        .map(|&scale| {
            let width = (f64::from(offer.width) / scale).round() as i64;
            let height = (f64::from(offer.height) / scale).round() as i64;
            let size = tr!("display-mode-size", width = width, height = height);
            match scale == offer.automatic_scale {
                true => tr!("scale-default", size = size),
                false => size,
            }
        })
        .collect()
}

fn hertz(millihertz: u32) -> String {
    format!("{:.2}", f64::from(millihertz) / f64::from(MILLIHERTZ))
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn signal(offer: &Offer, varies: bool) -> String {
    let rate = tr!("refresh-hertz", rate = hertz(offer.refresh));
    let rate = match varies {
        true => tr!("signal-up-to", rate = rate),
        false => rate,
    };
    let bits = offer.bits.map(|bits| tr!("signal-bits", bits = bits));
    let range = match offer.range {
        ColorRange::Automatic => None,
        ColorRange::Full => Some(tr!("signal-full-range").to_owned()),
        ColorRange::Limited => Some(tr!("signal-limited-range").to_owned()),
    };
    let told: Vec<String> = [Some(rate), bits, range].into_iter().flatten().collect();
    told.join(", ")
}

fn scale_captions(offer: &Offer, scales: &[f64]) -> Vec<String> {
    let last = scales.len().saturating_sub(1);
    (0..scales.len())
        .map(|position| match position {
            _ if scales[position] == offer.automatic_scale => {
                tr!("scale-caption-default").to_owned()
            }
            0 if last > 0 => tr!("scale-caption-larger-text").to_owned(),
            position if position == last && last > 0 => tr!("scale-caption-more-space").to_owned(),
            _ => String::new(),
        })
        .collect()
}

fn thumbnail_positions(count: usize, automatic: usize) -> Vec<usize> {
    if count <= THUMBNAILS {
        return (0..count).collect();
    }
    let mut positions: Vec<usize> = (0..THUMBNAILS)
        .map(|step| step * (count - 1) / (THUMBNAILS - 1))
        .collect();
    let nearest = (0..THUMBNAILS)
        .min_by_key(|&step| positions[step].abs_diff(automatic))
        .unwrap_or_default();
    positions[nearest] = automatic;
    positions
}

fn used_as(mut layout: Layout, display: &str, main: bool, source: Option<String>) -> Layout {
    layout.mirror.remove(display);
    if main {
        layout.main = Some(display.to_owned());
    }
    let Some(source) = source else {
        layout.mirror.retain(|_, mirrored| mirrored != display);
        return layout;
    };
    let source = match layout.mirror.get(&source) {
        Some(further) if further != display => further.clone(),
        _ => source,
    };
    layout.mirror.remove(&source);
    for target in layout.mirror.values_mut() {
        if target == display {
            *target = source.clone();
        }
    }
    if layout.main.as_deref() == Some(display) {
        layout.main = Some(source.clone());
    }
    layout.mirror.insert(display.to_owned(), source);
    layout
}

fn tried(trial: Option<usize>, before: usize, chosen: usize) -> Option<usize> {
    let previous = trial.unwrap_or(before);
    (previous != chosen).then_some(previous)
}

fn tick(seconds_left: u32) -> (u32, bool) {
    (seconds_left.saturating_sub(1), seconds_left == 1)
}

fn use_trial(
    current: usize,
    store: impl Fn(usize) -> std::io::Result<()> + 'static,
) -> (State<usize>, Trial) {
    let trial = use_state(|| None::<usize>);
    let stored = use_hook(|| Rc::new(Cell::new(current)));
    let given = use_hook(|| Rc::new(Cell::new(current)));
    if given.replace(current) != current {
        stored.set(current);
    }
    let store = Rc::new(store);
    let unanswered = use_hook(|| Rc::new(RefCell::new(None)));
    unanswered.replace((*trial.read()).map(|previous| (store.clone(), previous)));
    use_drop(move || {
        if let Some((store, previous)) = unanswered.take() {
            let _ = store(previous);
        }
    });
    let selection = use_synced(current, move |chosen| {
        store(chosen)?;
        let mut trial = trial;
        let previous = tried(*trial.peek(), stored.replace(chosen), chosen);
        trial.set(previous);
        Ok(())
    });
    (
        selection,
        Trial {
            selection,
            previous: trial,
        },
    )
}

#[derive(PartialEq)]
struct Trial {
    selection: State<usize>,
    previous: State<Option<usize>>,
}

impl Component for Trial {
    fn render(&self) -> impl IntoElement {
        let (selection, trial) = (self.selection, self.previous);
        let previous = *trial.read();
        rect().maybe_child(previous.map(|previous| KeepAlert {
            selection,
            trial,
            previous,
        }))
    }
}

#[derive(PartialEq)]
struct KeepAlert {
    selection: State<usize>,
    trial: State<Option<usize>>,
    previous: usize,
}

impl Component for KeepAlert {
    fn render(&self) -> impl IntoElement {
        let (mut selection, mut trial, previous) = (self.selection, self.trial, self.previous);
        let seconds_left = use_state(|| KEEP_SECONDS);
        let ticks = use_hook(|| {
            Timers::get().every(Duration::from_secs(1), move || {
                let mut seconds_left = seconds_left;
                let (next, due) = tick(*seconds_left.peek());
                seconds_left.set(next);
                if due {
                    let mut selection = selection;
                    selection.set(previous);
                }
            })
        });
        use_drop(move || ticks.invalidate());
        let seconds: u32 = *seconds_left.read();
        Alert::new(
            tr!("display-keep-question"),
            tr!("display-keep-countdown", seconds = seconds),
        )
        .no_default_button()
        .confirm(tr!("display-keep"), move |_| trial.set(None))
        .cancel(tr!("display-revert"), move |_| selection.set(previous))
    }
}

#[derive(PartialEq)]
struct DisplayChoice {
    displays: Vec<(String, String)>,
    chosen: Option<usize>,
    selected: State<Option<String>>,
}

impl Component for DisplayChoice {
    fn render(&self) -> impl IntoElement {
        let identities: Vec<String> = self
            .displays
            .iter()
            .map(|(identity, _)| identity.clone())
            .collect();
        let selected = self.selected;
        let selection = use_synced(self.chosen.unwrap_or_default(), move |chosen| {
            let mut selected = selected;
            selected.set(identities.get(chosen).cloned());
            Ok(())
        });
        self.displays.iter().fold(
            PopUpButton::new(tr!("display"), selection),
            |popup, (_, name)| popup.item(name.clone()),
        )
    }
}

#[derive(PartialEq)]
struct UseAs {
    display: String,
    others: Vec<(String, String)>,
    chosen: usize,
}

impl Component for UseAs {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let others: Vec<String> = self
            .others
            .iter()
            .map(|(identity, _)| identity.clone())
            .collect();
        let selection = use_synced(self.chosen, move |chosen| {
            let (setup, layout) = current_layout();
            let source = chosen.checked_sub(2).map(|other| others[other].clone());
            let layout = used_as(layout, &display, chosen == 0, source);
            saved("the display's use", Displays::store_layout(&setup, &layout))
        });
        self.others.iter().fold(
            PopUpButton::new(tr!("use-as"), selection)
                .item(tr!("use-as-main"))
                .item(tr!("use-as-extended")),
            |popup, (_, name)| popup.item(tr!("use-as-mirror", display = name.clone())),
        )
    }
}

#[derive(PartialEq)]
struct Brightness {
    display: String,
    backlight: Backlight,
}

impl Component for Brightness {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let now = use_state(|| self.backlight.clone());
        let ticks = use_hook(|| {
            let display = self.display.clone();
            Timers::get().every(BRIGHTNESS_TICK, move || {
                let mut now = now;
                if let Some(backlight) = backlight::of_connector(&display) {
                    now.set_if_modified(backlight);
                }
            })
        });
        use_drop(move || ticks.invalidate());
        let Backlight {
            subsystem,
            name,
            max,
            level,
        } = now.read().clone();
        let level = use_synced(level as f32 / max as f32, move |wanted: f32| {
            let level = (wanted * max as f32).round() as u32;
            backlight::set(subsystem, name.clone(), level);
            Ok(())
        });
        between_symbols(
            Symbol::SunMaxFill,
            Slider::new(tr!("brightness"), level),
            Symbol::SunMaxFill,
        )
    }
}

#[derive(PartialEq)]
struct MoreSettings {
    color: Section,
}

impl Component for MoreSettings {
    fn render(&self) -> impl IntoElement {
        let mut advanced = use_state(|| false);
        let mut night_shift = use_state(|| false);
        let color = self.color.clone();
        HStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .main_align(Alignment::End)
            .width(Size::fill())
            .child(Button::new(tr!("advanced")).on_press(move |_| advanced.set(true)))
            .child(Button::new(tr!("night-shift")).on_press(move |_| night_shift.set(true)))
            .sheet(advanced, move || {
                Advanced {
                    color: color.clone(),
                    open: advanced,
                }
                .into_element()
            })
            .sheet(night_shift, move || {
                NightShiftSheet { open: night_shift }.into_element()
            })
    }
}

#[derive(PartialEq)]
struct Advanced {
    color: Section,
    open: State<bool>,
}

impl Component for Advanced {
    fn render(&self) -> impl IntoElement {
        let listed = use_synced(Displays::load().resolutions_as_list, |listed: bool| {
            saved(
                "the resolution list",
                Displays::store_resolutions_as_list(listed),
            )
        });
        let form =
            Form::new().section(Section::new().row(
                Row::new(tr!("resolutions-as-list")).control(
                    Switch::new(tr!("resolutions-as-list"), listed).size(ControlSize::Mini),
                ),
            ));
        done_sheet(form.section(self.color.clone()), self.open)
    }
}

#[derive(PartialEq)]
struct RotationChoice {
    display: String,
    screens: Vec<Screen>,
    chosen: usize,
}

impl Component for RotationChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let screens = self.screens.clone();
        let (selection, trial) = use_trial(self.chosen, move |chosen| {
            let degrees = ROTATIONS[chosen];
            saved("the rotation", Displays::store_rotation(&display, degrees))?;
            if screens.len() < 2 {
                return Ok(());
            }
            let (setup, mut layout) = current_layout();
            layout.at = main_at_origin(&turned(screens.clone(), &display, i32::from(degrees)));
            saved("the arrangement", Displays::store_layout(&setup, &layout))
        });
        let popup = ROTATIONS.iter().skip(1).fold(
            PopUpButton::new(tr!("rotation"), selection).item(tr!("rotation-standard")),
            |popup, degrees: &u16| popup.item(tr!("rotation-degrees", degrees = degrees)),
        );
        rect().child(popup).child(trial)
    }
}

#[derive(PartialEq)]
struct ColorProfileChoice {
    display: String,
    own: String,
    chosen: String,
}

impl Component for ColorProfileChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let mut installed = use_state(color_profile_choices);
        let importing = use_state(|| false);
        let mut refused = use_state(|| false);
        let own = (!self.own.is_empty()).then(|| (OWN_COLOR_PROFILE.to_owned(), self.own.clone()));
        let choices: Vec<(String, String)> =
            own.into_iter().chain(installed.read().clone()).collect();
        let ids: Vec<String> = choices.iter().map(|(id, _)| id.clone()).collect();
        let current = ids
            .iter()
            .position(|id| *id == self.chosen)
            .or_else(|| ids.iter().position(|id| id == SRGB_COLOR_PROFILE))
            .unwrap_or_default();
        let display = self.display.clone();
        let selection = use_synced(current, move |chosen| match ids.get(chosen) {
            Some(id) => saved(
                "the color profile",
                Displays::store_color_profile(&display, id),
            ),
            None => {
                let mut importing = importing;
                importing.set(true);
                Err(std::io::ErrorKind::Interrupted.into())
            }
        });
        let popup = choices
            .into_iter()
            .fold(
                PopUpButton::new(tr!("color-profile"), selection),
                |popup, (_, name)| popup.item(name),
            )
            .separator()
            .item(tr!("color-profile-other"));
        let display = self.display.clone();
        rect()
            .child(popup)
            .file_importer(
                importing,
                vec![ContentType::extension("icc"), ContentType::extension("icm")],
                false,
                move |files: Vec<PathBuf>| {
                    let Some(file) = files.first() else {
                        return;
                    };
                    let stored = import_color_profile(file).and_then(|kept| {
                        installed.set(color_profile_choices());
                        Displays::store_color_profile(&display, &kept.to_string_lossy())
                    });
                    refused.set(saved("the color profile", stored).is_err());
                },
            )
            .alert(refused, || {
                Alert::new(
                    tr!("color-profile-refused"),
                    tr!("color-profile-refused-detail"),
                )
                .single_button()
            })
    }
}

#[derive(PartialEq)]
struct ColorRangeChoice {
    display: String,
    chosen: ColorRange,
}

impl Component for ColorRangeChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let (selection, trial) = use_trial(self.chosen as usize, move |chosen| {
            saved(
                "the RGB range",
                Displays::store_color_range(&display, ColorRange::ALL[chosen]),
            )
        });
        let popup = PopUpButton::new(tr!("color-range"), selection)
            .item(tr!("color-range-automatic"))
            .item(tr!("color-range-full"))
            .item(tr!("color-range-limited"));
        rect().child(popup).child(trial)
    }
}

#[derive(PartialEq)]
struct ColorDepthChoice {
    display: String,
    depths: Vec<u8>,
    chosen: Option<u8>,
}

impl Component for ColorDepthChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let depths = self.depths.clone();
        let chosen = self
            .depths
            .iter()
            .position(|depth| Some(*depth) == self.chosen)
            .map_or(0, |position| position + 1);
        let (selection, trial) = use_trial(chosen, move |chosen| {
            let depth = chosen.checked_sub(1).map(|position| depths[position]);
            saved(
                "the color depth",
                Displays::store_color_depth(&display, depth),
            )
        });
        let popup = self.depths.iter().fold(
            PopUpButton::new(tr!("color-depth"), selection).item(tr!("color-depth-automatic")),
            |popup, bits: &u8| popup.item(tr!("color-depth-bits", bits = bits)),
        );
        rect().child(popup).child(trial)
    }
}

#[derive(PartialEq)]
struct HdrChoice {
    display: String,
    chosen: Hdr,
}

impl Component for HdrChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let (selection, trial) = use_trial(self.chosen as usize, move |chosen| {
            saved("HDR", Displays::store_hdr(&display, Hdr::ALL[chosen]))
        });
        let popup = Hdr::ALL
            .into_iter()
            .fold(PopUpButton::new(tr!("hdr"), selection), |popup, hdr| {
                popup.item(hdr_name(hdr))
            });
        rect().child(popup).child(trial)
    }
}

pub fn hdr_name(hdr: Hdr) -> &'static str {
    match hdr {
        Hdr::Off => tr!("hdr-off"),
        Hdr::On => tr!("hdr-on"),
        Hdr::Automatic => tr!("hdr-automatic"),
    }
}

#[derive(PartialEq)]
struct ImageFitChoice {
    display: String,
    fits: Vec<ImageFit>,
    chosen: ImageFit,
}

impl Component for ImageFitChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let offered: Vec<_> = ImageFit::ALL
            .into_iter()
            .filter(|(fit, _)| self.fits.contains(fit))
            .collect();
        let chosen = offered
            .iter()
            .position(|(fit, _)| *fit == self.chosen)
            .unwrap_or_default();
        let stored: Vec<_> = offered.iter().map(|(_, stored)| *stored).collect();
        let (selection, trial) = use_trial(chosen, move |chosen| {
            saved(
                "the image fit",
                Displays::store_image_fit(&display, stored[chosen]),
            )
        });
        let popup = offered.into_iter().fold(
            PopUpButton::new(tr!("image-fit"), selection),
            |popup, (fit, _)| {
                popup.item(match fit {
                    ImageFit::Automatic => tr!("image-fit-automatic"),
                    ImageFit::Fill => tr!("image-fit-fill"),
                    ImageFit::Aspect => tr!("image-fit-aspect"),
                    ImageFit::Center => tr!("image-fit-center"),
                })
            },
        );
        rect().child(popup).child(trial)
    }
}

#[derive(PartialEq)]
struct SdrBrightness {
    display: String,
    nits: u16,
}

impl Component for SdrBrightness {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let nits = use_synced(f32::from(self.nits), move |nits: f32| {
            saved(
                "the brightness in HDR",
                Displays::store_sdr_brightness(&display, nits.round() as u16),
            )
        });
        let (least, most) = SDR_BRIGHTNESS.into_inner();
        Slider::new(tr!("sdr-brightness"), nits)
            .range(f32::from(least)..=f32::from(most))
            .continuous(false)
    }
}

#[derive(PartialEq)]
struct Saturation {
    display: String,
    saturation: f32,
}

impl Component for Saturation {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let saturation = use_synced(self.saturation, move |saturation: f32| {
            saved(
                "the saturation",
                Displays::store_saturation(&display, saturation),
            )
        });
        let slider = Slider::new(tr!("saturation"), saturation)
            .range(SATURATION)
            .continuous(false);
        with_percent(slider, *saturation.read())
    }
}

#[derive(PartialEq)]
struct Temperature {
    display: String,
    temperature: f32,
}

impl Component for Temperature {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let temperature = use_synced(self.temperature, move |temperature: f32| {
            saved(
                "the color temperature",
                Displays::store_temperature(
                    &display,
                    match temperature.abs() < TEMPERATURE_MIDDLE {
                        true => 0.0,
                        false => temperature,
                    },
                ),
            )
        });
        Slider::new(tr!("temperature"), temperature)
            .range(TEMPERATURE)
            .number_of_tick_marks(3)
            .labels(&[tr!("temperature-cooler"), tr!("temperature-warmer")])
            .continuous(false)
    }
}

#[derive(PartialEq)]
struct RefreshChoice {
    display: String,
    choices: Vec<(RefreshRate, String)>,
    chosen: usize,
}

impl Component for RefreshChoice {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let rates: Vec<RefreshRate> = self.choices.iter().map(|(rate, _)| *rate).collect();
        let (selection, trial) = use_trial(self.chosen, move |chosen| {
            saved(
                "the refresh rate",
                Displays::store_refresh(&display, rates[chosen]),
            )
        });
        let popup = self.choices.iter().fold(
            PopUpButton::new(tr!("refresh-rate"), selection),
            |popup, (_, label)| popup.item(label.clone()),
        );
        rect().child(popup).child(trial)
    }
}

#[derive(PartialEq)]
struct Resolution {
    listed: bool,
    display: String,
    labels: Vec<String>,
    list_labels: Vec<String>,
    captions: Vec<String>,
    scales: Vec<f64>,
    chosen: usize,
    automatic: usize,
    aspect: f32,
    sizes: Vec<(i32, i32)>,
    size: usize,
    show_all: State<bool>,
}

impl Component for Resolution {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.display)
    }

    fn render(&self) -> impl IntoElement {
        let mut current = use_state(|| self.chosen);
        let given = use_hook(|| Rc::new(Cell::new(self.chosen)));
        if given.replace(self.chosen) != self.chosen {
            current.set(self.chosen);
        }
        let all = *self.show_all.read();
        let shown = match all {
            true => (0..self.scales.len()).collect(),
            false => thumbnail_positions(self.scales.len(), self.automatic),
        };
        let picker = ScalePicker {
            display: self.display.clone(),
            scales: self.scales.clone(),
            labels: match self.listed {
                true => self.list_labels.clone(),
                false => self.labels.clone(),
            },
            captions: self.captions.clone(),
            aspect: self.aspect,
            shown,
            listed: self.listed,
            current,
        };
        VStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .padding(SETTINGS.card_gap as f32)
            .cross_align(Alignment::Center)
            .child(picker)
            .maybe_child(all.then(|| ModeChoice {
                display: self.display.clone(),
                sizes: self.sizes.clone(),
                chosen: self.size,
            }))
    }
}

#[derive(PartialEq)]
struct ScalePicker {
    display: String,
    scales: Vec<f64>,
    labels: Vec<String>,
    captions: Vec<String>,
    aspect: f32,
    shown: Vec<usize>,
    listed: bool,
    current: State<usize>,
}

impl Component for ScalePicker {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.shown)
    }

    fn render(&self) -> impl IntoElement {
        let current = self.current;
        let shown = self.shown.clone();
        let start = shown
            .iter()
            .position(|position| *position == *current.peek())
            .unwrap_or_default();
        let display = self.display.clone();
        let scales = self.scales.clone();
        let (selection, trial) = use_trial(start, move |index| {
            let mut current = current;
            current.set(shown[index]);
            saved(
                "the scale",
                Displays::store_scale(&display, scales[shown[index]]),
            )
        });
        let largest = self.scales.first().copied().unwrap_or(1.0);
        let picker = match self.listed {
            false => self
                .shown
                .iter()
                .fold(
                    ChoiceCards::new(tr!("display-scale"), selection),
                    |cards, &position| {
                        let fraction = (self.scales[position] / largest) as f32 / 2.0;
                        cards.option(
                            self.captions[position].clone(),
                            preview(self.aspect, fraction),
                        )
                    },
                )
                .into_element(),
            true => ResolutionList {
                labels: self
                    .shown
                    .iter()
                    .map(|&position| self.labels[position].clone())
                    .collect(),
                selection,
            }
            .into_element(),
        };
        rect().child(picker).child(trial)
    }
}

#[derive(PartialEq)]
struct ResolutionList {
    labels: Vec<String>,
    selection: State<usize>,
}

impl Component for ResolutionList {
    fn render(&self) -> impl IntoElement {
        let mut chosen = self.selection;
        let last = self.labels.len().saturating_sub(1);
        let rows = use_state(|| vec![last.saturating_sub(*chosen.peek())]);
        use_side_effect(move || {
            if let Some(&row) = rows.read().first()
                && last.saturating_sub(row) != *chosen.peek()
            {
                chosen.set(last.saturating_sub(row));
            }
        });
        use_side_effect(move || {
            let mut rows = rows;
            let row = last.saturating_sub(*chosen.read());
            if rows.peek().first() != Some(&row) {
                rows.set(vec![row]);
            }
        });
        let height = self.labels.len() as f32 * TABLE.row_height + TABLE.row_inset;
        rect().width(Size::fill()).height(Size::px(height)).child(
            List::new(
                tr!("display-scale"),
                self.labels.iter().rev().cloned().collect(),
            )
            .selection(rows)
            .scroll_bar(false),
        )
    }
}

fn preview(aspect: f32, fraction: f32) -> Rect {
    let width = SETTINGS.card_width as f32;
    let height = width / aspect;
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(SETTINGS.card_radius as f32)
        .main_align(Alignment::Center)
        .cross_align(Alignment::Center)
        .background_style(ShapeStyle::Role(Role::SelectedContent))
        .child(
            rect()
                .width(Size::px(width * fraction))
                .height(Size::px(height * fraction))
                .corner_radius(SETTINGS.card_radius as f32 * fraction)
                .background_style(ShapeStyle::Role(Role::ContentBackground)),
        )
}

#[derive(PartialEq)]
struct ModeChoice {
    display: String,
    sizes: Vec<(i32, i32)>,
    chosen: usize,
}

impl Component for ModeChoice {
    fn render(&self) -> impl IntoElement {
        let display = self.display.clone();
        let sizes = self.sizes.clone();
        let (selection, trial) = use_trial(self.chosen, move |chosen| {
            saved(
                "the resolution",
                Displays::store_mode(&display, sizes[chosen]),
            )
        });
        let popup = self.sizes.iter().fold(
            PopUpButton::new(tr!("display-mode"), selection),
            |popup, (width, height)| {
                popup.item(tr!("display-mode-size", width = width, height = height))
            },
        );
        rect().child(popup).child(trial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_mirrors_the_display_its_source_mirrors_never_itself_and_extending_it_ends_its_mirrors()
     {
        let layout = |main: &str, mirror: &[(&str, &str)]| Layout {
            main: Some(main.to_owned()),
            mirror: mirror
                .iter()
                .map(|(mirror, source)| (mirror.to_string(), source.to_string()))
                .collect(),
            ..Layout::default()
        };
        let mirror_for = |source: &str| Some(source.to_owned());
        assert_eq!(
            used_as(layout("A", &[("C", "B")]), "D", false, mirror_for("C")),
            layout("A", &[("C", "B"), ("D", "B")])
        );
        assert_eq!(
            used_as(layout("A", &[("B", "A")]), "A", false, mirror_for("B")),
            layout("B", &[("A", "B")])
        );
        assert_eq!(
            used_as(layout("A", &[("B", "A")]), "B", false, None),
            layout("A", &[])
        );
        assert_eq!(
            used_as(layout("A", &[("B", "A")]), "B", true, None),
            layout("B", &[])
        );
        assert_eq!(
            used_as(layout("A", &[("B", "A")]), "A", false, None),
            layout("A", &[])
        );
    }

    #[test]
    fn a_display_change_is_on_trial_for_fifteen_seconds_and_the_trial_ends_when_the_choice_before_it_is_stored_again()
     {
        assert_eq!(tried(None, 2, 4), Some(2));
        assert_eq!(tried(Some(2), 4, 5), Some(2));
        assert_eq!(tried(Some(2), 5, 2), None);
        assert_eq!(tried(None, 2, 2), None);
        assert_eq!(KEEP_SECONDS, 15);
        assert_eq!(tick(KEEP_SECONDS), (14, false));
        assert_eq!(tick(1), (0, true));
        assert_eq!(tick(0), (0, false));
    }

    #[test]
    fn the_signal_says_only_what_the_driver_tells() {
        let offer = Offer {
            refresh: 59_940,
            ..Offer::default()
        };
        let parts = |offer: &Offer| signal(offer, false).split(", ").count();
        assert_eq!(parts(&offer), 1);
        assert!(signal(&offer, false).contains("59.94"));
        let whole = Offer {
            bits: Some(10),
            range: ColorRange::Full,
            ..offer
        };
        assert_eq!(parts(&whole), 3);
    }

    #[test]
    fn five_thumbnails_spread_from_larger_text_to_more_space_and_always_show_the_default() {
        assert_eq!(thumbnail_positions(3, 1), [0, 1, 2]);
        assert_eq!(thumbnail_positions(9, 2), [0, 2, 4, 6, 8]);
        assert_eq!(thumbnail_positions(9, 3), [0, 3, 4, 6, 8]);
    }
}
