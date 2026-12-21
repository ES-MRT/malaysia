use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const TIMEDATED: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

pub fn zones() -> (Vec<String>, Option<String>) {
    let Ok(bus) = Connection::system() else {
        return (Vec::new(), None);
    };
    let zones = bus
        .call_method(Some(TIMEDATED), PATH, Some(TIMEDATED), "ListTimezones", &())
        .and_then(|reply| reply.body().deserialize::<Vec<String>>())
        .unwrap_or_default();
    let current = bus
        .call_method(
            Some(TIMEDATED),
            PATH,
            Some(PROPERTIES),
            "Get",
            &(TIMEDATED, "Timezone"),
        )
        .and_then(|reply| reply.body().deserialize::<OwnedValue>())
        .ok()
        .and_then(|value| String::try_from(value).ok());
    (zones, current)
}

pub fn set(zone: String) {
    std::thread::spawn(move || {
        let set = Connection::system().and_then(|bus| {
            bus.call_method(
                Some(TIMEDATED),
                PATH,
                Some(TIMEDATED),
                "SetTimezone",
                &(zone.as_str(), true),
            )
        });
        if let Err(error) = set {
            eprintln!("greetings did not set the time zone {zone}: {error}");
        }
    });
}
