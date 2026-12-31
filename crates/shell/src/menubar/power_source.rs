use config::{AppliesOn, Energy};
use freya_core::prelude::{Effect, State, WritableUtils};
use services::backlight::dim_on_battery;
use services::bus::{Feed, Live, report, system};
use services::power::{
    self, Battery, FULLY_CHARGED, Profiles, Supply, WARNING_CRITICAL, WARNING_LOW,
};

use crate::localize::tr;
use crate::shared::orders::notify;
use crate::shared::status::battery::CHARGED;

pub(super) fn start(supply: Live<Supply>, profiles: Live<Profiles>) {
    supply.start(power::watch_supply);
    let Some(sender) = profiles.listen() else {
        return;
    };
    std::thread::spawn(move || power::watch_profiles(sender));
    let chosen_for = State::create_global(None);
    Effect::create_global(move || follow_modes(supply, profiles, chosen_for));
    let (dimmed_for, warned) = (State::create_global(None), State::create_global(0));
    Effect::create_global(move || follow_battery(supply, dimmed_for, warned));
}

fn follow_modes(supply: Live<Supply>, profiles: Live<Profiles>, mut seen: State<Option<bool>>) {
    let on_battery = match &*supply.feed.read() {
        Feed::Ready(supply) => supply.on_battery,
        _ => return,
    };
    let Feed::Ready(offered) = &*profiles.feed.read() else {
        return;
    };
    let previous = *seen.peek();
    if previous == Some(on_battery) {
        return;
    }
    seen.set(Some(on_battery));
    let energy = Energy::load();
    if [energy.low_power_mode, energy.high_power_mode] == [AppliesOn::Never; 2] {
        return;
    }
    let to = energy.mode(on_battery);
    let from = previous.map_or(to, |before| energy.mode(before));
    if let Some(profile) = power::next_profile(from, to, &offered.active) {
        std::thread::spawn(move || {
            report("power profile")(system().and_then(|bus| power::set_profile(&bus, profile)))
        });
    }
}

fn follow_battery(
    supply: Live<Supply>,
    mut dimmed_for: State<Option<bool>>,
    mut warned: State<u32>,
) {
    let Feed::Ready(Supply {
        on_battery,
        battery: Some(battery),
    }) = supply.feed.read().clone()
    else {
        return;
    };
    if *dimmed_for.peek() != Some(on_battery) {
        dimmed_for.set(Some(on_battery));
        std::thread::spawn(move || dim_on_battery(on_battery));
    }
    let warning = warning(&battery, on_battery);
    if warning > *warned.peek() {
        let percent = format!("{:.0}", battery.percentage);
        std::thread::spawn(move || warn(warning, &percent));
    }
    warned.set_if_modified(warning);
    if Energy::load().charging_to_full && charged_or_unplugged(&battery, on_battery) {
        power::keep("charging-to-full", false);
        std::thread::spawn(|| {
            report("charge limit")(system().and_then(|bus| power::set_charge_limit(&bus, true)))
        });
    }
}

fn warning(battery: &Battery, on_battery: bool) -> u32 {
    match battery.warning.min(WARNING_CRITICAL) {
        warning if on_battery && warning >= WARNING_LOW => warning,
        _ => 0,
    }
}

fn charged_or_unplugged(battery: &Battery, on_battery: bool) -> bool {
    on_battery || (battery.state == FULLY_CHARGED && battery.percentage >= CHARGED)
}

fn warn(warning: u32, percent: &str) {
    let body = match warning {
        WARNING_LOW => tr!("battery-low-body", percent = percent),
        _ => critical(&system().and_then(|bus| power::critical_action(&bus))).to_owned(),
    };
    if let Err(error) = notify(tr!("battery"), "", tr!("battery-low"), &body) {
        eprintln!("the low battery notification was not posted: {error}");
    }
}

fn critical(action: &zbus::Result<String>) -> &'static str {
    match action.as_deref() {
        Ok("HybridSleep" | "Hibernate" | "Suspend") => tr!("battery-critical-sleep"),
        Ok("PowerOff") => tr!("battery-critical-shut-down"),
        _ => tr!("battery-critical"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percentage: f64, state: u32, warning: u32) -> Battery {
        Battery {
            percentage,
            capacity: None,
            cycles: None,
            state,
            warning,
            seconds_to_empty: 0,
            seconds_to_full: 0,
            charge_limit: None,
        }
    }

    #[test]
    fn low_and_critical_warn_once_each_and_only_on_battery() {
        let warned = |level, on_battery| warning(&battery(4.0, 2, level), on_battery);
        assert_eq!(warned(1, true), 0);
        assert_eq!(warned(3, true), WARNING_LOW);
        assert_eq!(warned(4, true), WARNING_CRITICAL);
        assert_eq!(warned(5, true), WARNING_CRITICAL);
        assert_eq!(warned(4, false), 0);
    }

    #[test]
    fn the_charge_limit_comes_back_when_full_or_unplugged_and_not_while_held_at_the_limit() {
        assert!(!charged_or_unplugged(
            &battery(80.0, FULLY_CHARGED, 1),
            false
        ));
        assert!(!charged_or_unplugged(&battery(96.0, 1, 1), false));
        assert!(charged_or_unplugged(
            &battery(99.0, FULLY_CHARGED, 1),
            false
        ));
        assert!(charged_or_unplugged(&battery(90.0, 2, 1), true));
    }
}
