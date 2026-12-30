use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use bk::views::search::fold;
use config::{
    DOUBLE_QUOTES, INPUT_SOURCES, Keyboard, KeyboardType, SINGLE_QUOTES, input_source_parts,
};
use ctdesign::LIST_GROUP;
use design::{SETTINGS_SHORTCUT_GROUPS_WIDTH, SETTINGS_SHORTCUTS_HEIGHT, SETTINGS_SHORTCUTS_WIDTH};
use services::keyboards::{Source, in_use, known, name_of};
use services::locale::Region;
use torin::prelude::Content;

use crate::controls::{
    StoredChoice, StoredSwitch, done_row, embedded, keep, secondary, trailing, use_loaded,
};
use crate::dictation::{code, regions_in_use};
use crate::key_drawing::{drawing, printed_keys};
use crate::keyboard::{DOMAIN, chosen, use_keyboard};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 9.0;

fn spelling_languages() -> [(&'static str, &'static str); 43] {
    [
        ("es", tr!("spelling-es")),
        ("en_US", tr!("spelling-en_US")),
        ("en_CA", tr!("spelling-en_CA")),
        ("en_PH", tr!("spelling-en_PH")),
        ("en_GB", tr!("spelling-en_GB")),
        ("en_AU", tr!("spelling-en_AU")),
        ("en_IN", tr!("spelling-en_IN")),
        ("en_SG", tr!("spelling-en_SG")),
        ("en_ZA", tr!("spelling-en_ZA")),
        ("en_NZ", tr!("spelling-en_NZ")),
        ("en_JP", tr!("spelling-en_JP")),
        ("cs", tr!("spelling-cs")),
        ("da", tr!("spelling-da")),
        ("de", tr!("spelling-de")),
        ("fr", tr!("spelling-fr")),
        ("ga", tr!("spelling-ga")),
        ("id", tr!("spelling-id")),
        ("it", tr!("spelling-it")),
        ("is", tr!("spelling-is")),
        ("lt", tr!("spelling-lt")),
        ("hu", tr!("spelling-hu")),
        ("nl", tr!("spelling-nl")),
        ("nb", tr!("spelling-nb")),
        ("nn", tr!("spelling-nn")),
        ("pl", tr!("spelling-pl")),
        ("pt_BR", tr!("spelling-pt_BR")),
        ("pt_PT", tr!("spelling-pt_PT")),
        ("ro", tr!("spelling-ro")),
        ("sl", tr!("spelling-sl")),
        ("fi", tr!("spelling-fi")),
        ("sv", tr!("spelling-sv")),
        ("vi", tr!("spelling-vi")),
        ("tr", tr!("spelling-tr")),
        ("el", tr!("spelling-el")),
        ("bg", tr!("spelling-bg")),
        ("ru", tr!("spelling-ru")),
        ("uk", tr!("spelling-uk")),
        ("he", tr!("spelling-he")),
        ("ar", tr!("spelling-ar")),
        ("hi", tr!("spelling-hi")),
        ("pa", tr!("spelling-pa")),
        ("te", tr!("spelling-te")),
        ("ko", tr!("spelling-ko")),
    ]
}

fn store(sources: Vec<String>) {
    let _ = keep(DOMAIN, "input-sources", sources);
}

fn own_layout(
    (regions, current): &(Vec<Region>, Option<usize>),
    known: &[Source],
) -> Option<String> {
    let locale = code(&regions.get((*current)?)?.locale);
    let (language, country) = locale.split_once('_').unwrap_or((locale, ""));
    let country = country.to_lowercase();
    known
        .iter()
        .filter(|base| input_source_parts(&base.id).1.is_empty())
        .find(|base| base.id == language || base.id == country)
        .map(|base| base.id.clone())
}

fn layout_of(source: &Source) -> &str {
    input_source_parts(&source.id).0
}

#[derive(PartialEq)]
pub struct InputSources;

