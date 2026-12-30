use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use bk::views::search::fold;
use config::{DICTATION_SHORTCUTS, Keyboard};
use ctdesign::LIST_GROUP;
use services::bus::system;
use services::locale::{Region, current_region, regions};
use services::sound::{self, Output};

use crate::controls::{
    StoredChoice, StoredSwitch, keep, secondary, symbol, trailing, use_loaded, use_synced,
};
use crate::help;
use crate::keyboard::{DOMAIN, chosen};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 12.0;
const PRIVACY_TOPIC: &str = "keyboard-dictation";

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
    let section = Section::titled(tr!("dictation"))
        .row(
            Row::new(tr!("dictation"))
                .icon(symbol(Symbol::Mic))
                .detail(tr!("dictation-detail"))
                .control(StoredSwitch {
                    domain: DOMAIN,
                    key: "dictation",
                    label: tr!("dictation"),
                    on: settings.dictation,
                }),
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
    let section = match settings.dictation {
        true => section.row(
            Row::new(tr!("dictation-punctuation")).control(StoredSwitch {
                domain: DOMAIN,
                key: "dictation-punctuation",
                label: tr!("dictation-punctuation"),
                on: settings.dictation_punctuation,
            }),
        ),
        false => section,
    };
    section.row(
        Row::new("")
            .control(Button::new(tr!("dictation-privacy")).on_press(|_| help::open(PRIVACY_TOPIC))),
    )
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
        let (regions, current) = loaded.read().clone();
        let mut open = use_state(|| false);
        let chosen: Vec<String> = match self.stored.is_empty() {
            true => current
                .and_then(|index| regions.get(index))
                .map(|region| code(&region.locale).to_owned())
                .into_iter()
                .collect(),
            false => self.stored.clone(),
        };
        let names: Vec<&str> = chosen
            .iter()
            .map(|chosen| {
                regions
                    .iter()
                    .find(|region| code(&region.locale) == chosen)
                    .map_or(chosen.as_str(), |region| region.name.as_str())
            })
            .collect();
        let names = names.join(", ");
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
                .confirm_disabled(!changed || picked.read().is_empty()),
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
