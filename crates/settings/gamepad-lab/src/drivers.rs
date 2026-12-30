use std::io;

use gamepads::battery::battery;

use crate::measure::Report;
use crate::uhid::{Emulated, Hid};

const CHARGE: u8 = 5;

pub fn through_drivers(hid: Hid, number: usize) -> io::Result<Report> {
    let emulated = Emulated::create(hid, number, CHARGE)?;
    let controller = emulated.controller()?;
    let mut report = Report::default();
    report.check(
        controller.kind == hid.kind(),
        format!(
            "the kernel binds its own driver and Malaysia reads {:?}",
            controller.kind
        ),
    );
    let charge = battery(&controller);
    report.check(
        charge
            .is_some_and(|charge| charge.percentage == hid.percentage(CHARGE) && !charge.charging),
        format!("the battery the controller reports reads {charge:?} from power_supply"),
    );
    let leds: Vec<String> =
        std::fs::read_dir(format!("/sys{}/device/leds", controller.main.sysfs))?
            .flatten()
            .map(|led| led.file_name().to_string_lossy().into_owned())
            .collect();
    report.check(
        !leds.is_empty(),
        format!("the driver offers its lights: {}", leds.join(", ")),
    );
    let outputs = emulated.take_outputs();
    report.check(
        !outputs.is_empty(),
        format!(
            "the driver writes to it: {} output reports since it bound",
            outputs.len()
        ),
    );
    Ok(report)
}
