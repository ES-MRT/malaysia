use bk::app::use_watched;
use bk::prelude::*;
use bk::views::search::fold;
use config::{INPUT_SOURCES, Keyboard, SwitchInputSource, domain_path, input_source_parts};
use ctdesign::LIST_GROUP;
use services::keyboards::{Source, in_use, known, name_of};

use crate::controls::{StoredChoice, done_sheet, embedded, keep, trailing};
use crate::localize::tr;

const DOMAIN: &str = "keyboard";
const SHOWN_ROWS: f32 = 9.0;

fn store(sources: Vec<String>) {
    let _ = keep(DOMAIN, "input-sources", sources);
}

#[derive(PartialEq)]
pub struct InputSources;

impl Component for InputSources {
    fn render(&self) -> impl IntoElement {
        let known = use_hook(known);
        let settings = use_watched(|| vec![domain_path(DOMAIN)], || in_use(&Keyboard::load()));
        let mut editing = use_state(|| false);
        let names: Vec<String> = settings
            .read()
            .iter()
            .map(|id| name_of(id, &known))
            .collect();
        rect()
            .child(trailing(vec![
                Text::new(names.join(", "))
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .into_element(),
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
        let settings = use_watched(|| vec![domain_path(DOMAIN)], Keyboard::load);
        let mut adding = use_state(|| false);
        let search = use_state(String::new);
        let sources = in_use(&settings.read());
        if *adding.read() {
            return self.add(sources, search, adding).into_element();
        }
        let count = sources.len();
        let rows = sources
            .iter()
            .enumerate()
            .fold(Section::new(), |section, (index, id)| {
                let mut controls = Vec::new();
                if index > 0 {
                    let mut raised = sources.clone();
                    raised.swap(index, index - 1);
                    controls.push(
                        IconButton::new(Symbol::ArrowUp, tr!("move-up"))
                            .on_press(move |_| store(raised.clone()))
                            .into_element(),
                    );
                }
                if count > 1 {
                    let mut left = sources.clone();
                    left.remove(index);
                    controls.push(
                        IconButton::new(Symbol::Minus, tr!("remove"))
                            .on_press(move |_| store(left.clone()))
                            .into_element(),
                    );
                }
                section.row(Row::new(name_of(id, &self.known)).control(trailing(controls)))
            });
        let rows =
            match count < INPUT_SOURCES && !self.known.is_empty() {
                true => rows.row(Row::new("").control(
                    Button::new(tr!("add-input-source")).on_press(move |_| adding.set(true)),
                )),
                false => rows,
            };
        let switch = settings.read().switch_input_source;
        let labels = [
            tr!("switch-control-space"),
            tr!("switch-option-shift"),
            tr!("switch-caps-lock"),
        ];
        let form = Form::new().section(rows);
        let form = match count > 1 {
            true => form.section(
                Section::new().row(
                    Row::new(tr!("switch-input-source")).control(StoredChoice {
                        domain: DOMAIN,
                        key: "switch-input-source",
                        label: tr!("switch-input-source"),
                        choices: SwitchInputSource::KEYS
                            .iter()
                            .copied()
                            .zip(labels)
                            .collect(),
                        chosen: SwitchInputSource::ALL
                            .iter()
                            .position(|each| *each == switch)
                            .unwrap_or_default(),
                    }),
                ),
            ),
            false => form,
        };
        done_sheet(form, self.open)
    }
}

impl Editor {
    fn add(
        &self,
        sources: Vec<String>,
        search: State<String>,
        mut adding: State<bool>,
    ) -> impl IntoElement {
        let wanted = fold(search.read().trim());
        let found = self.known.iter().filter(|source| {
            !sources.contains(&source.id)
                && match wanted.is_empty() {
                    true => input_source_parts(&source.id).1.is_empty(),
                    false => fold(&source.name).contains(&wanted),
                }
        });
        let rows = found.fold(Section::new(), |section, source| {
            let mut added = sources.clone();
            added.push(source.id.clone());
            section.row(Row::new(source.name.clone()).hover_control(
                Button::new(tr!("add")).on_press(move |_| {
                    store(added.clone());
                    adding.set(false);
                }),
            ))
        });
        VStack::new()
            .spacing(SPACE_3)
            .child(SearchField::new(search, tr!("search-input-sources")).auto_focus(true))
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(embedded(Form::new().section(rows))),
            )
            .child(
                HStack::new()
                    .child(Spacer::new())
                    .child(Button::new(tr!("cancel")).on_press(move |_| adding.set(false))),
            )
    }
}
