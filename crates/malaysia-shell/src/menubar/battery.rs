use cursetools::bus::{Feed, Live, report, run};
use cursetools::power::{self, POWER_SAVER, Profiles, Supply};
use malaysia_config::LowPowerMode;

use super::settings_pane;
use super::status_menu::Row;
use crate::localize::tr;

const FULL_WIDTH: f64 = 18.0;

pub(super) fn battery_glyph(percent: f64, charging: bool) -> String {
    let level = (percent.clamp(0.0, 100.0) / 100.0 * FULL_WIDTH).max(1.5);
    let bolt = if charging {
        r#"<path fill="currentColor" d="M12.6 1.8 7.4 8.6h3.4L9.4 14.2l5.2-6.8h-3.4z"/>"#
    } else {
        ""
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 27 16"><rect x="0.65" y="2.65" width="22.7" height="10.7" rx="3.2" fill="none" stroke="currentColor" stroke-opacity="0.45" stroke-width="1.3"/><path fill="currentColor" fill-opacity="0.45" d="M24.6 6h.6a1.2 1.2 0 0 1 1.2 1.2v1.6a1.2 1.2 0 0 1-1.2 1.2h-.6z"/><rect x="2.5" y="4.5" width="{level:.2}" height="7" rx="1.7" fill="currentColor"/>{bolt}</svg>"#
    )
}

pub(super) fn rows(supply: &Supply, profiles: &Feed<Profiles>) -> Vec<Row> {
    let percent = supply
        .battery
        .as_ref()
        .map_or(0.0, |battery| battery.percentage);
    let saver = match profiles {
        Feed::Ready(profiles) if profiles.power_saver => Some(profiles.active == POWER_SAVER),
        _ => None,
    };
    let mut rows = vec![
        Row::Heading(tr!("battery").to_owned(), format!("{percent:.0}%")),
        Row::Header(
            match supply.on_battery {
                true => tr!("power-source-battery"),
                false => tr!("power-source-adapter"),
            }
            .to_owned(),
        ),
    ];
    if let Some(on) = saver {
        let on_battery = supply.on_battery;
        let active = match profiles {
            Feed::Ready(profiles) => profiles.active.clone(),
            _ => String::new(),
        };
        rows.push(Row::Separator);
        rows.push(Row::Title {
            label: tr!("low-power-mode").to_owned(),
            on,
            toggle: freya_core::prelude::Callback::new(move |wanted: bool| {
                let mode = match wanted {
                    true => LowPowerMode::Always,
                    false => LowPowerMode::Never,
                };
                if let Some(profile) = power::choose_low_power(mode, on_battery, &active) {
                    run(
                        move |bus| power::set_profile(bus, profile),
                        report("power profile"),
                    );
                }
            }),
        });
    }
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("battery-settings"), || {
        settings_pane("energy")
    }));
    rows
}

pub(super) fn start(supply: Live<Supply>, profiles: Live<Profiles>) {
    supply.start(power::watch_supply);
    profiles.start(power::watch_profiles);
}
