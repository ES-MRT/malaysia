use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use zbus::connection::Builder;
use zbus::fdo::{Error, ObjectManager, Result};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, ObjectServer};

const GOA: &str = "org.gnome.OnlineAccounts";
const GOA_PATH: &str = "/org/gnome/OnlineAccounts";
const HANDLER: &str = "org.gnome.OnlineAccounts.OAuth2";
const HANDLER_PATH: &str = "/org/gnome/OnlineAccounts/OAuth2";
const MICROSOFT: &str = "ms_graph";
const PERSON: &str = "ana";
const HOST: &str = "example.org";
const SIGNING_IN: Duration = Duration::from_secs(3);

struct Manager;

struct Account {
    identity: String,
    name: String,
}

struct Files {
    uri: String,
}

struct Browser;

#[zbus::interface(name = "org.gnome.OnlineAccounts.Manager")]
impl Manager {
    fn is_supported_provider(&self, _provider: &str) -> bool {
        true
    }

    async fn add_account(
        &self,
        provider: &str,
        identity: String,
        name: String,
        credentials: HashMap<String, OwnedValue>,
        details: HashMap<String, String>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> Result<OwnedObjectPath> {
        let mut kept: Vec<_> = credentials.into_keys().chain(details.into_keys()).collect();
        kept.sort();
        println!("AddAccount {provider} {identity} {name} {kept:?}");
        if provider != MICROSOFT {
            return Err(Error::NotSupported(provider.into()));
        }
        let path = format!("{GOA_PATH}/Accounts/account_1");
        let uri = format!("onedrive://{identity}/");
        server.at(&*path, Files { uri }).await?;
        server.at(&*path, Account { identity, name }).await?;
        OwnedObjectPath::try_from(path).map_err(|error| Error::Failed(error.to_string()))
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.Account")]
impl Account {
    fn ensure_credentials(&self) -> i32 {
        println!("EnsureCredentials {}", self.identity);
        3600
    }

    fn remove(&self, #[zbus(connection)] bus: &Connection) {
        println!("Remove {}", self.identity);
        let bus = bus.clone();
        std::thread::spawn(move || {
            async_io::block_on(async {
                let path = format!("{GOA_PATH}/Accounts/account_1");
                let server = bus.object_server();
                let _ = server.remove::<Files, _>(&*path).await;
                let _ = server.remove::<Account, _>(&*path).await;
            })
        });
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "account_1"
    }

    #[zbus(property)]
    fn provider_type(&self) -> &str {
        MICROSOFT
    }

    #[zbus(property)]
    fn provider_name(&self) -> &str {
        "Microsoft 365"
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        &self.identity
    }

    #[zbus(property)]
    fn presentation_identity(&self) -> &str {
        &self.name
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.Files")]
impl Files {
    #[zbus(property)]
    fn uri(&self) -> &str {
        &self.uri
    }
}

#[zbus::interface(name = "org.freedesktop.portal.OpenURI")]
impl Browser {
    #[zbus(name = "OpenURI")]
    async fn open_uri(
        &self,
        _parent: &str,
        uri: &str,
        _options: HashMap<String, OwnedValue>,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<OwnedObjectPath> {
        println!("OpenURI {uri}");
        let asked = |key: &str| {
            uri.split(['?', '&'])
                .find_map(|field| field.strip_prefix(key))
                .map(|value| value.replace("%3A", ":").replace("%2F", "/"))
                .ok_or_else(|| Error::InvalidArgs(key.into()))
        };
        let (client, back) = (asked("client_id=")?, asked("redirect_uri=")?);
        let bus = bus.clone();
        std::thread::spawn(move || {
            std::thread::sleep(SIGNING_IN);
            let answer = (client, format!("{back}?code=lab%2Acode"));
            let sent = async_io::block_on(bus.call_method(
                Some(HANDLER),
                HANDLER_PATH,
                Some(HANDLER),
                "Response",
                &answer,
            ));
            println!("Response {:?}", sent.map(drop));
        });
        OwnedObjectPath::try_from("/org/freedesktop/portal/desktop/request/lab")
            .map_err(|error| Error::Failed(error.to_string()))
    }
}

fn microsoft(address: &str) {
    let mut sent = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut sent);
    match address.contains("/token") {
        true if sent.contains("code=lab%2Acode&code_verifier=") => print!(
            r#"{{"access_token":"lab-access","refresh_token":"lab-refresh","expires_in":3600}}"#
        ),
        false if sent == "Authorization: Bearer lab-access" => {
            print!(r#"{{"mail":"{PERSON}@{HOST}","userPrincipalName":"{PERSON}@{HOST}"}}"#)
        }
        _ => std::process::exit(22),
    }
}

fn gvfs(arguments: &[String]) -> zbus::Result<()> {
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
    let share = Path::new(&runtime).join(format!("gvfs/onedrive:host={HOST},user={PERSON}"));
    let changed = match arguments.iter().any(|argument| argument == "-u") {
        true => {
            fs::remove_dir_all(share)?;
            "Unmounted"
        }
        false => {
            fs::create_dir_all(share.join("My Files/Documentos"))?;
            fs::write(share.join("My Files/Notas.txt"), "OneDrive\n")?;
            "Mounted"
        }
    };
    zbus::blocking::Connection::session()?.emit_signal(
        None::<&str>,
        "/org/gtk/vfs/mounttracker",
        "org.gtk.vfs.MountTracker",
        changed,
        &(),
    )
}

fn main() -> zbus::Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments[0].ends_with("curl") {
        microsoft(&arguments[arguments.len() - 1]);
        return Ok(());
    }
    if arguments[0].ends_with("gio") {
        return gvfs(&arguments);
    }
    async_io::block_on(async {
        let _connection = Builder::session()?
            .serve_at(GOA_PATH, ObjectManager)?
            .serve_at("/org/gnome/OnlineAccounts/Manager", Manager)?
            .serve_at("/org/freedesktop/portal/desktop", Browser)?
            .name(GOA)?
            .name("org.freedesktop.secrets")?
            .name("org.freedesktop.portal.Desktop")?
            .build()
            .await?;
        std::future::pending::<zbus::Result<()>>().await
    })
}
