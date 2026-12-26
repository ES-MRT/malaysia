use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zbus::connection::Builder;
use zbus::fdo::ObjectManager;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedFd, OwnedObjectPath, OwnedValue, Str};
use zbus::{Connection, DBusError};

const UPOWER: &str = "/org/freedesktop/UPower";
const PROFILES: &str = "/net/hadess/PowerProfiles";
const UDISKS: &str = "/org/freedesktop/UDisks2";
const NETWORK: &str = "/org/freedesktop/NetworkManager";
const LOGIND: &str = "/org/freedesktop/login1";
const SESSION: &str = "/org/freedesktop/login1/session/auto";
const BATTERY: u32 = 2;
const CHARGING: u32 = 1;
const DISCHARGING: u32 = 2;
const OFF: u32 = 0;
const HOUR: u32 = 3600;
const SAMPLE: u32 = 600;
const ASLEEP: Duration = Duration::from_secs(2);

type Dict = HashMap<String, OwnedValue>;

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.malaysia.StandIn.Error")]
enum Error {
    #[zbus(error)]
    Bus(zbus::Error),
    NotAuthorized(String),
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone)]
struct Desk {
    folder: PathBuf,
}

impl Desk {
    fn asked(&self, change: &str) -> Result<()> {
        println!("{change}");
        match self.folder.join("refuse").exists() {
            true => Err(Error::NotAuthorized("Not authorized".into())),
            false => Ok(()),
        }
    }
}

fn path(name: &str) -> OwnedObjectPath {
    ObjectPath::from_string_unchecked(name.to_owned()).into()
}

fn text(value: &str) -> OwnedValue {
    Str::from(value.to_owned()).into()
}

struct Computer {
    batteries: usize,
    on_battery: bool,
}

#[zbus::interface(name = "org.freedesktop.UPower")]
impl Computer {
    fn enumerate_devices(&self) -> Vec<OwnedObjectPath> {
        (0..self.batteries)
            .map(|index| path(&format!("{UPOWER}/devices/battery_BAT{index}")))
            .collect()
    }

    fn get_critical_action(&self) -> &str {
        "HybridSleep"
    }

    #[zbus(property)]
    fn on_battery(&self) -> bool {
        self.on_battery
    }

    #[zbus(property)]
    fn set_on_battery(&mut self, on_battery: bool) {
        self.on_battery = on_battery;
    }
}

struct Battery {
    desk: Desk,
    percentage: f64,
    capacity: f64,
    state: u32,
    warning: u32,
    to_empty: i64,
    to_full: i64,
    limited: bool,
}

fn battery(desk: &Desk, percentage: f64, capacity: f64) -> Battery {
    Battery {
        desk: desk.clone(),
        percentage,
        capacity,
        state: DISCHARGING,
        warning: 1,
        to_empty: 3 * 3600 + 1500,
        to_full: 4500,
        limited: true,
    }
}

