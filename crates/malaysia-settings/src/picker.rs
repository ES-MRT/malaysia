use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use malaysia_design::{SETTINGS_PICKER_HEIGHT, SETTINGS_PICKER_WIDTH};

use crate::localize::tr;

#[derive(PartialEq)]
pub struct Picker {
    pub title: &'static str,
    pub choices: Vec<String>,
    pub chosen: Option<usize>,
    pub open: State<bool>,
    pub on_pick: Callback<usize, ()>,
}

fn matching(choices: &[String], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| choice.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect()
}

impl Component for Picker {
    fn render(&self) -> impl IntoElement {
        let query = use_state(String::new);
        let mut picked = use_state(|| self.chosen);
        let shown = matching(&self.choices, &query.read());
        let mut open = self.open;
        let on_pick = self.on_pick.clone();
        VStack::new()
            .width(Size::px(SETTINGS_PICKER_WIDTH))
            .spacing(SPACE_3)
            .cross_align(Alignment::Start)
            .child(Text::new(self.title).font(HEADLINE))
            .child(SearchField::new(query, tr!("search")).auto_focus(true))
            .child(Matches {
                title: self.title,
                choices: shown
                    .into_iter()
                    .map(|index| (index, self.choices[index].clone()))
                    .collect(),
                picked,
            })
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("choose"),
                    move |_| {
                        if let Some(index) = picked.take() {
                            on_pick.call(index);
                        }
                        open.set(false);
                    },
                )
                .confirm_disabled(picked.read().is_none()),
            )
    }
}

#[derive(PartialEq)]
struct Matches {
    title: &'static str,
    choices: Vec<(usize, String)>,
    picked: State<Option<usize>>,
}

impl Component for Matches {
    fn render(&self) -> impl IntoElement {
        let mut picked = self.picked;
        let positions: Vec<usize> = self.choices.iter().map(|(index, _)| *index).collect();
        let place = |positions: &[usize], picked: Option<usize>| {
            Vec::from_iter(positions.iter().position(|index| Some(*index) == picked))
        };
        let mut listed = use_state(|| positions.clone());
        let mut selection = use_state(|| place(&positions, *picked.peek()));
        if *listed.peek() != positions {
            selection.set(place(&positions, *picked.peek()));
            listed.set(positions);
        }
        use_side_effect(move || {
            let chosen = selection.read().first().copied();
            if let Some(index) = chosen.and_then(|row| listed.peek().get(row).copied()) {
                picked.set_if_modified(Some(index));
            }
        });
        List::new(
            self.title,
            self.choices.iter().map(|(_, name)| name.clone()).collect(),
        )
        .style(|_| TableStyle::bordered_list())
        .selection(selection)
        .width(Size::fill())
        .height(Size::px(SETTINGS_PICKER_HEIGHT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_keeps_the_place_each_match_has_in_the_whole_list() {
        let zones = ["America/Bogota", "America/Santo Domingo", "Asia/Tokyo"].map(str::to_owned);
        assert_eq!(matching(&zones, " santo"), [1]);
        assert_eq!(matching(&zones, "a"), [0, 1, 2]);
        assert_eq!(matching(&zones, "x"), Vec::<usize>::new());
    }
}
