use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use services::bus::get;
use zbus::zvariant::OwnedObjectPath;

use super::ask::{About, Dialogs, Field, Question};
use crate::localize::tr;

const BLUEZ: &str = "org.bluez";
const BLUEZ_PATH: &str = "/org/bluez";
const AGENTS: &str = "org.bluez.AgentManager1";
const DEVICE: &str = "org.bluez.Device1";
const AGENT_PATH: &str = "/org/malaysia/BluetoothAgent";
const ABILITIES: &str = "KeyboardDisplay";
const CODE: &str = "code";
const HIGHEST_PASSKEY: u32 = 999_999;
const LONGEST_PIN: usize = 16;
const LOOK_AGAIN: Duration = Duration::from_millis(500);
const LONGEST_PAIRING: Duration = Duration::from_secs(120);
const ONE_CONNECTION: Duration = Duration::from_secs(30);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum PairingError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
    Canceled(String),
}

#[derive(Default)]
struct Agent {
    dialogs: Arc<Dialogs>,
    let_in: Mutex<Option<(OwnedObjectPath, Instant)>>,
}

struct Device {
    name: String,
    paired: bool,
    trusted: bool,
}

async fn device(bus: &zbus::Connection, path: &str) -> zbus::Result<Device> {
    let properties = zbus::fdo::PropertiesProxy::builder(bus)
        .destination(BLUEZ)?
        .path(path)?
        .build()
        .await?
        .get_all(DEVICE.try_into()?)
        .await?;
    Ok(Device {
        name: get(&properties, "Alias").unwrap_or_default(),
        paired: get(&properties, "Paired").unwrap_or_default(),
        trusted: get(&properties, "Trusted").unwrap_or_default(),
    })
}

fn cancelled() -> PairingError {
    PairingError::Canceled("the person cancelled".into())
}

fn passkey(text: &str) -> Option<u32> {
    let text = text.trim();
    let digits = !text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit());
    text.parse()
        .ok()
        .filter(|passkey| digits && *passkey <= HIGHEST_PASSKEY)
}

impl Agent {
    fn was_let_in(&self, path: &OwnedObjectPath) -> bool {
        let last = self.let_in.lock().unwrap();
        last.as_ref()
            .is_some_and(|(last, at)| last == path && at.elapsed() < ONE_CONNECTION)
    }

    async fn typed(
        &self,
        bus: &zbus::Connection,
        path: &OwnedObjectPath,
        is_valid: impl Fn(&str) -> bool,
    ) -> Result<String, PairingError> {
        let name = device(bus, path).await?.name;
        let question = Question {
            about: About::Bluetooth,
            title: tr!("pairing-title", name = name),
            message: Some(tr!("pairing-type").to_owned()),
            fields: vec![Field {
                key: CODE.to_owned(),
                label: tr!("pairing-code").to_owned(),
                ..Field::default()
            }],
            allow: Some(tr!("pairing-pair").to_owned()),
            ..Question::default()
        };
        let mut answer = self
            .dialogs
            .ask(path, &question)
            .await
            .ok_or_else(cancelled)?;
        answer
            .values
            .remove(CODE)
            .filter(|code| is_valid(code))
            .ok_or_else(|| PairingError::Rejected("this code cannot be right".into()))
    }

    async fn agreed(
        &self,
        bus: &zbus::Connection,
        path: &OwnedObjectPath,
        code: Option<String>,
    ) -> Result<(), PairingError> {
        let name = device(bus, path).await?.name;
        let question = Question {
            about: About::Bluetooth,
            title: tr!("pairing-title", name = name),
            message: code.is_some().then(|| tr!("pairing-confirm").to_owned()),
            code,
            allow: Some(tr!("pairing-pair").to_owned()),
            ..Question::default()
        };
        match self.dialogs.ask(path, &question).await {
            Some(_) => Ok(()),
            None => Err(PairingError::Rejected("the person refused".into())),
        }
    }

