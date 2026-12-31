use std::time::Duration;

use config::GameControllers;
use services::gamepads::{Battery, battery, listed};
use services::poll::changes_in;

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::Row;

const DEVICES: &str = "/dev/input";
const LOOK_AGAIN: Duration = Duration::from_secs(5);
const GLYPH: &str = include_str!("symbols/bar-controller-battery.svg");
const LEVEL_FROM: f32 = 2.0;
const LEVEL_SPAN: f32 = 18.0;

#[derive(Clone, PartialEq)]
pub(super) struct Charged {
    name: String,
    battery: Battery,
}

pub(super) fn follow() -> impl FnMut() + Send + 'static {
    let mut plugged = changes_in(vec![DEVICES.into()]);
    move || match listed().is_empty() {
        true => plugged(),
        false => std::thread::sleep(LOOK_AGAIN),
    }
}

pub(super) fn charged() -> Vec<Charged> {
    if !GameControllers::load().battery_in_menu_bar {
        return Vec::new();
    }
    listed()
        .iter()
        .filter_map(|controller| {
            Some(Charged {
                name: controller.name().to_owned(),
                battery: battery(controller)?,
            })
        })
        .collect()
}

pub(super) fn glyph(charged: &[Charged]) -> Option<Glyph> {
    let lowest = charged
        .iter()
        .map(|charged| charged.battery.percentage)
        .min()?;
    let level = LEVEL_FROM + LEVEL_SPAN * f32::from(lowest.min(100)) / 100.0;
    let svg = GLYPH.replace("LEVEL", &format!("{level:.2}"));
    Some(Glyph::Bar(svg.into_bytes().into()))
}

pub(super) fn rows(charged: &[Charged]) -> Vec<Row> {
    let mut rows: Vec<Row> = charged
        .iter()
        .map(|charged| {
            Row::Heading(
                charged.name.clone(),
                format!("{}%", charged.battery.percentage),
            )
        })
        .collect();
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("game-controllers-settings"), || {
        settings_pane("game-controllers")
    }));
    rows
}
