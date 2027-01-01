use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use config::{ChosenBy, LayoutRule, MAIN_WIDTHS, MenuBar, NewWindows, SpaceLayout, Tiling};
use ctdesign::{SETTINGS, SIDEBAR};
use design::SETTINGS_LAYOUT_CARD;
use torin::prelude::Position;

use super::rules::{self, Display};
use super::{RULES_PAGE, TILING_PAGE, choice, switch};
use crate::controls::{BLACK, StoredSwitch, keep, tile_around, use_synced, with_value};
use crate::localize::tr;

const DOMAIN: &str = Tiling::DOMAIN;
const MENU_BAR: &str = "menubar";
const TILED: [SpaceLayout; 8] = {
    let [_, tiled @ ..] = SpaceLayout::ALL;
    tiled
};
const CARDS_PER_LINE: usize = TILED.len() / 2;
const DRAWINGS: [&[u8]; TILED.len()] = [
    include_bytes!("../symbols/layout-main-and-stack.svg"),
    include_bytes!("../symbols/layout-columns.svg"),
    include_bytes!("../symbols/layout-grid.svg"),
    include_bytes!("../symbols/layout-spiral.svg"),
    include_bytes!("../symbols/layout-ribbon.svg"),
    include_bytes!("../symbols/layout-tabs.svg"),
    include_bytes!("../symbols/layout-floating-tabs.svg"),
    include_bytes!("../symbols/layout-one-at-a-time.svg"),
];

pub fn layout_name(layout: SpaceLayout) -> &'static str {
    match layout {
        SpaceLayout::Floating => tr!("layout-floating"),
        SpaceLayout::MainAndStack => tr!("layout-main-and-stack"),
        SpaceLayout::Columns => tr!("layout-columns"),
        SpaceLayout::Grid => tr!("layout-grid"),
        SpaceLayout::Spiral => tr!("layout-spiral"),
        SpaceLayout::Ribbon => tr!("layout-ribbon"),
        SpaceLayout::Tabs => tr!("layout-tabs"),
        SpaceLayout::FloatingTabs => tr!("layout-floating-tabs"),
        SpaceLayout::OneAtATime => tr!("layout-one-at-a-time"),
    }
}

fn exceptions(tiling: &Tiling) -> &[LayoutRule] {
    match tiling.chosen_by {
        ChosenBy::General => &[],
        ChosenBy::Individual => &tiling.own_layouts,
        ChosenBy::Rules => &tiling.rules,
    }
}

pub fn in_use(tiling: &Tiling, wanted: impl Fn(SpaceLayout) -> bool) -> bool {
    wanted(tiling.general()) || exceptions(tiling).iter().any(|own| wanted(own.layout))
}

pub fn every_window_has_its_place(tiling: &Tiling) -> bool {
    !in_use(tiling, |layout| {
        matches!(layout, SpaceLayout::Floating | SpaceLayout::FloatingTabs)
    })
}

pub fn tile() -> Element {
    let drawing = SpaceLayout::MainAndStack.symbol().as_bytes();
    let side = SIDEBAR.app_icon as f32;
    tile_around(drawing, (side, side), BLACK)
}

pub fn sections(form: Form, tiling: &Tiling, displays: &[Display]) -> Form {
    let in_menu_bar = use_watched(
        || vec![config::domain_path(MENU_BAR)],
        || MenuBar::load().tiling,
    );
    let automatic = switch(
        DOMAIN,
        "automatic",
        tr!("tiling-automatic"),
        tiling.automatic,
    );
    let in_menu_bar = InMenuBar(*in_menu_bar.read());
    let form = form.section(
        Section::titled(tr!("tiling"))
            .row(automatic.detail(tr!("tiling-automatic-detail")))
            .row(
                Row::new(tr!("tiling-in-menu-bar"))
                    .icon(tile())
                    .control(in_menu_bar),
            ),
    );
    match tiling.automatic {
        true => form
            .section(arrangement(tiling))
            .section(domains(tiling, displays)),
        false => form,
    }
}

pub fn hidden_topics(tiling: &Tiling) -> Vec<&'static str> {
    match tiling.automatic {
        true => Vec::new(),
        false => vec![
            tr!("tiling-layout"),
            tr!("tiling-main-width"),
            tr!("tiling-new-windows"),
            tr!("tiling-chosen-by"),
        ],
    }
}

fn arrangement(tiling: &Tiling) -> Section {
    let tabs = in_use(tiling, |layout| layout == SpaceLayout::Tabs);
    let has_main = in_use(tiling, |layout| layout == SpaceLayout::MainAndStack)
        || tabs && tiling.main_beside_tabs;
    let covered = match (tiling.chosen_by, exceptions(tiling).is_empty()) {
        (ChosenBy::Rules, _) => tr!("tiling-layout-without-rule"),
        (_, false) => tr!("tiling-layout-without-own"),
        (_, true) => tr!("tiling-layout-for-all"),
    };
    let mut section = Section::new().row(
        Row::new(tr!("tiling-layout"))
            .detail(covered)
            .stacked()
            .control(LayoutCards {
                chosen: tiling.layout,
            }),
    );
    if tabs {
        section = section.row(switch(
            DOMAIN,
            "main-beside-tabs",
            tr!("tiling-main-beside-tabs"),
            tiling.main_beside_tabs,
        ));
    }
    if has_main {
        section = section.row(Row::new(tr!("tiling-main-width")).control(MainWidth {
            width: tiling.main_width,
        }));
    }
    section.row(choice(
        DOMAIN,
        "new-windows",
        tr!("tiling-new-windows"),
        tiling.new_windows,
        vec![
            (
                NewWindows::AtTheEnd,
                "at-the-end",
                tr!("tiling-new-at-the-end"),
            ),
            (NewWindows::AsMain, "as-main", tr!("tiling-new-as-main")),
            (
                NewWindows::AfterActive,
                "after-active",
                tr!("tiling-new-after-active"),
            ),
        ],
    ))
}

