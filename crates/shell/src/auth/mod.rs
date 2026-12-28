mod ask;
mod dialog;
mod helper;
mod low_space;
mod network;
mod network_offers;
mod pairing;
mod panel;

use std::collections::HashMap;
use std::io::Write;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;

use futures_channel::oneshot;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub use ask::run as ask;
pub use dialog::run as authenticate;
pub use dialog::shake_offset;
pub use panel::{Panel, open as open_panel, panel, run as run_panel};

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY_PATH: &str = "/org/freedesktop/PolicyKit1/Authority";
const AUTHORITY: &str = "org.freedesktop.PolicyKit1.Authority";
const AGENT_PATH: &str = "/org/malaysia/PolicyKit1/AuthenticationAgent";
const LOGIND: &str = "org.freedesktop.login1";
const LOGIND_PATH: &str = "/org/freedesktop/login1";
const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";
const OWN_SESSION: &str = "auto";
const UNIX_USER: &str = "unix-user";

type Identity = (String, HashMap<String, OwnedValue>);

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.PolicyKit1.Error")]
enum PolkitError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Cancelled(String),
    Failed(String),
}

#[derive(Default)]
struct Agent {
    dialogs: Mutex<HashMap<String, ChildStdin>>,
}

#[zbus::interface(name = "org.freedesktop.PolicyKit1.AuthenticationAgent")]
impl Agent {
    async fn begin_authentication(
        &self,
        _action_id: String,
        message: String,
        icon_name: String,
        _details: HashMap<String, String>,
        cookie: String,
        identities: Vec<Identity>,
    ) -> Result<(), PolkitError> {
        let uids: Vec<u32> = identities.iter().filter_map(user_id).collect();
        let mut dialog = std::env::current_exe()
            .and_then(|exe| {
                Command::new(exe)
                    .arg("authenticate")
                    .stdin(Stdio::piped())
                    .spawn()
            })
            .map_err(|error| PolkitError::Failed(error.to_string()))?;
        let mut request = dialog.stdin.take().expect("piped stdin");
        request
            .write_all(encode(&cookie, &message, &icon_name, &uids).as_bytes())
            .map_err(|error| PolkitError::Failed(error.to_string()))?;
        self.dialogs.lock().unwrap().insert(cookie.clone(), request);
        let (answer, answered) = oneshot::channel();
        std::thread::spawn(move || answer.send(dialog.wait().is_ok_and(|exit| exit.success())));
        let authenticated = answered.await.unwrap_or(false);
        self.dialogs.lock().unwrap().remove(&cookie);
        match authenticated {
            true => Ok(()),
            false => Err(PolkitError::Cancelled(cookie)),
        }
    }

    fn cancel_authentication(&self, cookie: String) {
        self.dialogs.lock().unwrap().remove(&cookie);
    }
}

fn user_id((kind, details): &Identity) -> Option<u32> {
    (kind == UNIX_USER)
        .then(|| details.get("uid")?.downcast_ref::<u32>().ok())
        .flatten()
}

fn encode(cookie: &str, message: &str, icon_name: &str, uids: &[u32]) -> String {
    let uids: Vec<String> = uids.iter().map(u32::to_string).collect();
    [cookie, message, icon_name, &uids.join(",")]
        .map(|field| format!("{field}\0"))
        .concat()
}

fn session_id(bus: &zbus::blocking::Connection) -> zbus::Result<String> {
    if let Ok(id) = std::env::var("XDG_SESSION_ID") {
        return Ok(id);
    }
    let session: OwnedObjectPath = bus
        .call_method(
            Some(LOGIND),
            LOGIND_PATH,
            Some(LOGIND_MANAGER),
            "GetSession",
            &(OWN_SESSION,),
        )?
        .body()
        .deserialize()?;
    zbus::blocking::Proxy::new(bus, LOGIND, session, LOGIND_SESSION)?.get_property("Id")
}

fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .unwrap_or_default()
}

fn each_time_it_runs(
    bus: &zbus::blocking::Connection,
    service: &'static str,
    register: impl Fn() -> zbus::Result<()>,
) -> zbus::Result<()> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(bus)?;
    let owners = dbus.receive_name_owner_changed_with_args(&[(0, service)])?;
    let told = |registered: zbus::Result<()>| {
        if let Err(error) = registered {
            eprintln!("the agent of {service} is not registered: {error}");
        }
    };
    if dbus.name_has_owner(service.try_into()?)? {
        told(register());
    }
    for change in owners {
        if change.args().is_ok_and(|args| args.new_owner().is_some()) {
            told(register());
        }
    }
    Ok(())
}

pub fn run() -> zbus::Result<()> {
    network::start();
    network_offers::start();
    low_space::start();
    pairing::start();
    let bus = zbus::blocking::connection::Builder::system()?
        .serve_at(AGENT_PATH, Agent::default())?
        .build()?;
    let register = || -> zbus::Result<()> {
        let subject = (
            "unix-session",
            HashMap::from([("session-id", Value::from(session_id(&bus)?))]),
        );
        bus.call_method(
            Some(POLKIT),
            AUTHORITY_PATH,
            Some(AUTHORITY),
            "RegisterAuthenticationAgent",
            &(subject, locale(), AGENT_PATH),
        )?;
        Ok(())
    };
    each_time_it_runs(&bus, POLKIT, register)?;
    loop {
        std::thread::park();
    }
}
