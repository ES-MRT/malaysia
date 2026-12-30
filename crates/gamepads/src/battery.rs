use std::fs;

use crate::devices::Controller;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percentage: u8,
    pub charging: bool,
}

pub fn battery(controller: &Controller) -> Option<Battery> {
    fs::read_dir(format!("/sys{}/device/power_supply", controller.main.sysfs))
        .ok()?
        .flatten()
        .find_map(|supply| {
            let read = |file| fs::read_to_string(supply.path().join(file)).ok();
            let level = || match read("capacity_level")?.trim() {
                "Full" => Some(100),
                "High" => Some(70),
                "Normal" => Some(55),
                "Low" => Some(10),
                "Critical" => Some(5),
                _ => None,
            };
            Some(Battery {
                percentage: read("capacity")
                    .and_then(|capacity| capacity.trim().parse().ok())
                    .or_else(level)?,
                charging: read("status").is_some_and(|status| status.trim() == "Charging"),
            })
        })
}
