use bk::prelude::*;
use bk::views::table::{SortOrder, Table};
use ctdesign::LIST_GROUP;
use design::SETTINGS_SHORTCUTS_WIDTH;
use torin::prelude::Content;

use crate::controls::{done_row, keep, sheet_button};
use crate::keyboard::{DOMAIN, use_keyboard};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 9.0;

#[derive(PartialEq)]
pub struct TextSubstitutions;

impl Component for TextSubstitutions {
    fn render(&self) -> impl IntoElement {
        sheet_button(tr!("text-substitutions"), |open| {
            Substitutions { open }.into_element()
        })
    }
}

#[derive(PartialEq)]
struct Substitutions {
    open: State<bool>,
}

impl Component for Substitutions {
    fn render(&self) -> impl IntoElement {
        let settings = use_keyboard();
        let sort = use_state(|| None::<SortOrder>);
        let selection = use_state(Vec::<usize>::new);
        let replace = use_state(String::new);
        let with = use_state(String::new);
        let mut rows: Vec<Vec<String>> = settings
            .text_substitutions
            .iter()
            .map(|(replaced, written)| vec![replaced.clone(), written.clone()])
            .collect();
        if let Some(SortOrder { column, ascending }) = *sort.read() {
            rows.sort_by(|one, other| {
                one[column]
                    .to_lowercase()
                    .cmp(&other[column].to_lowercase())
            });
            if !ascending {
                rows.reverse();
            }
        }
        let chosen: Vec<String> = selection
            .read()
            .iter()
            .filter_map(|index| rows.get(*index))
            .map(|row| row[0].clone())
            .collect();
        let table = Table::new(
            tr!("text-substitutions"),
            [tr!("substitution-replace"), tr!("substitution-with")],
        )
        .rows(rows)
        .sort_order(sort)
        .selection(selection);
        let filled = !replace.read().trim().is_empty() && !with.read().is_empty();
        let all = settings.text_substitutions.clone();
        let kept = settings.text_substitutions.clone();
        let add = IconButton::new(Symbol::Plus, tr!("add-substitution"))
            .disabled(!filled)
            .on_press(move |_| {
                let (mut replace, mut with) = (replace, with);
                let mut added = all.clone();
                added.insert(replace.read().trim().to_owned(), with.read().clone());
                if keep(DOMAIN, "text-substitutions", toml_table(added)).is_ok() {
                    replace.set(String::new());
                    with.set(String::new());
                }
            });
        let remove = IconButton::new(Symbol::Minus, tr!("remove"))
            .disabled(chosen.is_empty())
            .on_press(move |_| {
                let mut selection = selection;
                let mut left = kept.clone();
                left.retain(|replaced, _| !chosen.contains(replaced));
                let _ = keep(DOMAIN, "text-substitutions", toml_table(left));
                selection.set(Vec::new());
            });
        VStack::new()
            .width(Size::px(SETTINGS_SHORTCUTS_WIDTH))
            .spacing(SPACE_2)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(table),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(add)
                    .child(remove)
                    .child(
                        TextField::new(replace, tr!("substitution-replace")).width(Size::flex(1.0)),
                    )
                    .child(TextField::new(with, tr!("substitution-with")).width(Size::flex(1.0))),
            )
            .child(done_row(self.open))
    }
}

fn toml_table(entries: std::collections::BTreeMap<String, String>) -> config::StoredValue {
    config::StoredValue::Table(
        entries
            .into_iter()
            .map(|(replaced, written)| (replaced, written.into()))
            .collect(),
    )
}
