use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    DOCK_ICON_SIZES, DimWidgets, Dock, DoubleClickAction, MinimizeEffect, Orientation, Tiling,
    Widgets,
};

use crate::controls::{BLACK, StoredChoice, StoredSwitch, keep, slider_pair, use_synced};
use crate::localize::tr;

mod edges;

const DOMAIN: &str = "dock";
const WIDGETS: &str = "widgets";

fn switch(domain: &'static str, key: &'static str, label: &'static str, on: bool) -> Row {
    Row::new(label).control(StoredSwitch {
        domain,
        key,
        label,
        on,
    })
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

pub fn pane() -> Pane {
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
        .section(widgets_section())
        .section(
            Section::titled(tr!("windows"))
                .row(switch(
                    DOMAIN,
                    "tile-by-edge-drag",
                    tr!("tile-by-edge-drag"),
                    dock.tile_by_edge_drag,
                ))
                .row(switch(
                    DOMAIN,
                    "tile-by-menu-bar-drag",
                    tr!("tile-by-menu-bar-drag"),
                    dock.tile_by_menu_bar_drag,
                ))
                .row(switch(
                    DOMAIN,
                    "tile-by-option-drag",
                    match bk::theme::resolved().mac_key_labels {
                        true => tr!("tile-by-option-drag"),
                        false => tr!("tile-by-option-drag-generic"),
                    },
                    dock.tile_by_option_drag,
                )),
        )
        .section(edges::frame_section());
    let form = edges::expansion_sections(form, &dock, tiling.desktops_are_numbered_by_rule());
    Pane::new(
        "desktop-dock",
        tr!("desktop-and-dock"),
        Symbol::MenubarDockRectangle,
        BLACK,
        form,
    )
}
