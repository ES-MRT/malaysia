use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use bk::views::search::fold;
use config::{DICTATION_SHORTCUTS, Keyboard, dictation_language, has_dictation_model};
use ctappearance::byte_count;
use ctdesign::LIST_GROUP;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use people::sheet_footer;
use services::bus::system;
use services::dictation::{self, Blocked, DOWNLOAD_BYTES, Failure, Step};
use services::locale::{Region, current_region, regions};
use services::sound::{self, Output};

use crate::controls::{
    LiveSwitch, StoredChoice, StoredSwitch, keep, open_address, saved, secondary, symbol, trailing,
    use_loaded, use_synced,
};
use crate::help;
use crate::keyboard::{DOMAIN, chosen};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 12.0;
const PRIVACY_TOPIC: &str = "keyboard-dictation";
const LICENCE: &str = "https://openmdw.ai/license/1-1/";

pub fn code(locale: &str) -> &str {
    locale.split(['.', '@']).next().unwrap_or(locale)
}

pub fn regions_in_use() -> (Vec<Region>, Option<usize>) {
    let regions = regions();
    let current = system()
        .ok()
        .and_then(|bus| current_region(&bus, &regions).ok().flatten());
    (regions, current)
}

fn split_name(region: &Region) -> (&str, &str) {
    region
        .name
        .rsplit_once(" (")
        .map_or((region.name.as_str(), ""), |(country, language)| {
            (country, language.trim_end_matches(')'))
        })
}

pub fn section(settings: &Keyboard) -> Section {
    let labels = [
        tr!("dictation-shortcut-off"),
        tr!("dictation-shortcut-control-twice"),
        tr!("dictation-shortcut-globe-twice"),
        tr!("dictation-shortcut-right-command-twice"),
        tr!("dictation-shortcut-left-command-twice"),
        tr!("dictation-shortcut-command-twice"),
    ];
    let blocked = use_hook(|| {
        std::thread::spawn(dictation::clean_up);
        dictation::blocked()
    });
    let model = use_state(has_dictation_model);
    let row = Row::new(tr!("dictation")).icon(symbol(Symbol::Mic));
    let section = Section::titled(tr!("dictation"));
    let about = Row::new("")
        .control(Button::new(tr!("dictation-privacy")).on_press(|_| help::open(PRIVACY_TOPIC)));
    if let Some(blocked) = blocked {
        let off = use_state(|| false);
        let why = match blocked {
            Blocked::NotInstalled => tr!("dictation-not-installed"),
            Blocked::LittleMemory => tr!("dictation-little-memory"),
        };
        let switch = Switch::new(tr!("dictation"), off).size(ControlSize::Mini);
        return section
            .row(row.detail(why).control(switch.disabled(true)))
            .row(about);
    }
    let on = settings.dictation && *model.read();
    let missing = settings.dictation && !on;
    let section = section
        .row(
            row.detail(tr!("dictation-detail"))
                .control(Enabled { on, missing, model }),
        )
        .row(Row::new(tr!("dictation-languages")).control(Languages {
            stored: settings.dictation_languages.clone(),
        }))
        .row(Row::new(tr!("dictation-microphone")).control(Microphone {
            current: settings.dictation_microphone.clone(),
        }))
        .row(Row::new(tr!("dictation-shortcut")).control(StoredChoice {
            domain: DOMAIN,
            key: "dictation-shortcut",
            label: tr!("dictation-shortcut"),
            choices: DICTATION_SHORTCUTS.iter().copied().zip(labels).collect(),
            chosen: chosen(DICTATION_SHORTCUTS, &settings.dictation_shortcut),
        }));
    let section = match on {
        true => section.row(
            Row::new(tr!("dictation-punctuation")).control(StoredSwitch {
                domain: DOMAIN,
                key: "dictation-punctuation",
                label: tr!("dictation-punctuation"),
                on: settings.dictation_punctuation,
            }),
        ),
        false if *model.read() => section.row(
            Row::new(tr!("dictation-model"))
                .detail(tr!("dictation-model-detail"))
                .control(DeleteModel { model }),
        ),
        false => section,
    };
    section.row(about)
}

#[derive(PartialEq)]
struct Enabled {
    on: bool,
    missing: bool,
    model: State<bool>,
}

impl Component for Enabled {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let model = self.model;
        use_side_effect_with_deps(&self.missing, move |missing| {
            if *missing {
                open.set(true);
            }
        });
        rect()
            .child(LiveSwitch {
                label: tr!("dictation").into(),
                size: ControlSize::Mini,
                on: self.on,
                toggle: Callback::new(move |(wanted, mut shown): (bool, State<bool>)| {
                    if wanted && !*model.peek() {
                        shown.set(false);
                        open.set(true);
                    } else if keep(DOMAIN, "dictation", wanted).is_err() {
                        shown.set(!wanted);
                    }
                }),
            })
            .sheet(open, move || DownloadSheet { open, model }.into_element())
    }
}

