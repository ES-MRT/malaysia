use std::collections::BTreeMap;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    DOCK_ICON_SIZES, DimWidgets, Dock, DoubleClickAction, MinimizeEffect, Offer, Orientation,
    Tiling, Widgets,
};
use design::SETTINGS_TILING_SHEET;

use crate::controls::{
    BLACK, StoredChoice, StoredSwitch, done_button, embedded, keep, slider_pair, use_synced,
};
use crate::localize::tr;

mod apps;
mod edges;
mod more;
mod rules;
mod stage;
mod tiling;

pub use tiling::tile as tiling_tile;

const DOMAIN: &str = "dock";
const WIDGETS: &str = "widgets";
const TILING_PAGE: &str = "desktop-dock-tiling";
const RULES_PAGE: &str = "desktop-dock-tiling-rules";

fn switch(domain: &'static str, key: &'static str, label: &'static str, on: bool) -> Row {
    switch_unless(false, domain, key, label, on)
}

fn switch_unless(
    disabled: bool,
    domain: &'static str,
    key: &'static str,
    label: &'static str,
    on: bool,
) -> Row {
    let switch = StoredSwitch {
        domain,
        key,
        label,
        on,
    };
    Row::new(label).control(switch.disabled(disabled))
}

fn choice<T: PartialEq>(
    domain: &'static str,
    key: &'static str,
    label: &'static str,
    current: T,
    choices: Vec<(T, &'static str, &'static str)>,
) -> Row {
    let chosen = choices.iter().position(|(value, ..)| *value == current);
    Row::new(label).control(StoredChoice {
        domain,
        key,
        label,
        choices: choices
            .into_iter()
            .map(|(_, value, label)| (value, label))
            .collect(),
        chosen: chosen.unwrap_or_default(),
    })
}

fn list_sheet(list: Section, add: Button, open: State<bool>) -> VStack {
    let [width, height] = SETTINGS_TILING_SHEET;
    VStack::new()
        .width(Size::px(width))
        .spacing(SPACE_3)
        .child(
            ScrollView::new()
                .width(Size::fill())
                .height(Size::px(height))
                .child(embedded(Form::new().section(list))),
        )
        .child(
            HStack::new()
                .width(Size::fill())
                .child(add)
                .child(Spacer::new())
                .child(done_button(open)),
        )
}

fn widgets_section() -> Section {
    let widgets = use_watched(|| vec![config::domain_path(WIDGETS)], Widgets::load);
    let (on, dim) = {
        let widgets = widgets.read();
        (widgets.on_desktop, widgets.dim)
    };
    Section::titled(tr!("widgets"))
        .row(switch(WIDGETS, "on-desktop", tr!("widgets-on-desktop"), on))
        .row(choice(
            WIDGETS,
            "dim",
            tr!("widgets-dim"),
            dim,
            vec![
                (
                    DimWidgets::Automatically,
                    "automatically",
                    tr!("widgets-dim-automatically"),
                ),
                (DimWidgets::Always, "always", tr!("widgets-dim-always")),
                (DimWidgets::Never, "never", tr!("widgets-dim-never")),
            ],
        ))
}

fn windows_section(dock: &Dock, tiling: &Tiling) -> Section {
    let no_need = tiling::every_window_has_its_place(tiling);
    let by_option = match bk::theme::resolved().mac_key_labels {
        true => tr!("tile-by-option-drag"),
        false => tr!("tile-by-option-drag-generic"),
    };
    let section = [
        (
            "tile-by-edge-drag",
            tr!("tile-by-edge-drag"),
            dock.tile_by_edge_drag,
        ),
        (
            "tile-by-menu-bar-drag",
            tr!("tile-by-menu-bar-drag"),
            dock.tile_by_menu_bar_drag,
        ),
        ("tile-by-option-drag", by_option, dock.tile_by_option_drag),
    ]
    .into_iter()
    .fold(
        Section::titled(tr!("windows")),
        |section, (key, label, on)| section.row(switch_unless(no_need, DOMAIN, key, label, on)),
    );
    match no_need {
        true => section.footer(tr!("tiling-drags-not-needed")),
        false => section,
    }
}

