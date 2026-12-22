use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{DOCK_ICON_SIZES, Dock, DoubleClickAction, MinimizeEffect, Orientation};

use crate::controls::{BLACK, StoredChoice, StoredSwitch, keep, use_synced};
use crate::localize::tr;

const DOMAIN: &str = "dock";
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

pub fn pane() -> Pane {
    let dock = use_watched(|| vec![malaysia_config::domain_path(DOMAIN)], Dock::load);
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
    let column = |title: &'static str, slider: Slider| {
        VStack::new()
            .width(Size::flex(1.0))
            .cross_align(Alignment::Start)
            .spacing(SPACE_1)
            .child(Text::new(title))
            .child(slider)
    };
    let sizes = HStack::new()
        .width(Size::fill())
        .spacing(SPACE_4)
        .padding(SPACE_3)
        .child(column(
            tr!("dock-size"),
            Slider::new(tr!("dock-size"), size)
                .range(DOCK_ICON_SIZES)
                .labels(&[tr!("dock-small"), tr!("dock-large")]),
        ))
        .child(column(
            tr!("magnification"),
            Slider::new(tr!("magnification"), magnification)
                .range(DOCK_ICON_SIZES)
                .labels(&[tr!("magnification-off-small"), tr!("dock-large")]),
        ));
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