impl Component for InputSources {
    fn render(&self) -> impl IntoElement {
        let known = use_hook(known);
        let settings = use_keyboard();
        let mut editing = use_state(|| false);
        let first = in_use(&settings)
            .first()
            .map(|id| name_of(id, &known))
            .unwrap_or_default();
        rect()
            .child(trailing(vec![
                secondary(first).into_element(),
                Button::new(tr!("edit-input-sources"))
                    .on_press(move |_| editing.set(true))
                    .into_element(),
            ]))
            .sheet(editing, move || {
                Editor {
                    known: known.clone(),
                    open: editing,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct Editor {
    known: Vec<Source>,
    open: State<bool>,
}

impl Component for Editor {
    fn render(&self) -> impl IntoElement {
        let settings = use_keyboard();
        let mut adding = use_state(|| false);
        let selection = use_state(|| vec![0usize]);
        let sources = in_use(&settings);
        if *adding.read() {
            return AddSource {
                known: self.known.clone(),
                sources,
                kind: settings.keyboard_type,
                open: adding,
            }
            .into_element();
        }
        let picked = selection.read().first().copied().unwrap_or_default();
        let source = picked.checked_sub(1).and_then(|index| sources.get(index));
        let names: Vec<String> = std::iter::once(tr!("all-input-sources").to_owned())
            .chain(sources.iter().map(|id| name_of(id, &self.known)))
            .collect();
        let labels = names.clone();
        let list = List::new(tr!("input-sources"), names)
            .row(move |index| {
                let symbol = match index {
                    0 => Symbol::Gear,
                    _ => Symbol::Keyboard,
                };
                Label::new(labels[index].clone(), symbol)
            })
            .style(|_| TableStyle::bordered_list())
            .selection(selection)
            .width(Size::px(SETTINGS_SHORTCUT_GROUPS_WIDTH))
            .height(Size::flex(1.0));
        let removable = source.is_some() && sources.len() > 1;
        let left: Vec<String> = sources
            .iter()
            .enumerate()
            .filter(|(index, _)| index + 1 != picked)
            .map(|(_, id)| id.clone())
            .collect();
        let bar = HStack::new()
            .child(
                IconButton::new(Symbol::Plus, tr!("add-input-source"))
                    .disabled(sources.len() >= INPUT_SOURCES || self.known.is_empty())
                    .on_press(move |_| adding.set(true)),
            )
            .child(
                IconButton::new(Symbol::Minus, tr!("remove"))
                    .disabled(!removable)
                    .on_press(move |_| {
                        let mut selection = selection;
                        store(left.clone());
                        selection.set(vec![0]);
                    }),
            );
        let content = match source {
            Some(id) => rect()
                .width(Size::fill())
                .center()
                .child(drawing(printed_keys(id, settings.keyboard_type)))
                .into_element(),
            None => embedded(text_options(&settings)).into_element(),
        };
        VStack::new()
            .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .height(Size::px(SETTINGS_SHORTCUTS_HEIGHT))
                    .content(Content::flex())
                    .spacing(SPACE_3)
                    .child(
                        VStack::new()
                            .height(Size::fill())
                            .content(Content::flex())
                            .spacing(SPACE_1)
                            .child(list)
                            .child(bar),
                    )
                    .child(
                        ScrollView::new()
                            .key(picked)
                            .width(Size::flex(1.0))
                            .height(Size::fill())
                            .child(content),
                    ),
            )
            .child(done_row(self.open))
            .into_element()
    }
}

fn switch(key: &'static str, label: &'static str, on: bool) -> Row {
    Row::new(label).control(StoredSwitch {
        domain: DOMAIN,
        key,
        label,
        on,
    })
}

fn quotes(
    key: &'static str,
    label: &'static str,
    styles: &'static [&'static str],
    value: &str,
) -> Row {
    Row::new(label).control(StoredChoice {
        domain: DOMAIN,
        key,
        label,
        choices: styles.iter().map(|style| (*style, *style)).collect(),
        chosen: chosen(styles, value),
    })
}

fn text_options(settings: &Keyboard) -> Form {
    let spelling: Vec<(&str, &str)> = std::iter::once(("", tr!("spelling-automatic")))
        .chain(spelling_languages())
        .collect();
    let spelling_chosen = spelling
        .iter()
        .position(|(code, _)| *code == settings.spelling)
        .unwrap_or_default();
    Form::new()
        .section(Section::new().row(switch(
            "show-keyboard-menu",
            tr!("show-keyboard-menu"),
            settings.show_keyboard_menu,
        )))
        .section(
            Section::new()
                .row(switch(
                    "correct-spelling",
                    tr!("correct-spelling"),
                    settings.correct_spelling,
                ))
                .row(switch(
                    "capitalize-words",
                    tr!("capitalize-words"),
                    settings.capitalize_words,
                ))
                .row(switch(
                    "predictive-text",
                    tr!("predictive-text"),
                    settings.predictive_text,
                ))
                .row(switch(
                    "suggested-replies",
                    tr!("suggested-replies"),
                    settings.suggested_replies,
                ))
                .row(switch(
                    "double-space-period",
                    tr!("double-space-period"),
                    settings.double_space_period,
                )),
        )
        .section(
            Section::new().row(Row::new(tr!("spelling")).control(StoredChoice {
                domain: DOMAIN,
                key: "spelling",
                label: tr!("spelling"),
                choices: spelling,
                chosen: spelling_chosen,
            })),
        )
        .section(
            Section::new()
                .row(switch(
                    "smart-quotes",
                    tr!("smart-quotes"),
                    settings.smart_quotes,
                ))
                .row(quotes(
                    "double-quotes",
                    tr!("double-quotes"),
                    DOUBLE_QUOTES,
                    &settings.double_quotes,
                ))
                .row(quotes(
                    "single-quotes",
                    tr!("single-quotes"),
                    SINGLE_QUOTES,
                    &settings.single_quotes,
                )),
        )
}

#[derive(PartialEq)]
struct AddSource {
    known: Vec<Source>,
    sources: Vec<String>,
    kind: KeyboardType,
    open: State<bool>,
}

impl Component for AddSource {
    fn render(&self) -> impl IntoElement {
        let search = use_state(String::new);
        let language = use_state(|| vec![0usize]);
        let variant = use_state(|| vec![0usize]);
        let in_use = use_loaded::<(Vec<Region>, Option<usize>)>(regions_in_use);
        let own = own_layout(&in_use.read(), &self.known);
        let wanted = fold(search.read().trim());
        let mut languages: Vec<&Source> = self
            .known
            .iter()
            .filter(|base| input_source_parts(&base.id).1.is_empty())
            .filter(|base| {
                wanted.is_empty()
                    || self.known.iter().any(|source| {
                        layout_of(source) == base.id && fold(&source.name).contains(&wanted)
                    })
            })
            .collect();
        let mine = languages
            .iter()
            .position(|base| Some(&base.id) == own.as_ref());
        if let Some(index) = mine {
            let own = languages.remove(index);
            languages.insert(0, own);
        }
        let base = language
            .read()
            .first()
            .and_then(|index| languages.get(*index))
            .map(|base| base.id.clone());
        let mut offered: Vec<&Source> = self
            .known
            .iter()
            .filter(|source| Some(layout_of(source)) == base.as_deref())
            .collect();
        offered.sort_by_key(|source| !input_source_parts(&source.id).1.is_empty());
        let picked = variant
            .read()
            .first()
            .and_then(|index| offered.get(*index))
            .map(|source| source.id.clone());
        let added = |id: &str| self.sources.iter().any(|source| source == id);
        let addable = picked.as_deref().is_some_and(|id| !added(id));
        let rows: Vec<(String, bool)> = offered
            .iter()
            .map(|source| (source.name.clone(), added(&source.id)))
            .collect();
        let names = rows.iter().map(|(name, _)| name.clone()).collect();
        let list_height = LIST_GROUP.row_min_height * SHOWN_ROWS;
        let mut open = self.open;
        let mut with_it = self.sources.clone();
        with_it.extend(picked.clone());
        let sources = List::new(tr!("input-sources"), names)
            .row(move |index| {
                let (name, added) = rows[index].clone();
                match added {
                    true => secondary(name),
                    false => Text::new(name),
                }
            })
            .style(|_| TableStyle::bordered_list())
            .selection(variant)
            .width(Size::fill())
            .height(Size::px(list_height / 2.0));
        let mut names: Vec<String> = languages.iter().map(|base| base.name.clone()).collect();
        let languages = match mine {
            Some(_) => {
                let rest = names.split_off(1);
                List::new(tr!("input-source-languages"), Vec::new())
                    .section("", names)
                    .section("", rest)
            }
            None => List::new(tr!("input-source-languages"), names),
        }
        .style(|_| TableStyle::bordered_list())
        .selection(language)
        .width(Size::px(SETTINGS_SHORTCUT_GROUPS_WIDTH))
        .height(Size::px(list_height));
        rect()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    let mut open = open;
                    open.set(false);
                }
            })
            .child(
                VStack::new()
                    .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
                    .spacing(SPACE_3)
                    .child(Text::new(tr!("add-input-source-hint")))
                    .child(
                        HStack::new()
                            .width(Size::fill())
                            .content(Content::flex())
                            .spacing(SPACE_3)
                            .child(languages)
                            .child(
                                VStack::new()
                                    .width(Size::flex(1.0))
                                    .spacing(SPACE_2)
                                    .child(sources)
                                    .maybe_child(
                                        picked
                                            .as_deref()
                                            .map(|id| drawing(printed_keys(id, self.kind))),
                                    ),
                            ),
                    )
                    .child(
                        SheetButtons::new(
                            tr!("cancel"),
                            move |_| open.set(false),
                            tr!("add"),
                            move |_| {
                                store(with_it.clone());
                                open.set(false);
                            },
                        )
                        .confirm_disabled(!addable)
                        .leading(
                            SearchField::new(search, tr!("search-input-sources"))
                                .width(Size::px(SETTINGS_SHORTCUT_GROUPS_WIDTH))
                                .auto_focus(true),
                        ),
                    ),
            )
    }
}