#[derive(PartialEq)]
struct DeleteModel {
    model: State<bool>,
}

impl Component for DeleteModel {
    fn render(&self) -> impl IntoElement {
        let mut asking = use_state(|| false);
        let mut model = self.model;
        rect()
            .child(Button::new(tr!("dictation-model-delete")).on_press(move |_| asking.set(true)))
            .alert(asking, move || {
                Alert::new(
                    tr!("dictation-model-delete-question"),
                    tr!("dictation-model-delete-message"),
                )
                .confirm(tr!("dictation-model-delete-confirm"), move |_| {
                    let _ = saved("dictation model", dictation::delete());
                    model.set(has_dictation_model());
                })
                .destructive()
            })
    }
}

#[derive(Clone, PartialEq)]
enum Stage {
    Asking,
    Working(Step),
    Failed(String),
}

fn told(failure: Failure) -> String {
    match failure {
        Failure::Offline => tr!("dictation-offline").to_owned(),
        Failure::NoSpace => tr!("dictation-no-space").to_owned(),
        Failure::Damaged => tr!("dictation-damaged").to_owned(),
        Failure::Cancelled => String::new(),
        Failure::Told(reason) => tr!("dictation-not-downloaded", reason = reason),
    }
}

fn turned_down(mut open: State<bool>) {
    let _ = keep(DOMAIN, "dictation", false);
    open.set(false);
}

fn percent(step: Step) -> Option<u64> {
    match step {
        Step::Downloading(done) => Some((done * 100 / DOWNLOAD_BYTES).min(100)),
        Step::Preparing => None,
    }
}

#[derive(PartialEq)]
struct DownloadSheet {
    open: State<bool>,
    model: State<bool>,
}

impl DownloadSheet {
    fn start(&self, mut stage: State<Stage>) {
        let (mut open, mut model) = (self.open, self.model);
        let mut shown = Step::Downloading(0);
        stage.set(Stage::Working(shown));
        let (sender, mut steps) = unbounded();
        let done = services::bus::on_a_thread(move || {
            dictation::install(|step| {
                if percent(step) != percent(shown) {
                    shown = step;
                    let _ = sender.unbounded_send(step);
                }
            })
        });
        spawn(async move {
            while let Some(step) = steps.next().await {
                stage.set(Stage::Working(step));
            }
            match done.await {
                Ok(Ok(())) => {
                    model.set(true);
                    let _ = keep(DOMAIN, "dictation", true);
                    open.set(false);
                }
                Ok(Err(Failure::Cancelled)) => turned_down(open),
                Ok(Err(failure)) => stage.set(Stage::Failed(told(failure))),
                Err(_) => stage.set(Stage::Failed(String::new())),
            }
        });
    }
}

impl Component for DownloadSheet {
    fn render(&self) -> impl IntoElement {
        let stage = use_state(|| Stage::Asking);
        let now = stage.read().clone();
        let paragraph = |text: &'static str| Text::new(text).width(Size::fill());
        let progress = match &now {
            Stage::Working(step @ Step::Downloading(done)) => Some((
                ProgressView::determinate(
                    tr!("dictation-downloading"),
                    percent(*step).unwrap_or_default() as f32 / 100.0,
                ),
                tr!(
                    "dictation-downloaded",
                    done = byte_count(*done),
                    all = byte_count(DOWNLOAD_BYTES)
                ),
            )),
            Stage::Working(Step::Preparing) => Some((
                ProgressView::indeterminate(tr!("dictation-preparing")),
                tr!("dictation-preparing").to_owned(),
            )),
            _ => None,
        };
        let working = progress.is_some();
        let failed = match now {
            Stage::Failed(told) => Some(told),
            _ => None,
        };
        let confirm = match failed {
            Some(_) => tr!("dictation-try-again"),
            None => tr!("dictation-download"),
        };
        let open = self.open;
        let sheet = DownloadSheet { ..*self };
        VStack::new()
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(Text::new(tr!("dictation-download-title")).font(HEADLINE))
            .child(paragraph(tr!("dictation-download-what")))
            .child(paragraph(tr!("dictation-download-private")))
            .child(paragraph(tr!("dictation-download-needs")))
            .child(
                Button::new(tr!("dictation-licence"))
                    .style(|style| ButtonStyle { ..style.link() })
                    .on_press(|_| open_address(LICENCE.to_owned())),
            )
            .maybe_child(progress.map(|(bar, detail)| {
                VStack::new()
                    .width(Size::fill())
                    .spacing(SPACE_1)
                    .child(bar)
                    .child(secondary(detail))
            }))
            .maybe_child(sheet_footer(false, failed))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| match working {
                        true => dictation::cancel(),
                        false => turned_down(open),
                    },
                    confirm,
                    move |_| sheet.start(stage),
                )
                .confirm_disabled(working),
            )
    }
}