pub fn pane(offered: &BTreeMap<String, Offer>) -> Pane {
    let dock = use_watched(|| vec![config::domain_path(DOMAIN)], Dock::load);
    let dock = dock.read().clone();
    let tiling = use_watched(|| vec![config::domain_path(Tiling::DOMAIN)], Tiling::load);
    let tiling = tiling.read().clone();
    let size = use_synced(dock.tilesize, |size: f32| keep(DOMAIN, "tilesize", size));
    let magnified = match dock.magnification {
        true => dock.largesize,
        false => *DOCK_ICON_SIZES.start(),
    };
    let magnification = use_synced(magnified, |size: f32| {
        let on = size > *DOCK_ICON_SIZES.start();
        keep(DOMAIN, "magnification", on)?;
        match on {
            true => keep(DOMAIN, "largesize", size),
            false => Ok(()),
        }
    });
    let sizes = slider_pair(
        (
            tr!("dock-size"),
            Slider::new(tr!("dock-size"), size)
                .range(DOCK_ICON_SIZES)
                .labels(&[tr!("dock-small"), tr!("dock-large")]),
        ),
        (
            tr!("magnification"),
            Slider::new(tr!("magnification"), magnification)
                .range(DOCK_ICON_SIZES)
                .labels(&[tr!("magnification-off-small"), tr!("dock-large")]),
        ),
    );
    let form = Form::new()
        .section(Section::titled(tr!("dock")).illustration(sizes))
        .section(
            Section::new()
                .row(choice(
                    DOMAIN,
                    "orientation",
                    tr!("dock-position"),
                    dock.orientation,
                    vec![
                        (Orientation::Left, "left", tr!("dock-left")),
                        (Orientation::Bottom, "bottom", tr!("dock-bottom")),
                        (Orientation::Right, "right", tr!("dock-right")),
                    ],
                ))
                .row(choice(
                    DOMAIN,
                    "mineffect",
                    tr!("minimize-using"),
                    dock.minimize_effect,
                    vec![
                        (MinimizeEffect::Genie, "genie", tr!("genie-effect")),
                        (MinimizeEffect::Scale, "scale", tr!("scale-effect")),
                    ],
                ))
                .row(choice(
                    DOMAIN,
                    "action-on-double-click",
                    tr!("double-click-title-bar"),
                    dock.action_on_double_click,
                    vec![
                        (DoubleClickAction::Zoom, "zoom", tr!("double-click-zoom")),
                        (
                            DoubleClickAction::Minimize,
                            "minimize",
                            tr!("double-click-minimize"),
                        ),
                        (DoubleClickAction::None, "none", tr!("double-click-nothing")),
                    ],
                ))
                .row(switch(
                    DOMAIN,
                    "minimize-to-application",
                    tr!("minimize-into-application"),
                    dock.minimize_to_application,
                )),
        )
        .section(
            Section::new()
                .row(switch(
                    DOMAIN,
                    "autohide",
                    tr!("dock-autohide"),
                    dock.autohide,
                ))
                .row(switch(
                    DOMAIN,
                    "launchanim",
                    tr!("animate-opening"),
                    dock.launchanim,
                ))
                .row(switch(
                    DOMAIN,
                    "show-process-indicators",
                    tr!("show-indicators"),
                    dock.show_process_indicators,
                ))
                .row(switch(
                    DOMAIN,
                    "show-recents",
                    tr!("show-recents"),
                    dock.show_recents,
                )),
        )
        .section(stage::section())
        .section(widgets_section());
    let displays = rules::displays(offered);
    let form = tiling::sections(
        form.section(windows_section(&dock, &tiling)),
        &tiling,
        &displays,
    )
    .section(edges::frame_section());
    let form = edges::expansion_sections(form, &dock, tiling.desktops_are_numbered_by_rule());
    let pane = Pane::new(
        "desktop-dock",
        tr!("desktop-and-dock"),
        Symbol::MenubarDockRectangle,
        BLACK,
        form,
    );
    let pane = pane.page(Pane::new(
        TILING_PAGE,
        tr!("tiling-more"),
        Symbol::MenubarDockRectangle,
        BLACK,
        more::form(&tiling),
    ));
    let rules = Pane::new(
        RULES_PAGE,
        tr!("tiling-rules"),
        Symbol::MenubarDockRectangle,
        BLACK,
        rules::form(&tiling, &displays),
    );
    let pane = pane.page(apps::pages(rules, &tiling));
    tiling::hidden_topics(&tiling)
        .into_iter()
        .fold(pane, Pane::topic)
}