fn domains(tiling: &Tiling, displays: &[Display]) -> Section {
    let detail = match tiling.chosen_by {
        ChosenBy::General => tr!("tiling-chosen-by-general-detail").to_owned(),
        ChosenBy::Individual => match rules::own_layouts(&tiling.own_layouts, displays) {
            own if own.is_empty() => tr!("tiling-chosen-by-individual-detail").to_owned(),
            own => format!(
                "{} {}",
                tr!("tiling-chosen-by-individual-detail"),
                tr!("tiling-own-layouts", layouts = own)
            ),
        },
        ChosenBy::Rules => tr!("tiling-chosen-by-rules-detail").to_owned(),
    };
    let chosen_by = choice(
        DOMAIN,
        "chosen-by",
        tr!("tiling-chosen-by"),
        tiling.chosen_by,
        vec![
            (
                ChosenBy::General,
                "general",
                tr!("tiling-chosen-by-general"),
            ),
            (
                ChosenBy::Individual,
                "individual",
                tr!("tiling-chosen-by-individual"),
            ),
            (ChosenBy::Rules, "rules", tr!("tiling-chosen-by-rules")),
        ],
    );
    let section = Section::new().row(chosen_by.detail(detail));
    section
        .row(Row::page(tr!("tiling-rules"), RULES_PAGE).detail(tr!("tiling-rules-about")))
        .row(Row::page(tr!("tiling-more"), TILING_PAGE).detail(tr!("tiling-more-detail")))
}

#[derive(PartialEq)]
struct InMenuBar(bool);

impl Component for InMenuBar {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        HStack::new()
            .spacing(SPACE_3)
            .child(
                Button::new(tr!("tiling-menu-bar-settings"))
                    .style(ButtonStyle::link)
                    .on_press(move |_| {
                        if let Some(link) = link {
                            link.open(MENU_BAR);
                        }
                    }),
            )
            .child(StoredSwitch {
                domain: MENU_BAR,
                key: "tiling",
                label: tr!("tiling-in-menu-bar"),
                on: self.0,
            })
    }
}

#[derive(PartialEq)]
struct LayoutCards {
    chosen: SpaceLayout,
}

impl Component for LayoutCards {
    fn render(&self) -> impl IntoElement {
        let current = TILED.iter().position(|layout| *layout == self.chosen);
        let selection = use_synced(current.unwrap_or_default(), |index: usize| {
            keep(DOMAIN, "layout", TILED[index].key())
        });
        let chosen = *selection.read();
        let (width, height) = SETTINGS_LAYOUT_CARD.into();
        let gaps = SETTINGS.card_gap as f32 * (CARDS_PER_LINE - 1) as f32;
        let cards = ChoiceCards::new(tr!("tiling-layout"), selection)
            .style(move |style| ChoiceCardsStyle {
                card_size: (width, height),
                card_border: None,
                wraps: true,
                ..style
            })
            .width(Size::px(width * CARDS_PER_LINE as f32 + gaps));
        TILED
            .iter()
            .zip(DRAWINGS)
            .enumerate()
            .fold(cards, |cards, (index, (layout, drawing))| {
                let ink = match index == chosen {
                    true => bk::theme::resolved().control_accent,
                    false => Palette::current().secondary_label,
                };
                let drawing = Image::data(drawing)
                    .rendering_mode(TemplateRenderingMode::Template)
                    .frame(width, width)
                    .color(ink);
                let centered = Position::new_absolute().top((height - width) / 2.0);
                cards.option(
                    layout_name(*layout),
                    rect()
                        .expanded()
                        .background_style(ShapeStyle::Role(Role::SystemFill))
                        .child(rect().position(centered).child(drawing)),
                )
            })
    }
}

#[derive(PartialEq)]
struct MainWidth {
    width: f32,
}

impl Component for MainWidth {
    fn render(&self) -> impl IntoElement {
        let percent = use_synced((self.width * 100.0).round(), |percent: f32| {
            keep(DOMAIN, "main-width", f64::from(percent.round()) / 100.0)
        });
        let shown = tr!("percent", value = format!("{:.0}", *percent.read()));
        let (narrowest, widest) = MAIN_WIDTHS.into_inner();
        let slider = Slider::new(tr!("tiling-main-width"), percent)
            .range(narrowest * 100.0..=widest * 100.0);
        with_value(slider, shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(chosen_by: ChosenBy, automatic: bool, own: SpaceLayout) -> Tiling {
        let own = vec![LayoutRule {
            display: None,
            desktop: Some(2),
            layout: own,
        }];
        Tiling {
            automatic,
            chosen_by,
            own_layouts: own.clone(),
            rules: own,
            ..Tiling::default()
        }
    }

    #[test]
    fn windows_lose_the_drag_to_an_edge_only_while_no_domain_lets_them_float() {
        use ChosenBy::{General, Individual, Rules};
        use SpaceLayout::{Columns, Floating, FloatingTabs};
        assert!(every_window_has_its_place(&with(General, true, Floating)));
        assert!(!every_window_has_its_place(&with(General, false, Columns)));
        for chosen_by in [Individual, Rules] {
            assert!(every_window_has_its_place(&with(chosen_by, true, Columns)));
            assert!(!every_window_has_its_place(&with(
                chosen_by, true, Floating
            )));
            assert!(!every_window_has_its_place(&with(
                chosen_by,
                true,
                FloatingTabs
            )));
            assert!(!every_window_has_its_place(&with(
                chosen_by, false, Columns
            )));
        }
    }
}