#[derive(PartialEq)]
struct Microphone {
    current: String,
}

impl Component for Microphone {
    fn render(&self) -> impl IntoElement {
        let inputs = use_loaded::<Vec<Output>>(sound::inputs);
        let inputs = inputs.read();
        let automatic = inputs.iter().find(|input| input.current).map_or_else(
            || tr!("dictation-microphone-automatic").to_owned(),
            |input| {
                tr!(
                    "dictation-microphone-automatic-with",
                    name = input.label.clone()
                )
            },
        );
        let names: Vec<String> = std::iter::once(String::new())
            .chain(inputs.iter().map(|input| input.name.clone()))
            .collect();
        let current = names
            .iter()
            .position(|name| *name == self.current)
            .unwrap_or_default();
        let picked = use_synced(current, move |index: usize| {
            keep(DOMAIN, "dictation-microphone", names[index].clone())
        });
        inputs.iter().fold(
            PopUpButton::new(tr!("dictation-microphone"), picked)
                .item(automatic)
                .separator(),
            |popup, input| popup.item(input.label.clone()),
        )
    }
}

#[derive(PartialEq)]
struct Languages {
    stored: Vec<String>,
}

impl Component for Languages {
    fn render(&self) -> impl IntoElement {
        let loaded = use_loaded::<(Vec<Region>, Option<usize>)>(regions_in_use);
        let (mut regions, _) = loaded.read().clone();
        regions.retain(|region| dictation_language(code(&region.locale)).is_some());
        let mut open = use_state(|| false);
        let chosen = self.stored.clone();
        let names: Vec<&str> = chosen
            .iter()
            .map(|chosen| {
                regions
                    .iter()
                    .find(|region| code(&region.locale) == chosen)
                    .map_or(chosen.as_str(), |region| region.name.as_str())
            })
            .collect();
        let names = match names.is_empty() {
            true => tr!("dictation-languages-automatic").to_owned(),
            false => names.join(", "),
        };
        rect()
            .child(trailing(vec![
                secondary(names).into_element(),
                Button::new(tr!("edit-input-sources"))
                    .on_press(move |_| open.set(true))
                    .into_element(),
            ]))
            .sheet(open, move || {
                LanguagesSheet {
                    regions: regions.clone(),
                    chosen: chosen.clone(),
                    open,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct LanguagesSheet {
    regions: Vec<Region>,
    chosen: Vec<String>,
    open: State<bool>,
}

impl Component for LanguagesSheet {
    fn render(&self) -> impl IntoElement {
        let picked = use_state(|| self.chosen.clone());
        let search = use_state(String::new);
        let wanted = fold(search.read().trim());
        let mut language = "";
        let list = self
            .regions
            .iter()
            .filter(|region| wanted.is_empty() || fold(&region.name).contains(&wanted))
            .fold(VStack::new().spacing(SPACE_1), |list, region| {
                let (country, named) = split_name(region);
                let list = match named == language {
                    true => list,
                    false => list.child(Text::new(named.to_owned()).font(HEADLINE)),
                };
                language = named;
                list.child(LanguageCheck {
                    code: code(&region.locale).to_owned(),
                    country: country.to_owned(),
                    picked,
                })
            });
        let changed = *picked.read() != self.chosen;
        let mut open = self.open;
        VStack::new()
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .child(Text::new(tr!("dictation-choose-languages")))
                    .child(Spacer::new())
                    .child(SearchField::new(search, tr!("search-input-sources"))),
            )
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(list.cross_align(Alignment::Start)),
            )
            .child(secondary(tr!("dictation-languages-hint").to_owned()))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("ok"),
                    move |_| {
                        if keep(DOMAIN, "dictation-languages", picked.read().clone()).is_ok() {
                            open.set(false);
                        }
                    },
                )
                .confirm_disabled(!changed),
            )
    }
}

#[derive(PartialEq)]
struct LanguageCheck {
    code: String,
    country: String,
    picked: State<Vec<String>>,
}

impl Component for LanguageCheck {
    fn render(&self) -> impl IntoElement {
        let code = self.code.clone();
        let picked = self.picked;
        let on = picked.read().contains(&code);
        let checked = use_synced(on, move |on| {
            let mut picked = picked;
            let mut picked = picked.write();
            picked.retain(|each| *each != code);
            if on {
                picked.push(code.clone());
            }
            Ok(())
        });
        Checkbox::new(self.country.clone(), checked)
    }
}