    async fn show(
        &self,
        bus: &zbus::Connection,
        path: OwnedObjectPath,
        code: String,
    ) -> Result<(), PairingError> {
        if self.dialogs.shows(&path) {
            return Ok(());
        }
        let question = Question {
            about: About::Bluetooth,
            title: tr!("pairing-title", name = device(bus, &path).await?.name),
            message: Some(tr!("pairing-show").to_owned()),
            code: Some(code),
            ..Question::default()
        };
        let (bus, dialogs) = (bus.clone(), self.dialogs.clone());
        std::thread::spawn(move || {
            let watched = async {
                let started = Instant::now();
                while started.elapsed() < LONGEST_PAIRING
                    && device(&bus, &path).await.is_ok_and(|device| !device.paired)
                {
                    async_io::Timer::after(LOOK_AGAIN).await;
                }
                dialogs.close(&path);
                true
            };
            let shown = async {
                dialogs.ask(&path, &question).await;
                false
            };
            let finished = async_io::block_on(first_of(watched, shown));
            let still_pairing =
                async_io::block_on(device(&bus, &path)).is_ok_and(|device| !device.paired);
            if !finished && still_pairing {
                let cancelled = async_io::block_on(bus.call_method(
                    Some(BLUEZ),
                    &path,
                    Some(DEVICE),
                    "CancelPairing",
                    &(),
                ));
                if let Err(error) = cancelled {
                    eprintln!("the pairing was not cancelled: {error}");
                }
            }
        });
        Ok(())
    }
}

async fn first_of(first: impl Future<Output = bool>, second: impl Future<Output = bool>) -> bool {
    let (first, second) = (std::pin::pin!(first), std::pin::pin!(second));
    futures_util::future::select(first, second)
        .await
        .factor_first()
        .0
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {
        self.dialogs.close_all();
    }

    fn cancel(&self) {
        self.dialogs.close_all();
    }

    async fn request_pin_code(
        &self,
        device: OwnedObjectPath,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<String, PairingError> {
        let fits = |pin: &str| (1..=LONGEST_PIN).contains(&pin.len());
        self.typed(bus, &device, fits).await
    }

    async fn request_passkey(
        &self,
        device: OwnedObjectPath,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<u32, PairingError> {
        let typed = self
            .typed(bus, &device, |code| passkey(code).is_some())
            .await?;
        passkey(&typed).ok_or_else(cancelled)
    }

    async fn display_pin_code(
        &self,
        device: OwnedObjectPath,
        pin: String,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), PairingError> {
        self.show(bus, device, pin).await
    }

    async fn display_passkey(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        _entered: u16,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), PairingError> {
        self.show(bus, device, format!("{passkey:06}")).await
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), PairingError> {
        self.agreed(bus, &device, Some(format!("{passkey:06}")))
            .await
    }

    async fn request_authorization(
        &self,
        device: OwnedObjectPath,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), PairingError> {
        self.agreed(bus, &device, None).await
    }

    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        _service: String,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), PairingError> {
        let Device {
            name,
            paired,
            trusted,
        } = self::device(bus, &device).await?;
        if !paired {
            return self.agreed(bus, &device, None).await;
        }
        if trusted || self.was_let_in(&device) {
            return Ok(());
        }
        let question = Question {
            about: About::Bluetooth,
            title: tr!("connecting-title", name = name),
            allow: Some(tr!("ask-connect").to_owned()),
            ..Question::default()
        };
        let answer = self.dialogs.ask(&device, &question).await;
        answer.ok_or_else(|| PairingError::Rejected("the person refused".into()))?;
        *self.let_in.lock().unwrap() = Some((device, Instant::now()));
        Ok(())
    }
}

pub fn start() {
    std::thread::spawn(|| {
        if let Err(error) = serve() {
            eprintln!("the Bluetooth agent does not run: {error}");
        }
    });
}

fn serve() -> zbus::Result<()> {
    let bus = zbus::blocking::connection::Builder::system()?
        .serve_at(AGENT_PATH, Agent::default())?
        .build()?;
    let path = OwnedObjectPath::try_from(AGENT_PATH)?;
    super::each_time_it_runs(&bus, BLUEZ, || {
        let manager = zbus::blocking::Proxy::new(&bus, BLUEZ, BLUEZ_PATH, AGENTS)?;
        manager.call::<_, _, ()>("RegisterAgent", &(&path, ABILITIES))?;
        manager.call("RequestDefaultAgent", &(&path,))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passkey_is_up_to_six_digits_and_nothing_else() {
        assert_eq!(passkey("004217"), Some(4217));
        assert_eq!(passkey(" 999999 "), Some(999_999));
        for wrong in ["", "1000000", "+12", "12a"] {
            assert_eq!(passkey(wrong), None, "{wrong}");
        }
    }
}
