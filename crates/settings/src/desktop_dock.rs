use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    DOCK_ICON_SIZES, DimWidgets, Dock, DoubleClickAction, MinimizeEffect, Orientation, Widgets,
};

use crate::controls::{BLACK, StoredChoice, StoredSwitch, keep, slider_pair, use_synced};
use crate::localize::tr;

const DOMAIN: &str = "dock";
const WIDGETS: &str = "widgets";
const ORIENTATIONS: [(Orientation, &str); 3] = [
    (Orientation::Left, "left"),
    (Orientation::Bottom, "bottom"),
    (Orientation::Right, "right"),
];
const EFFECTS: [(MinimizeEffect, &str); 2] = [
    (MinimizeEffect::Genie, "genie"),
    (MinimizeEffect::Scale, "scale"),
];
const DOUBLE_CLICK_ACTIONS: [(DoubleClickAction, &str); 3] = [
    (DoubleClickAction::Zoom, "zoom"),
    (DoubleClickAction::Minimize, "minimize"),
    (DoubleClickAction::None, "none"),
];

const DIMS: [(DimWidgets, &str); 3] = [
    (DimWidgets::Automatically, "automatically"),
    (DimWidgets::Always, "always"),
    (DimWidgets::Never, "never"),
];

fn widgets_section() -> Section {
    let widgets = use_watched(|| vec![config::domain_path(WIDGETS)], Widgets::load);
    let (on, dim) = {
        let widgets = widgets.read();
        (widgets.on_desktop, widgets.dim)
    };
    Section::titled(tr!("widgets"))
        .row(Row::new(tr!("widgets-on-desktop")).control(StoredSwitch {
            domain: WIDGETS,
            key: "on-desktop",
            label: tr!("widgets-on-desktop"),
            on,
        }))
        .row(Row::new(tr!("widgets-dim")).control(StoredChoice {
            domain: WIDGETS,
            key: "dim",
            label: tr!("widgets-dim"),
            choices: vec![
                (DIMS[0].1, tr!("widgets-dim-automatically")),
                (DIMS[1].1, tr!("widgets-dim-always")),
                (DIMS[2].1, tr!("widgets-dim-never")),
            ],
            chosen: DIMS.iter().position(|(each, _)| *each == dim).unwrap_or(0),
        }))
}

pub fn pane() -> Pane {
    let dock = use_watched(|| vec![config::domain_path(DOMAIN)], Dock::load);
    let dock = dock.read().clone();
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
    let switch = |key: &'static str, label: &'static str, on: bool| {
        Row::new(label).control(StoredSwitch {
            domain: DOMAIN,
            key,
            label,
            on,
        })
    };
    let choice = |key: &'static str, label: &'static str, choices, chosen| {
        Row::new(label).control(StoredChoice {
            domain: DOMAIN,
            key,
            label,
            choices,
            chosen,
        })
    };
    let orientation = ORIENTATIONS
        .iter()
        .position(|(orientation, _)| *orientation == dock.orientation)
        .unwrap_or(1);
    let effect = EFFECTS
        .iter()
        .position(|(effect, _)| *effect == dock.minimize_effect)
        .unwrap_or(0);
    let double_click = DOUBLE_CLICK_ACTIONS
        .iter()
        .position(|(action, _)| *action == dock.action_on_double_click)
        .unwrap_or(0);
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
                    "orientation",
                    tr!("dock-position"),
                    vec![
                        (ORIENTATIONS[0].1, tr!("dock-left")),
                        (ORIENTATIONS[1].1, tr!("dock-bottom")),
                        (ORIENTATIONS[2].1, tr!("dock-right")),
                    ],
                    orientation,
                ))
                .row(choice(
                    "mineffect",
                    tr!("minimize-using"),
                    vec![
                        (EFFECTS[0].1, tr!("genie-effect")),
                        (EFFECTS[1].1, tr!("scale-effect")),
                    ],
                    effect,
                ))
                .row(choice(
                    "action-on-double-click",
                    tr!("double-click-title-bar"),
                    vec![
                        (DOUBLE_CLICK_ACTIONS[0].1, tr!("double-click-zoom")),
                        (DOUBLE_CLICK_ACTIONS[1].1, tr!("double-click-minimize")),
                        (DOUBLE_CLICK_ACTIONS[2].1, tr!("double-click-nothing")),
                    ],
                    double_click,
                ))
                .row(switch(
                    "minimize-to-application",
                    tr!("minimize-into-application"),
                    dock.minimize_to_application,
                )),
        )
        .section(
            Section::new()
                .row(switch("autohide", tr!("dock-autohide"), dock.autohide))
                .row(switch(
                    "launchanim",
                    tr!("animate-opening"),
                    dock.launchanim,
                ))
                .row(switch(
                    "show-process-indicators",
                    tr!("show-indicators"),
                    dock.show_process_indicators,
                ))
                .row(switch(
                    "show-recents",
                    tr!("show-recents"),
                    dock.show_recents,
                )),
        )
        .section(widgets_section())
        .section(
            Section::titled(tr!("windows"))
                .row(switch(
                    "tile-by-edge-drag",
                    tr!("tile-by-edge-drag"),
                    dock.tile_by_edge_drag,
                ))
                .row(switch(
                    "tile-by-menu-bar-drag",
                    tr!("tile-by-menu-bar-drag"),
                    dock.tile_by_menu_bar_drag,
                ))
                .row(switch(
                    "tile-by-option-drag",
                    match bk::theme::resolved().mac_key_labels {
                        true => tr!("tile-by-option-drag"),
                        false => tr!("tile-by-option-drag-generic"),
                    },
                    dock.tile_by_option_drag,
                )),
        )
        .section(
            Section::titled(tr!("mission-control"))
                .row(switch("mru-spaces", tr!("mru-spaces"), dock.mru_spaces))
                .row(switch(
                    "switch-on-activate",
                    tr!("switch-on-activate"),
                    dock.switch_on_activate,
                ))
                .row(switch(
                    "top-window-drag",
                    tr!("top-window-drag"),
                    dock.top_window_drag,
                ))
                .row(switch(
                    "separate-spaces",
                    tr!("separate-spaces"),
                    dock.separate_spaces,
                )),
        );
    Pane::new(
        "desktop-dock",
        tr!("desktop-and-dock"),
        Symbol::MenubarDockRectangle,
        BLACK,
        form,
    )
}
