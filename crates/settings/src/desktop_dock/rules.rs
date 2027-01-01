use std::collections::BTreeMap;

use bk::app::use_watched;
use bk::prelude::*;
use config::{LayoutRule, Offer, SpaceLayout, Tiling};
use ctdesign::{BUTTON, SPACE_2};
use design::SETTINGS_TILING_SHEET;
use torin::prelude::Content;

use super::tiling::layout_name;
use crate::controls::{choice_popup, done_button, embedded, saved, secondary, use_synced};
use crate::displays::display_name;
use crate::localize::tr;
use crate::notifications::SectionHeader;

const DESKTOPS: u32 = 16;

#[derive(Clone, PartialEq)]
pub struct Display {
    identity: String,
    name: String,
}

pub fn displays(offered: &BTreeMap<String, Offer>) -> Vec<Display> {
    offered
        .iter()
        .map(|(connector, offer)| Display {
            identity: offer.identity.clone(),
            name: display_name(offered, connector),
        })
        .collect()
}

fn name_of(identity: &str, displays: &[Display]) -> String {
    let known = displays.iter().find(|display| display.identity == identity);
    known.map_or_else(|| identity.to_owned(), |display| display.name.clone())
}

pub fn own_layouts(own: &[LayoutRule], displays: &[Display]) -> String {
    let own = own.iter().filter_map(|own| {
        Some(tr!(
            "tiling-own-layout",
            desktop = own.desktop?,
            display = name_of(own.display.as_deref()?, displays),
            layout = layout_name(own.layout)
        ))
    });
    own.collect::<Vec<_>>().join(", ")
}

pub fn summary(rules: &[LayoutRule], displays: &[Display]) -> String {
    let rules = rules.iter().map(|rule| {
        let display = match &rule.display {
            Some(identity) => name_of(identity, displays),
            None => tr!("tiling-rule-any-display").to_owned(),
        };
        let desktop = match rule.desktop {
            Some(desktop) => tr!("tiling-desktop", desktop = desktop),
            None => tr!("tiling-rule-all-domains").to_owned(),
        };
        let layout = layout_name(rule.layout);
        format!("{display}, {desktop}: {layout}")
    });
    match rules.len() {
        0 => tr!("tiling-rules-none").to_owned(),
        _ => rules.collect::<Vec<_>>().join(" · "),
    }
}

fn change(edit: impl FnOnce(&mut Vec<LayoutRule>)) -> std::io::Result<()> {
    let mut rules = Tiling::load().rules;
    edit(&mut rules);
    saved("the layout rules", Tiling::store_rules(&rules))
}

fn change_one(index: usize, edit: impl FnOnce(&mut LayoutRule)) -> std::io::Result<()> {
    change(|rules| {
        if let Some(rule) = rules.get_mut(index) {
            edit(rule);
        }
    })
}

#[derive(PartialEq)]
pub struct Rules {
    pub displays: Vec<Display>,
    pub open: State<bool>,
}

impl Component for Rules {
    fn render(&self) -> impl IntoElement {
        let tiling = use_watched(|| vec![config::domain_path(Tiling::DOMAIN)], Tiling::load);
        let tiling = tiling.read();
        let mut displays = self.displays.clone();
        for identity in tiling.rules.iter().filter_map(|rule| rule.display.clone()) {
            if !displays.iter().any(|display| display.identity == identity) {
                let name = identity.clone();
                displays.push(Display { identity, name });
            }
        }
        let section = Section::new().header(SectionHeader {
            title: tr!("tiling-rules"),
            description: tr!(
                "tiling-rules-detail",
                layout = layout_name(tiling.general())
            )
            .into(),
        });
        let section = match tiling.rules.is_empty() {
            true => section.row(Row::new(tr!("tiling-rules-empty"))),
            false => section.child(line(
                [
                    tr!("tiling-rule-display"),
                    tr!("tiling-rule-domain"),
                    tr!("tiling-layout"),
                ]
                .map(|title| secondary(title).font(CAPTION).into_element()),
                rect().width(Size::px(BUTTON.height)),
            )),
        };
        let section = tiling
            .rules
            .iter()
            .enumerate()
            .fold(section, |section, (index, rule)| {
                section.child(RuleLine {
                    index,
                    rule: rule.clone(),
                    displays: displays.clone(),
                })
            });
        let section = match tiling.desktops_are_numbered_by_rule() {
            true => section.footer(tr!("tiling-rules-keep-order")),
            false => section,
        };
        let add = Button::new(tr!("tiling-rules-add")).on_press(|_| {
            let _ = change(|rules| {
                rules.push(LayoutRule {
                    display: None,
                    desktop: None,
                    layout: SpaceLayout::MainAndStack,
                });
            });
        });
        let [width, height] = SETTINGS_TILING_SHEET;
        VStack::new()
            .width(Size::px(width))
            .spacing(SPACE_3)
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(height))
                    .child(embedded(Form::new().section(section))),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(add)
                    .child(Spacer::new())
                    .child(done_button(self.open)),
            )
    }
}

fn line(columns: [Element; 3], last: impl IntoElement + 'static) -> HStack {
    columns
        .into_iter()
        .fold(
            HStack::new()
                .width(Size::fill())
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(SPACE_2),
            |line, column| line.child(rect().width(Size::flex(1.0)).child(column)),
        )
        .child(last)
}

#[derive(PartialEq)]
struct RuleLine {
    index: usize,
    rule: LayoutRule,
    displays: Vec<Display>,
}

impl Component for RuleLine {
    fn render(&self) -> impl IntoElement {
        let (index, displays) = (self.index, self.displays.clone());
        let display = self.rule.display.as_ref().and_then(|own| {
            let known = displays.iter().position(|known| known.identity == *own)?;
            Some(known + 1)
        });
        let display = use_synced(display.unwrap_or_default(), move |chosen: usize| {
            let chosen = chosen
                .checked_sub(1)
                .map(|at| displays[at].identity.clone());
            change_one(index, |rule| rule.display = chosen)
        });
        let desktop = self.rule.desktop.unwrap_or_default() as usize;
        let desktop = use_synced(desktop, move |chosen: usize| {
            change_one(index, |rule| {
                rule.desktop = (chosen > 0).then_some(chosen as u32)
            })
        });
        let layout = choice_popup(
            tr!("tiling-layout"),
            SpaceLayout::ALL.map(|layout| (layout, layout_name(layout))),
            self.rule.layout,
            move |layout| change_one(index, |rule| rule.layout = layout),
        );
        let any_display =
            PopUpButton::new(tr!("tiling-rule-display"), display).item(tr!("tiling-rule-any"));
        let display = self.displays.iter().fold(any_display, |popup, display| {
            popup.item(display.name.clone())
        });
        let every_desktop =
            PopUpButton::new(tr!("tiling-rule-domain"), desktop).item(tr!("tiling-rule-all"));
        let desktop = (1..=DESKTOPS).fold(every_desktop, |popup, desktop| {
            popup.item(tr!("tiling-desktop", desktop = desktop))
        });
        line(
            [display, desktop, layout].map(|popup| popup.width(Size::fill()).into_element()),
            IconButton::new(Symbol::Minus, tr!("tiling-rule-remove")).on_press(move |_| {
                let _ = change(|rules| {
                    if index < rules.len() {
                        rules.remove(index);
                    }
                });
            }),
        )
    }
}
