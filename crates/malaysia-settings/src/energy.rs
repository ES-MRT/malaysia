use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::bus::{Feed, Live, report, run};
use cursetools::power::{self, POWER_SAVER, Profiles, Supply};
use malaysia_config::{Energy, LowPowerMode};

use crate::controls::GREEN;
use crate::localize::tr;

const BALANCED: &str = "balanced";
const HEALTHY_CAPACITY: f64 = 80.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Power {
    pub supply: Live<Supply>,
    pub profiles: Live<Profiles>,
}

pub fn pane(power: Power, battery: bool) -> Pane {
    let low_power = Row::new(tr!("low-power-mode")).control(LowPower { power, battery });
    let form = match battery {
        true => Form::new()
            .section(Section::new().row(low_power.detail(tr!("low-power-mode-detail"))))
            .section(
                Section::new()
                    .row(Row::new(tr!("battery-health")).control(BatteryValue {
                        power,
                        capacity: false,
                    }))
                    .row(Row::new(tr!("maximum-capacity")).control(BatteryValue {
                        power,
                        capacity: true,
                    })),
            ),
        false => Form::new().section(Section::new().row(low_power)),
    };
    match battery {
        true => Pane::new("energy", tr!("battery"), Symbol::Battery, GREEN, form),
        false => Pane::new("energy", tr!("energy"), Symbol::Bolt, GREEN, form),
    }
}

pub fn profile_change(
    mode: LowPowerMode,
    on_battery: bool,
    active: &str,
    before: Option<&str>,
) -> Option<(String, Option<String>)> {
    match (mode.applies(on_battery), active == POWER_SAVER) {
        (true, false) => Some((POWER_SAVER.to_owned(), Some(active.to_owned()))),
        (false, true) => Some((before.unwrap_or(BALANCED).to_owned(), None)),
        _ => None,
    }
}

#[derive(PartialEq)]
struct LowPower {
    power: Power,
    battery: bool,
}

impl Component for LowPower {
    fn render(&self) -> impl IntoElement {
        let Power { supply, profiles } = self.power;
        use_hook(move || {
            supply.start(power::watch_supply);
            profiles.start(power::watch_profiles);
        });
        let modes = LowPowerMode::ALL;
        let selection = use_state(|| {
            let mode = Energy::load().low_power_mode;
            modes
                .iter()
                .position(|known| *known == mode)
                .unwrap_or_default()
        });
        let mut switched = use_state(|| *selection.peek() != 0);
        let mut seen = use_state(|| None::<(usize, bool)>);
        let battery = self.battery;
        use_side_effect(move || {
            let mut selection = selection;
            if !battery {
                selection.set(if *switched.read() { 1 } else { 0 });
            }
        });
        use_side_effect(move || {
            let chosen = *selection.read();
            let on_battery = match &*supply.feed.read() {
                Feed::Ready(supply) => supply.on_battery,
                _ => false,
            };
            let Feed::Ready(offered) = profiles.feed.read().clone() else {
                return;
            };
            let previous = *seen.peek();
            seen.set(Some((chosen, on_battery)));
            if previous.is_none() || previous == Some((chosen, on_battery)) {
                return;
            }
            let mode = modes[chosen];
            if let Err(error) = malaysia_config::store("energy", "low-power-mode", mode.key()) {
                eprintln!("low-power-mode was not saved: {error}");
            }
            let before = Energy::load().profile_before_low_power;
            let Some((profile, remembered)) =
                profile_change(mode, on_battery, &offered.active, before.as_deref())
            else {
                return;
            };
            if let Some(remembered) = remembered
                && let Err(error) =
                    malaysia_config::store("energy", "profile-before-low-power", remembered)
            {
                eprintln!("the power profile was not saved: {error}");
            }
            run(
                move |bus| power::set_profile(bus, profile),
                report("power profile"),
            );
        });
        let available =
            matches!(&*profiles.feed.read(), Feed::Ready(offered) if offered.power_saver);
        if !available {
            switched.set_if_modified(false);
        }
        match self.battery {
            true => [
                tr!("low-power-never"),
                tr!("low-power-always"),
                tr!("low-power-on-battery"),
                tr!("low-power-on-adapter"),
            ]
            .into_iter()
            .fold(
                PopUpButton::new(tr!("low-power-mode"), selection),
                PopUpButton::item,
            )
            .disabled(!available)
            .into_element(),
            false => Switch::new(tr!("low-power-mode"), switched)
                .size(ControlSize::Mini)
                .disabled(!available)
                .into_element(),
        }
    }
}

#[derive(PartialEq)]
struct BatteryValue {
    power: Power,
    capacity: bool,
}

impl Component for BatteryValue {
    fn render(&self) -> impl IntoElement {
        let supply = self.power.supply;
        use_hook(move || supply.start(power::watch_supply));
        let value = match &*supply.feed.read() {
            Feed::Ready(Supply {
                battery: Some(battery),
                ..
            }) => match self.capacity {
                true => format!("{:.0} %", battery.capacity),
                false if battery.capacity >= HEALTHY_CAPACITY => tr!("health-normal").to_owned(),
                false => tr!("health-service").to_owned(),
            },
            _ => tr!("none").to_owned(),
        };
        Text::new(value).foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_power_saves_the_profile_it_replaces_and_turning_it_off_restores_it() {
        assert_eq!(
            profile_change(LowPowerMode::Always, false, "performance", None),
            Some((POWER_SAVER.to_owned(), Some("performance".to_owned())))
        );
        assert_eq!(
            profile_change(LowPowerMode::Never, false, POWER_SAVER, Some("performance")),
            Some(("performance".to_owned(), None))
        );
        assert_eq!(
            profile_change(LowPowerMode::Never, false, POWER_SAVER, None),
            Some((BALANCED.to_owned(), None))
        );
        assert_eq!(
            profile_change(LowPowerMode::OnBattery, false, BALANCED, None),
            None
        );
        assert_eq!(
            profile_change(LowPowerMode::OnAdapter, true, POWER_SAVER, Some(BALANCED)),
            Some((BALANCED.to_owned(), None))
        );
    }
}
