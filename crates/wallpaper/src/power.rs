use config::{Energy, EnergyMode, SnowDetail};
use sctk::reexports::calloop::channel::Sender;
use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;

const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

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
    let signals = MessageIterator::for_match_rule(
        MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(UPOWER)?
            .path(UPOWER_PATH)?
            .interface(PROPERTIES)?
            .member("PropertiesChanged")?
            .build(),
        &connection,
        None,
    )?;
    let _ = changes.send(on_battery(&connection)?);
    for _ in signals {
        let _ = changes.send(on_battery(&connection)?);
    }
    Ok(())
}

fn on_battery(connection: &Connection) -> zbus::Result<bool> {
    let on_battery: OwnedValue = connection
        .call_method(
            Some(UPOWER),
            UPOWER_PATH,
            Some(PROPERTIES),
            "Get",
            &(UPOWER, "OnBattery"),
        )?
        .body()
        .deserialize()?;
    Ok(bool::try_from(on_battery)?)
}
