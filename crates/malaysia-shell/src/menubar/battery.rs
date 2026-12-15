use cursetools::bus::{Feed, Live, report, run};
use cursetools::power::{self, POWER_SAVER, Profiles, Supply};
use malaysia_config::LowPowerMode;

use bk::symbol::TemplateRenderingMode;

use super::settings_pane;
use super::status::Glyph;
use super::status_menu::Row;
use crate::apps::themed_icon;
use crate::localize::tr;

const CHARGING: u32 = 1;
const FULLY_CHARGED: u32 = 4;

pub(super) fn glyph(percent: f64, on_battery: bool, state: u32) -> Option<Glyph> {
    let path = icon_names(percent, on_battery, state)
        .iter()
        .find_map(|name| themed_icon(name))?;
    Some(Glyph::Owned(
        std::fs::read(path).ok()?.into(),
        TemplateRenderingMode::Template,
    ))
}

fn icon_names(percent: f64, on_battery: bool, state: u32) -> [String; 4] {
    let percent = percent.clamp(0.0, 100.0);
    let level = match (percent / 10.0).round() as u32 * 10 {
        0 if percent > 0.0 => 10,
        level => level,
    };
    let (exact, kind) = match (on_battery, state) {
        (_, CHARGING) => (
            format!("battery-level-{level}-charging-symbolic"),
            "-charging",
        ),
        (false, _) if state == FULLY_CHARGED || level == 100 => {
            ("battery-level-100-charged-symbolic".to_owned(), "-charging")
        }
        (false, _) => (format!("battery-level-{level}-plugged-in-symbolic"), ""),
        (true, _) => (format!("battery-level-{level}-symbolic"), ""),
    };
    let bucket = match level {
        80.. => "full",
        40.. => "good",
        10.. => "caution",
        _ => "empty",
    };
    [
        exact,
        format!("battery-{bucket}{kind}-symbolic"),
        "battery-symbolic".to_owned(),
        "battery".to_owned(),
    ]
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

#[cfg(test)]
mod tests {
    use super::*;

    const DISCHARGING: u32 = 2;
    const PENDING_CHARGE: u32 = 5;

    fn first(percent: f64, on_battery: bool, state: u32) -> String {
        icon_names(percent, on_battery, state)[0].clone()
    }

    #[test]
    fn the_level_rounds_to_the_nearest_ten_and_shows_empty_only_at_zero() {
        assert_eq!(first(0.0, true, DISCHARGING), "battery-level-0-symbolic");
        assert_eq!(first(3.0, true, DISCHARGING), "battery-level-10-symbolic");
        assert_eq!(first(5.0, true, DISCHARGING), "battery-level-10-symbolic");
        assert_eq!(first(44.9, true, DISCHARGING), "battery-level-40-symbolic");
        assert_eq!(first(47.0, true, DISCHARGING), "battery-level-50-symbolic");
        assert_eq!(
            first(100.0, true, DISCHARGING),
            "battery-level-100-symbolic"
        );
        assert_eq!(
            first(140.0, true, DISCHARGING),
            "battery-level-100-symbolic"
        );
    }

    #[test]
    fn charging_plugged_in_and_charged_take_their_own_icons() {
        assert_eq!(
            first(47.0, false, CHARGING),
            "battery-level-50-charging-symbolic"
        );
        assert_eq!(
            first(47.0, false, PENDING_CHARGE),
            "battery-level-50-plugged-in-symbolic"
        );
        assert_eq!(
            first(98.0, false, FULLY_CHARGED),
            "battery-level-100-charged-symbolic"
        );
        assert_eq!(
            first(100.0, false, PENDING_CHARGE),
            "battery-level-100-charged-symbolic"
        );
    }

    #[test]
    fn the_names_fall_back_to_the_coarse_ones_then_a_bare_battery() {
        assert_eq!(
            icon_names(5.0, false, CHARGING),
            [
                "battery-level-10-charging-symbolic",
                "battery-caution-charging-symbolic",
                "battery-symbolic",
                "battery",
            ]
        );
        assert_eq!(
            icon_names(0.0, true, DISCHARGING)[1],
            "battery-empty-symbolic"
        );
        assert_eq!(
            icon_names(47.0, true, DISCHARGING)[1],
            "battery-good-symbolic"
        );
        assert_eq!(
            icon_names(100.0, false, FULLY_CHARGED)[1],
            "battery-full-charging-symbolic"
        );
    }
}
