use std::collections::BTreeMap;

use bk::menu::MenuIcon;
use bk::prelude::*;
use bk::styles::IconButtonStyle;
use config::{ChosenBy, LayoutRule, MAX_DESKTOPS, Offer, SpaceLayout, Tiling};
use ctdesign::SPACE_2;
use torin::prelude::Content;

use super::apps;
use super::tiling::layout_name;
use crate::controls::{keep, saved, secondary, use_synced};
use crate::displays::display_name;
use crate::localize::tr;
use crate::notifications::SectionHeader;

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

pub fn form(tiling: &Tiling, displays: &[Display]) -> Form {
    let form = Form::new().section(domains(tiling, displays));
    let form = match tiling.chosen_by {
        ChosenBy::Rules => form.section(under_the_card(
            Button::new(tr!("tiling-rules-add")).on_press(|_| {
                let _ = change(|rules| {
                    rules.push(LayoutRule {
                        display: None,
                        desktop: None,
                        layout: SpaceLayout::MainAndStack,
                    });
                });
            }),
        )),
        _ => form,
    };
    form.section(apps::section(tiling))
        .section(under_the_card(apps::add_button()))
}

fn under_the_card(button: impl IntoElement + 'static) -> Section {
    Section::new().header(HStack::new().child(button).child(Spacer::new()))
}

fn domains(tiling: &Tiling, displays: &[Display]) -> Section {
    let section = Section::new().header(SectionHeader {
        title: tr!("tiling-rules-domains"),
        description: tr!(
            "tiling-rules-detail",
            layout = layout_name(tiling.general())
        )
        .into(),
    });
    if tiling.chosen_by != ChosenBy::Rules {
        let use_rules = Button::new(tr!("tiling-rules-use")).on_press(|_| {
            let _ = keep(Tiling::DOMAIN, "chosen-by", "rules");
        });
        return section.row(Row::new(tr!("tiling-rules-not-used")).control(use_rules));
    }
    if tiling.rules.is_empty() {
        return section.row(Row::new(tr!("tiling-rules-empty")));
    }
    let mut displays = displays.to_vec();
    for identity in tiling.rules.iter().filter_map(|rule| rule.display.clone()) {
        if !displays.iter().any(|display| display.identity == identity) {
            let name = identity.clone();
            displays.push(Display { identity, name });
        }
    }
    let titles = [
        tr!("tiling-rule-display"),
        tr!("tiling-rule-domain"),
        tr!("tiling-layout"),
    ];
    let section = section.child(line(
        titles.map(|title| secondary(title).font(CAPTION).into_element()),
        rect().width(Size::px(IconButtonStyle::tengen().size.0)),
    ));
    let rules = tiling.rules.iter().enumerate();
    let section = section.children(rules.map(|(index, rule)| RuleLine {
        index,
        rule: rule.clone(),
        displays: displays.clone(),
    }));
    match tiling.desktops_are_numbered_by_rule() {
        true => section.footer(tr!("tiling-rules-keep-order")),
        false => section,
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
        let layout = use_synced(self.rule.layout as usize, move |chosen: usize| {
            change_one(index, |rule| rule.layout = SpaceLayout::ALL[chosen])
        });
        let ink = bk::theme::resolved().menu.fg.to_hex();
        let layout = SpaceLayout::ALL.into_iter().fold(
            PopUpButton::new(tr!("tiling-layout"), layout),
            |popup, layout| {
                let drawing = layout.symbol().replace("currentColor", &ink);
                popup.icon_item(layout_name(layout), MenuIcon::svg(drawing))
            },
        );
        let any_display =
            PopUpButton::new(tr!("tiling-rule-display"), display).item(tr!("tiling-rule-any"));
        let display = self.displays.iter().fold(any_display, |popup, display| {
            popup.item(display.name.clone())
        });
        let every_desktop =
            PopUpButton::new(tr!("tiling-rule-domain"), desktop).item(tr!("tiling-rule-all"));
        let desktop = (1..=MAX_DESKTOPS as u32).fold(every_desktop, |popup, desktop| {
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