fn sample(time: u32) -> (u32, f64, u32) {
    let hour = f64::from(time % (24 * HOUR)) / f64::from(HOUR);
    match hour {
        hour if hour < 6.0 => (time, 0.0, OFF),
        hour if hour < 9.0 => (time, 40.0 + (hour - 6.0) * 20.0, CHARGING),
        hour if hour < 20.0 => (time, 100.0 - (hour - 9.0) * 6.0, DISCHARGING),
        hour => (time, 34.0 + (hour - 20.0) * 1.5, CHARGING),
    }
}

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl Battery {
    async fn enable_charge_threshold(
        &mut self,
        on: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        self.desk.asked(&format!("EnableChargeThreshold {on}"))?;
        self.limited = on;
        Ok(self.charge_threshold_enabled_changed(&emitter).await?)
    }

    fn get_history(&self, kind: &str, seconds: u32, most: u32) -> Vec<(u32, f64, u32)> {
        println!("GetHistory {kind} {seconds} {most}");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_secs() as u32);
        (0..seconds / SAMPLE)
            .map(|index| sample(now - index * SAMPLE))
            .collect()
    }

    #[zbus(property, name = "Type")]
    fn kind(&self) -> u32 {
        BATTERY
    }

    #[zbus(property)]
    fn power_supply(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn is_present(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn has_history(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn model(&self) -> &str {
        "Stand-in"
    }

    #[zbus(property)]
    fn capacity(&self) -> f64 {
        self.capacity
    }

    #[zbus(property)]
    fn charge_cycles(&self) -> i32 {
        214
    }

    #[zbus(property)]
    fn charge_threshold_supported(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn charge_threshold_enabled(&self) -> bool {
        self.limited
    }

    #[zbus(property)]
    fn charge_end_threshold(&self) -> u32 {
        80
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.percentage
    }

    #[zbus(property)]
    fn set_percentage(&mut self, percentage: f64) {
        self.percentage = percentage;
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn set_state(&mut self, state: u32) {
        self.state = state;
    }

    #[zbus(property)]
    fn warning_level(&self) -> u32 {
        self.warning
    }

    #[zbus(property)]
    fn set_warning_level(&mut self, warning: u32) {
        self.warning = warning;
    }

    #[zbus(property)]
    fn time_to_empty(&self) -> i64 {
        self.to_empty
    }

    #[zbus(property)]
    fn time_to_full(&self) -> i64 {
        self.to_full
    }
}

struct Profiles {
    desk: Desk,
    active: String,
    offered: Vec<String>,
}

#[zbus::interface(name = "net.hadess.PowerProfiles")]
impl Profiles {
    fn hold_profile(&self, profile: &str, reason: &str, app: &str) -> Result<u32> {
        self.desk
            .asked(&format!("HoldProfile {profile} {reason} {app}"))?;
        Ok(1)
    }

    fn release_profile(&self, hold: u32) -> Result<()> {
        self.desk.asked(&format!("ReleaseProfile {hold}"))
    }

    #[zbus(property)]
    fn active_profile(&self) -> &str {
        &self.active
    }

    #[zbus(property)]
    fn set_active_profile(&mut self, profile: String) {
        println!("ActiveProfile {profile}");
        self.active = profile;
    }

    #[zbus(property)]
    fn profiles(&self) -> Vec<Dict> {
        self.offered
            .iter()
            .map(|profile| Dict::from([("Profile".to_owned(), text(profile))]))
            .collect()
    }
}

struct Drive {
    desk: Desk,
    standby: Option<i32>,
}

struct Ata;

#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl Drive {
    async fn set_configuration(
        &mut self,
        kept: Dict,
        _options: Dict,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        self.desk.asked(&format!("SetConfiguration {kept:?}"))?;
        self.standby = kept
            .get("ata-pm-standby")
            .and_then(|after| i32::try_from(after).ok());
        Ok(self.configuration_changed(&emitter).await?)
    }

    #[zbus(property)]
    fn rotation_rate(&self) -> i32 {
        7200
    }

    #[zbus(property)]
    fn configuration(&self) -> Dict {
        self.standby
            .map(|after| ("ata-pm-standby".to_owned(), after.into()))
            .into_iter()
            .collect()
    }
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Drive.Ata")]
impl Ata {
    #[zbus(property)]
    fn pm_supported(&self) -> bool {
        true
    }
}

struct Card {
    desk: Desk,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl Card {
    fn reapply(&self, settings: HashMap<String, Dict>, version: u64, flags: u32) -> Result<()> {
        self.desk
            .asked(&format!("Reapply {settings:?} {version} {flags}"))
    }

    #[zbus(property)]
    fn interface(&self) -> &str {
        "eth0"
    }

    #[zbus(property)]
    fn device_type(&self) -> u32 {
        1
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        100
    }
}

struct Settings;

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Settings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        vec![path(&format!("{NETWORK}/Settings/1"))]
    }
}

struct Wired {
    desk: Desk,
    wake: Option<u32>,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Wired {
    fn get_settings(&self) -> HashMap<String, Dict> {
        let wake = self
            .wake
            .map(|wake| ("wake-on-lan".to_owned(), wake.into()));
        HashMap::from([
            (
                "connection".to_owned(),
                Dict::from([
                    ("id".to_owned(), text("Wired")),
                    ("type".to_owned(), text("802-3-ethernet")),
                ]),
            ),
            ("802-3-ethernet".to_owned(), wake.into_iter().collect()),
            (
                "802-1x".to_owned(),
                Dict::from([("identity".to_owned(), text("ana"))]),
            ),
        ])
    }

    fn get_secrets(&self, group: &str) -> Result<HashMap<String, Dict>> {
        self.desk.asked(&format!("GetSecrets {group}"))?;
        Ok(HashMap::from([(
            group.to_owned(),
            Dict::from([("password".to_owned(), text("stand-in"))]),
        )]))
    }

    async fn update2(
        &mut self,
        settings: HashMap<String, Dict>,
        flags: u32,
        _arguments: Dict,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<Dict> {
        self.desk.asked(&format!("Update2 {flags} {settings:?}"))?;
        self.wake = settings
            .get("802-3-ethernet")
            .and_then(|wired| wired.get("wake-on-lan"))
            .and_then(|wake| u32::try_from(wake).ok());
        Self::updated(&emitter).await?;
        Ok(Dict::new())
    }

    #[zbus(signal)]
    async fn updated(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

struct Logind {
    desk: Desk,
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Logind {
    fn can_suspend(&self) -> String {
        std::fs::read_to_string(self.desk.folder.join("can-suspend"))
            .map_or_else(|_| "yes".to_owned(), |answer| answer.trim().to_owned())
    }

    fn get_session(&self, id: &str) -> OwnedObjectPath {
        path(&format!("{LOGIND}/session/{id}"))
    }

    fn inhibit(&self, what: &str, who: &str, _why: &str, mode: &str) -> Result<OwnedFd> {
        println!("Inhibit {what} {who} {mode}");
        let held = std::fs::File::open("/dev/null").map_err(|error| Error::Bus(error.into()))?;
        Ok(std::os::fd::OwnedFd::from(held).into())
    }

    async fn suspend(
        &self,
        _interactive: bool,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> Result<()> {
        println!("Suspend, only pretended");
        Self::prepare_for_sleep(&emitter, true).await?;
        async_io::Timer::after(ASLEEP).await;
        Ok(Self::prepare_for_sleep(&emitter, false).await?)
    }

    #[zbus(signal)]
    async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, starts: bool) -> zbus::Result<()>;

    #[zbus(property)]
    fn block_inhibited(&self) -> String {
        std::fs::read_to_string(self.desk.folder.join("blocked"))
            .map_or_else(|_| String::new(), |blocked| blocked.trim().to_owned())
    }
}

struct Session;

#[zbus::interface(name = "org.freedesktop.login1.Session")]
impl Session {
    fn set_brightness(&self, subsystem: &str, name: &str, level: u32) -> Result<()> {
        println!("SetBrightness {subsystem} {name} {level}");
        let light = format!("/sys/class/{subsystem}/{name}/brightness");
        std::fs::write(light, level.to_string()).map_err(|error| Error::Bus(error.into()))
    }

    fn set_locked_hint(&self, locked: bool) {
        println!("SetLockedHint {locked}");
    }
}

fn main() -> zbus::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let desk = Desk {
        folder: PathBuf::from(arguments.next().unwrap_or_default()),
    };
    let batteries = arguments
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or_default();
    let offered: Vec<String> = arguments.collect();
    let profiles = Profiles {
        desk: desk.clone(),
        active: "balanced".to_owned(),
        offered,
    };
    async_io::block_on(async {
        let mut bus = Builder::system()?
            .serve_at(
                UPOWER,
                Computer {
                    batteries,
                    on_battery: batteries > 0,
                },
            )?
            .serve_at(
                format!("{UPOWER}/devices/DisplayDevice"),
                battery(&desk, 64.0, 0.0),
            )?
            .serve_at(UDISKS, ObjectManager)?
            .serve_at("/org/freedesktop", ObjectManager)?
            .serve_at(
                format!("{UDISKS}/drives/Stand_in"),
                Drive {
                    desk: desk.clone(),
                    standby: None,
                },
            )?
            .serve_at(format!("{UDISKS}/drives/Stand_in"), Ata)?
            .serve_at(format!("{NETWORK}/Devices/1"), Card { desk: desk.clone() })?
            .serve_at(format!("{NETWORK}/Settings"), Settings)?
            .serve_at(
                format!("{NETWORK}/Settings/1"),
                Wired {
                    desk: desk.clone(),
                    wake: None,
                },
            )?
            .serve_at(LOGIND, Logind { desk: desk.clone() })?
            .serve_at(SESSION, Session)?;
        for index in 0..batteries {
            bus = bus.serve_at(
                format!("{UPOWER}/devices/battery_BAT{index}"),
                battery(&desk, 64.0, 91.0 - 15.0 * index as f64),
            )?;
        }
        if !profiles.offered.is_empty() {
            bus = bus
                .serve_at(PROFILES, profiles)?
                .name("net.hadess.PowerProfiles")?;
        }
        let _connection: Connection = bus
            .name("org.freedesktop.UPower")?
            .name("org.freedesktop.UDisks2")?
            .name("org.freedesktop.NetworkManager")?
            .name("org.freedesktop.login1")?
            .build()
            .await?;
        std::future::pending::<zbus::Result<()>>().await
    })
}
