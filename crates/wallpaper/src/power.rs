use config::{Energy, EnergyMode, SnowDetail, on_battery, power_changes};
use sctk::reexports::calloop::channel::Sender;
use zbus::blocking::Connection;

pub fn most_detail(on_battery: bool) -> SnowDetail {
    match Energy::load().mode(on_battery) {
        EnergyMode::LowPower => SnowDetail::Low,
        EnergyMode::Automatic if on_battery => SnowDetail::Medium,
        EnergyMode::Automatic | EnergyMode::HighPower => SnowDetail::High,
    }
}

pub fn follow(changes: Sender<bool>) {
    std::thread::spawn(move || {
        if let Err(error) = tell_changes(&changes) {
            tracing::info!(%error, "the power source is not followed");
        }
    });
}

fn tell_changes(changes: &Sender<bool>) -> zbus::Result<()> {
    let connection = Connection::system()?;
    let signals = power_changes(&connection)?;
    let _ = changes.send(on_battery(&connection)?);
    for _ in signals {
        let _ = changes.send(on_battery(&connection)?);
    }
    Ok(())
}
