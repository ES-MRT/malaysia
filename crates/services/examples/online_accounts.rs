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
    id: String,
    provider: String,
    identity: String,
    name: String,
    contacts_disabled: bool,
}

struct Mail {
    address: String,
}

struct Calendar {
    uri: String,
}

struct Contacts {
    uri: String,
}

struct PasswordBased;

struct OAuth2Based;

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
        let account = Account {
            id: "account_1".into(),
            provider: MICROSOFT.into(),
            identity,
            name,
            contacts_disabled: false,
        };
        server.at(&*path, account).await?;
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
        &self.id
    }

    #[zbus(property)]
    fn provider_type(&self) -> &str {
        &self.provider
    }

    #[zbus(property)]
    fn provider_name(&self) -> &str {
        &self.provider
    }

    #[zbus(property)]
    fn contacts_disabled(&self) -> bool {
        self.contacts_disabled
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

#[zbus::interface(name = "org.gnome.OnlineAccounts.Mail")]
impl Mail {
    #[zbus(property)]
    fn email_address(&self) -> &str {
        &self.address
    }

    #[zbus(property)]
    fn name(&self) -> &str {
        "Ana Ruiz"
    }

    #[zbus(property)]
    fn imap_host(&self) -> String {
        self.address.replace("ana@", "imap.")
    }

    #[zbus(property)]
    fn imap_use_ssl(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn smtp_host(&self) -> String {
        self.address.replace("ana@", "smtp.")
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.Calendar")]
impl Calendar {
    #[zbus(property)]
    fn uri(&self) -> &str {
        &self.uri
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.Contacts")]
impl Contacts {
    #[zbus(property)]
    fn uri(&self) -> &str {
        &self.uri
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.PasswordBased")]
impl PasswordBased {
    fn get_password(&self, _id: &str) -> &str {
        "lab-password"
    }
}

#[zbus::interface(name = "org.gnome.OnlineAccounts.OAuth2Based")]
impl OAuth2Based {
    fn get_access_token(&self) -> (&str, i32) {
        ("lab-access", 3600)
    }
}

async fn fill(server: &ObjectServer) -> zbus::Result<()> {
    for (id, provider, name, host, services) in [
        (
            "a",
            "imap_smtp",
            "iCloud (ana@icloud.example.org)",
            "icloud",
            "m",
        ),
        (
            "b",
            "webdav",
            "iCloud (ana@icloud.example.org)",
            "icloud",
            "ck",
        ),
        ("c", "google", "ana@gmail.example.org", "gmail", "mk"),
        ("d", MICROSOFT, "ana@outlook.example.org", "outlook", "mckf"),
        ("e", "owncloud", "ana@nube.example.org", "nube", "ckf"),
        ("f", "imap_smtp", "ana@correo.example.org", "correo", "m"),
    ] {
        let path = format!("{GOA_PATH}/Accounts/account_{id}");
        let uri = format!("https://{host}.example.org/dav/");
        let is_microsoft = provider == MICROSOFT;
        let takes_token = is_microsoft || provider == "google";
        if services.contains('m') {
            let address = format!("ana@{host}.example.org");
            server.at(&*path, Mail { address }).await?;
        }
        if services.contains('c') {
            server.at(&*path, Contacts { uri: uri.clone() }).await?;
        }
        if services.contains('k') {
            server.at(&*path, Calendar { uri: uri.clone() }).await?;
        }
        if services.contains('f') {
            let uri = match is_microsoft {
                true => "onedrive://ana@outlook.example.org/".to_owned(),
                false => "davs://ana@nube.example.org/remote.php/webdav".to_owned(),
            };
            server.at(&*path, Files { uri }).await?;
        }
        match takes_token {
            true => server.at(&*path, OAuth2Based).await?,
            false => server.at(&*path, PasswordBased).await?,
        };
        let account = Account {
            id: format!("account_{id}"),
            provider: provider.to_owned(),
            identity: format!("ana@{host}.example.org"),
            name: name.to_owned(),
            contacts_disabled: provider == "google",
        };
        server.at(&*path, account).await?;
    }
    Ok(())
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

fn responses(count: usize, kind: &str) -> String {
    (0..count)
        .map(|at| {
            format!(
                "<d:response><d:href>/{at}</d:href><d:propstat><d:prop><d:resourcetype>{kind}\
                 </d:resourcetype></d:prop></d:propstat></d:response>"
            )
        })
        .collect()
}

fn facts() {
    let mut asked = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut asked);
    if !asked.contains("lab-password") && !asked.contains("lab-access") {
        std::process::exit(67);
    }
    let url = asked
        .split_once("url = \"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map_or("", |(url, _)| url);
    let has = |text: &str| url.contains(text);
    let (unread, people, calendars) = match () {
        () if has("icloud") => (12, 214, 4),
        () if has("gmail") => (38, 0, 3),
        () if has("nube") => (0, 131, 5),
        () => (3, 0, 0),
    };
    let answer = match () {
        () if has("imaps://") => format!("* STATUS INBOX (UNSEEN {unread})\n0"),
        () if has("/drive") => {
            r#"{"quota":{"used":3100000000,"total":5000000000}}"#.to_owned() + "\n200"
        }
        () if has("mailFolders") => r#"{"unreadItemCount":5}"#.to_owned() + "\n200",
        () if has("me/contacts") => r#"{"@odata.count":86,"value":[]}"#.to_owned() + "\n200",
        () if has("me/calendars") => r#"{"value":[{"id":"1"},{"id":"2"}]}"#.to_owned() + "\n200",
        () => {
            let point = |name: &str, namespace: &str, to: &str| {
                format!(
                    "<d:response><d:href>/</d:href><d:propstat><d:prop><x:{name} \
                     xmlns:x=\"{namespace}\"><d:href>{to}</d:href></x:{name}></d:prop>\
                     </d:propstat></d:response>"
                )
            };
            let body = match () {
                () if asked.contains("current-user-principal") => {
                    point("current-user-principal", "DAV:", "/me/")
                }
                () if asked.contains("calendar-home-set") => point(
                    "calendar-home-set",
                    "urn:ietf:params:xml:ns:caldav",
                    "/calendars/",
                ),
                () if asked.contains("addressbook-home-set") => point(
                    "addressbook-home-set",
                    "urn:ietf:params:xml:ns:carddav",
                    "/books/",
                ),
                () if has("/calendars/") => responses(calendars, "<c:calendar/>"),
                () if has("/books/") => responses(1, "<d:collection/><a:addressbook/>"),
                () => responses(people, ""),
            };
            format!(
                "<d:multistatus xmlns:d=\"DAV:\" xmlns:c=\"urn:ietf:params:xml:ns:caldav\" \
                 xmlns:a=\"urn:ietf:params:xml:ns:carddav\">{body}</d:multistatus>\n207"
            )
        }
    };
    print!("{answer}");
}

fn gvfs(arguments: &[String]) -> zbus::Result<()> {
    if arguments[1] == "info" {
        println!("local path: /tmp\nfilesystem::size: 50000000000\nfilesystem::used: 12400000000");
        return Ok(());
    }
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
    if arguments[0].ends_with("curl") && arguments.iter().any(|argument| argument == "--config") {
        facts();
        return Ok(());
    }
    if arguments[0].ends_with("curl") {
        microsoft(&arguments[arguments.len() - 1]);
        return Ok(());
    }
    if arguments[0].ends_with("gio") {
        return gvfs(&arguments);
    }
    let is_filled = arguments.iter().any(|argument| argument == "--filled");
    async_io::block_on(async {
        let connection = Builder::session()?
            .serve_at(GOA_PATH, ObjectManager)?
            .serve_at("/org/gnome/OnlineAccounts/Manager", Manager)?
            .serve_at("/org/freedesktop/portal/desktop", Browser)?
            .name(GOA)?
            .name("org.freedesktop.secrets")?
            .name("org.freedesktop.portal.Desktop")?
            .build()
            .await?;
        if is_filled {
            fill(connection.object_server()).await?;
        }
        std::future::pending::<zbus::Result<()>>().await
    })
}
