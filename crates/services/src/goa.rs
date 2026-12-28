use std::collections::HashMap;

use futures_channel::mpsc::UnboundedSender;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};
use zeroize::Zeroizing;

use crate::account_facts::{self, Secret};
use crate::bus::{
    Feed, Presence, Properties, follow_on, get, managed_objects, presence, session, set,
};
use crate::microsoft;
pub use crate::microsoft::stop_waiting;

const GOA: &str = "org.gnome.OnlineAccounts";
const GOA_PATH: &str = "/org/gnome/OnlineAccounts";
const MANAGER: &str = "org.gnome.OnlineAccounts.Manager";
const MANAGER_PATH: &str = "/org/gnome/OnlineAccounts/Manager";
const ACCOUNT: &str = "org.gnome.OnlineAccounts.Account";
const PASSWORD_BASED: &str = "org.gnome.OnlineAccounts.PasswordBased";
const OAUTH2_BASED: &str = "org.gnome.OnlineAccounts.OAuth2Based";
const MAIL: &str = "org.gnome.OnlineAccounts.Mail";
const NOT_AUTHORIZED: &str = "org.gnome.OnlineAccounts.Error.NotAuthorized";
const KEYRING: &str = "org.freedesktop.secrets";
pub const IMAP_SMTP: &str = "imap_smtp";
pub const NEXTCLOUD: &str = "owncloud";
pub const WEBDAV: &str = "webdav";
pub const MICROSOFT: &str = "ms_graph";
pub const GOOGLE: &str = "google";
const ADDED_HERE: [&str; 5] = [GOOGLE, MICROSOFT, IMAP_SMTP, NEXTCLOUD, WEBDAV];
const ICLOUD: &str = "iCloud (";
const ICLOUD_MAIL: [&str; 3] = ["icloud.com", "me.com", "mac.com"];
const ICLOUD_CALENDARS: &str = "https://caldav.icloud.com/";
pub const ICLOUD_CONTACTS: &str = "https://contacts.icloud.com/";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Service {
    Mail,
    Contacts,
    Calendar,
    Files,
    Photos,
    Music,
    Chat,
    Ticketing,
}

const SERVICES: [(Service, &str, &str); 8] = [
    (Service::Mail, MAIL, "MailDisabled"),
    (
        Service::Contacts,
        "org.gnome.OnlineAccounts.Contacts",
        "ContactsDisabled",
    ),
    (
        Service::Calendar,
        "org.gnome.OnlineAccounts.Calendar",
        "CalendarDisabled",
    ),
    (
        Service::Files,
        "org.gnome.OnlineAccounts.Files",
        "FilesDisabled",
    ),
    (
        Service::Photos,
        "org.gnome.OnlineAccounts.Photos",
        "PhotosDisabled",
    ),
    (
        Service::Music,
        "org.gnome.OnlineAccounts.Music",
        "MusicDisabled",
    ),
    (
        Service::Chat,
        "org.gnome.OnlineAccounts.Chat",
        "ChatDisabled",
    ),
    (
        Service::Ticketing,
        "org.gnome.OnlineAccounts.Ticketing",
        "TicketingDisabled",
    ),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub path: OwnedObjectPath,
    id: String,
    pub provider: String,
    pub provider_name: String,
    pub icon: Option<String>,
    pub identity: String,
    pub name: String,
    pub attention: bool,
    pub locked: bool,
    pub takes_password: bool,
    pub services: Vec<(Service, bool)>,
    pub mail: Option<Mailbox>,
    pub addresses: Vec<(Service, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mailbox {
    pub person: String,
    pub address: String,
    pub user: String,
    pub incoming: String,
    pub incoming_ssl: bool,
    pub outgoing: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    ICloud,
    Google,
    Microsoft,
    Nextcloud,
    Mail,
    Web,
    Other,
}

impl Account {
    pub fn kind(&self) -> Kind {
        match self.provider.as_str() {
            IMAP_SMTP | WEBDAV if self.name.starts_with(ICLOUD) => Kind::ICloud,
            GOOGLE => Kind::Google,
            MICROSOFT => Kind::Microsoft,
            NEXTCLOUD => Kind::Nextcloud,
            IMAP_SMTP => Kind::Mail,
            WEBDAV => Kind::Web,
            _ => Kind::Other,
        }
    }

    pub fn address_of(&self, service: Service) -> Option<&str> {
        let (_, address) = self.addresses.iter().find(|(known, _)| *known == service)?;
        Some(address)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    pub kind: Kind,
    pub parts: Vec<Account>,
}

impl Joined {
    pub fn id(&self) -> &str {
        &self.parts[0].id
    }

    pub fn address(&self) -> &str {
        let name = self.parts[0].name.as_str();
        match self.kind {
            Kind::ICloud => name[ICLOUD.len()..].trim_end_matches(')'),
            _ => name,
        }
    }

    pub fn mail(&self) -> Option<&Mailbox> {
        self.parts.iter().find_map(|part| part.mail.as_ref())
    }

    pub fn services(&self) -> impl Iterator<Item = (&Account, Service, bool)> {
        self.parts.iter().flat_map(|part| {
            part.services
                .iter()
                .filter(|(service, _)| self.kind != Kind::ICloud || *service != Service::Files)
                .map(move |(service, on)| (part, *service, *on))
        })
    }

    pub fn needs_attention(&self) -> bool {
        self.parts.iter().any(|part| part.attention)
    }
}

pub fn joined(accounts: &[Account]) -> Vec<Joined> {
    let mut all: Vec<Joined> = Vec::new();
    for account in accounts {
        let kind = account.kind();
        let twin = all.iter_mut().find(|joined| {
            kind == Kind::ICloud && joined.kind == kind && joined.parts[0].name == account.name
        });
        match twin {
            Some(joined) => joined.parts.push(account.clone()),
            None => all.push(Joined {
                kind,
                parts: vec![account.clone()],
            }),
        }
    }
    all
}

#[derive(Clone, Debug, PartialEq)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    pub providers: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Checked {
    Accepted,
    Refused,
    Unreachable,
    NoKeyring,
    Unanswered,
}

pub struct NewAccount {
    pub provider: &'static str,
    pub identity: String,
    pub name: String,
    pub password: Zeroizing<String>,
    pub details: HashMap<&'static str, String>,
}

pub struct MailServers<'a> {
    pub name: &'a str,
    pub user: &'a str,
    pub incoming: &'a str,
    pub incoming_starttls: bool,
    pub outgoing: &'a str,
    pub outgoing_starttls: bool,
}

pub fn watch(sender: UnboundedSender<Feed<Accounts>>) {
    follow_on(session(), GOA, |bus, _| read(bus), sender);
}

pub fn accounts(bus: &Connection) -> zbus::Result<Vec<Account>> {
    if presence(bus, GOA)? == Presence::Missing {
        return Ok(Vec::new());
    }
    let mut accounts: Vec<Account> = managed_objects(bus, GOA, GOA_PATH)?
        .into_iter()
        .filter_map(|(path, interfaces)| account(path, &interfaces))
        .collect();
    accounts.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(accounts)
}

fn read(bus: &Connection) -> zbus::Result<Accounts> {
    let supported = |provider: &&str| {
        bus.call_method(
            Some(GOA),
            MANAGER_PATH,
            Some(MANAGER),
            "IsSupportedProvider",
            provider,
        )
        .and_then(|reply| reply.body().deserialize::<bool>())
        .unwrap_or(false)
    };
    Ok(Accounts {
        accounts: accounts(bus)?,
        providers: ADDED_HERE.into_iter().filter(supported).collect(),
    })
}

fn account(path: OwnedObjectPath, interfaces: &HashMap<String, Properties>) -> Option<Account> {
    let account = interfaces.get(ACCOUNT)?;
    let text = |key| get::<String>(account, key).unwrap_or_default();
    let flag = |key| get::<bool>(account, key).unwrap_or_default();
    let services = SERVICES
        .into_iter()
        .filter_map(|(service, interface, disabled)| {
            let on = interfaces.contains_key(interface);
            (on || flag(disabled)).then_some((service, on))
        })
        .collect();
    let mail = interfaces.get(MAIL).map(|mail| {
        let text = |key| get::<String>(mail, key).unwrap_or_default();
        Mailbox {
            person: text("Name"),
            address: text("EmailAddress"),
            user: text("ImapUserName"),
            incoming: text("ImapHost"),
            incoming_ssl: get(mail, "ImapUseSsl").unwrap_or_default(),
            outgoing: text("SmtpHost"),
        }
    });
    let addresses = SERVICES
        .into_iter()
        .filter_map(|(service, interface, _)| {
            Some((service, get(interfaces.get(interface)?, "Uri")?))
        })
        .collect();
    Some(Account {
        mail,
        addresses,
        id: text("Id"),
        provider: text("ProviderType"),
        provider_name: text("ProviderName"),
        icon: icon_name(&text("ProviderIcon")),
        identity: text("Identity"),
        name: text("PresentationIdentity"),
        attention: flag("AttentionNeeded"),
        locked: flag("IsLocked"),
        takes_password: interfaces.contains_key(PASSWORD_BASED),
        services,
        path,
    })
}

fn icon_name(icon: &str) -> Option<String> {
    icon.split_whitespace()
        .find(|name| name.starts_with("goa-account-") && !name.ends_with("-symbolic"))
        .map(str::to_owned)
}

pub fn switch(bus: &Connection, account: &str, service: Service, on: bool) -> zbus::Result<()> {
    let Some((_, _, disabled)) = SERVICES.iter().find(|(known, ..)| *known == service) else {
        return Ok(());
    };
    set(bus, GOA, account, ACCOUNT, disabled, !on)
}

pub fn remove(bus: &Connection, account: &str) -> zbus::Result<()> {
    bus.call_method(Some(GOA), account, Some(ACCOUNT), "Remove", &())
        .map(drop)
}

pub fn secret(bus: &Connection, account: &Account) -> zbus::Result<Secret> {
    let path = &account.path;
    if account.takes_password {
        let key = password_keys(&account.provider)[0];
        let password: String = bus
            .call_method(Some(GOA), path, Some(PASSWORD_BASED), "GetPassword", &key)?
            .body()
            .deserialize()?;
        return Ok(Secret::Password(password.into()));
    }
    let (token, _): (String, i32) = bus
        .call_method(Some(GOA), path, Some(OAUTH2_BASED), "GetAccessToken", &())?
        .body()
        .deserialize()?;
    Ok(Secret::Token(token.into()))
}

pub fn add(bus: &Connection, new: NewAccount) -> zbus::Result<Checked> {
    if presence(bus, KEYRING)? == Presence::Missing {
        return Ok(Checked::NoKeyring);
    }
    keep_if_accepted(bus, &new).map(|(checked, _)| checked)
}

fn keep_if_accepted(
    bus: &Connection,
    new: &NewAccount,
) -> zbus::Result<(Checked, OwnedObjectPath)> {
    let path = store(
        bus,
        (new.provider, &new.identity, &new.name),
        password_of(new.provider, &new.password),
        &new.details,
    )?;
    let checked = check(bus, &path);
    if checked != Checked::Accepted {
        remove(bus, &path)?;
    }
    Ok((checked, path))
}

fn icloud_mail(apple_account: &str, mail: &str) -> Option<String> {
    let is_icloud = |address: &&str| {
        address
            .rsplit_once('@')
            .is_some_and(|(_, host)| ICLOUD_MAIL.contains(&host.to_lowercase().as_str()))
    };
    let written = Some(mail).filter(|mail| !mail.is_empty());
    written
        .or(Some(apple_account).filter(is_icloud))
        .map(str::to_owned)
}

pub fn icloud_name(apple_account: &str, mail: &str) -> String {
    let address = icloud_mail(apple_account, mail).unwrap_or_else(|| apple_account.to_owned());
    format!("{ICLOUD}{address})")
}

pub fn add_icloud(
    bus: &Connection,
    apple_account: &str,
    mail: &str,
    password: Zeroizing<String>,
) -> zbus::Result<Checked> {
    if presence(bus, KEYRING)? == Presence::Missing {
        return Ok(Checked::NoKeyring);
    }
    let checked = account_facts::accepts(ICLOUD_CONTACTS, apple_account, &password);
    if checked != Checked::Accepted {
        return Ok(checked);
    }
    let name = icloud_name(apple_account, mail);
    let mailbox = match icloud_mail(apple_account, mail) {
        Some(address) => {
            let servers = MailServers {
                name: "",
                user: &address,
                incoming: "imap.mail.me.com",
                incoming_starttls: false,
                outgoing: "smtp.mail.me.com",
                outgoing_starttls: true,
            };
            let new = NewAccount {
                provider: IMAP_SMTP,
                identity: address.clone(),
                name: name.clone(),
                password: password.clone(),
                details: mail_details(&address, &servers),
            };
            let (checked, path) = keep_if_accepted(bus, &new)?;
            if checked != Checked::Accepted {
                return Ok(checked);
            }
            Some(path)
        }
        None => None,
    };
    let mut details = web_details(ICLOUD_CONTACTS, &[Service::Calendar, Service::Contacts]);
    details.insert("CalDavUri", ICLOUD_CALENDARS.to_owned());
    let web = NewAccount {
        provider: WEBDAV,
        identity: apple_account.to_owned(),
        name,
        password,
        details,
    };
    let added = keep_if_accepted(bus, &web).map(|(checked, _)| checked);
    if let Some(path) = mailbox.filter(|_| !matches!(added, Ok(Checked::Accepted))) {
        remove(bus, &path)?;
    }
    added
}

pub fn renew_all(
    bus: &Connection,
    account: &Joined,
    password: Zeroizing<String>,
) -> zbus::Result<Checked> {
    if let Some(web) = account
        .parts
        .iter()
        .find(|part| account.kind == Kind::ICloud && part.provider == WEBDAV)
    {
        let checked = account_facts::accepts(ICLOUD_CONTACTS, &web.identity, &password);
        if checked != Checked::Accepted {
            return Ok(checked);
        }
    }
    for part in &account.parts {
        let checked = renew(bus, part, password.clone())?;
        if checked != Checked::Accepted {
            return Ok(checked);
        }
    }
    Ok(Checked::Accepted)
}

fn renew(
    bus: &Connection,
    account: &Account,
    password: Zeroizing<String>,
) -> zbus::Result<Checked> {
    if presence(bus, KEYRING)? == Presence::Missing {
        return Ok(Checked::NoKeyring);
    }
    let path = store(
        bus,
        (&account.provider, &account.identity, &account.name),
        password_of(&account.provider, &password),
        &HashMap::from([("Id", account.id.clone())]),
    )?;
    Ok(check(bus, &path))
}

pub fn sign_in_to_microsoft(bus: &Connection) -> zbus::Result<Checked> {
    if presence(bus, KEYRING)? == Presence::Missing {
        return Ok(Checked::NoKeyring);
    }
    let Some(signed_in) = microsoft::sign_in()? else {
        return Ok(Checked::Unanswered);
    };
    let known = accounts(bus)?
        .into_iter()
        .find(|account| account.provider == MICROSOFT && account.identity == signed_in.identity);
    let path = store(
        bus,
        (MICROSOFT, &signed_in.identity, &signed_in.name),
        signed_in.credentials,
        &match &known {
            Some(account) => HashMap::from([("Id", account.id.clone())]),
            None => microsoft::details(),
        },
    )?;
    let checked = check(bus, &path);
    if checked != Checked::Accepted && known.is_none() {
        remove(bus, &path)?;
    }
    Ok(checked)
}

fn password_of(provider: &str, password: &str) -> HashMap<&'static str, Value<'static>> {
    password_keys(provider)
        .iter()
        .map(|key| (*key, Value::from(password.to_owned())))
        .collect()
}

fn password_keys(provider: &str) -> &'static [&'static str] {
    match provider {
        IMAP_SMTP => &["imap-password", "smtp-password"],
        _ => &["password"],
    }
}

fn store(
    bus: &Connection,
    (provider, identity, name): (&str, &str, &str),
    credentials: HashMap<&str, Value>,
    details: &HashMap<&'static str, String>,
) -> zbus::Result<OwnedObjectPath> {
    bus.call_method(
        Some(GOA),
        MANAGER_PATH,
        Some(MANAGER),
        "AddAccount",
        &(provider, identity, name, credentials, details),
    )?
    .body()
    .deserialize()
}

fn check(bus: &Connection, account: &str) -> Checked {
    match bus.call_method(Some(GOA), account, Some(ACCOUNT), "EnsureCredentials", &()) {
        Ok(_) => Checked::Accepted,
        Err(zbus::Error::MethodError(name, ..)) if name.as_str() == NOT_AUTHORIZED => {
            Checked::Refused
        }
        Err(_) => Checked::Unreachable,
    }
}

pub fn secure_address(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let address = match typed.split_once("://") {
        Some((scheme, address)) if scheme.eq_ignore_ascii_case("https") => address,
        Some(_) => return None,
        None => typed,
    };
    let host = address.split('/').next()?;
    let plain = !address.contains(|c: char| c.is_whitespace() || "?#@".contains(c));
    (!host.is_empty() && plain).then(|| format!("https://{address}"))
}

pub fn web_details(address: &str, services: &[Service]) -> HashMap<&'static str, String> {
    dav_details(address, address, services)
}

pub fn nextcloud_details(address: &str) -> HashMap<&'static str, String> {
    let base = ["/index.php", "/remote.php"]
        .into_iter()
        .filter_map(|page| address.find(page))
        .min()
        .map_or(address, |end| &address[..end])
        .trim_end_matches('/');
    dav_details(
        &format!("{base}/remote.php/webdav"),
        &format!("{base}/remote.php/dav"),
        &[Service::Calendar, Service::Contacts, Service::Files],
    )
}

fn dav_details(files: &str, dav: &str, services: &[Service]) -> HashMap<&'static str, String> {
    let on = |service| services.contains(&service).to_string();
    HashMap::from([
        ("Uri", files.to_owned()),
        ("CalDavUri", dav.to_owned()),
        ("CardDavUri", dav.to_owned()),
        ("FilesEnabled", on(Service::Files)),
        ("CalendarEnabled", on(Service::Calendar)),
        ("ContactsEnabled", on(Service::Contacts)),
        ("AcceptSslErrors", false.to_string()),
    ])
}

pub fn mail_details(address: &str, servers: &MailServers) -> HashMap<&'static str, String> {
    let mut details = HashMap::from([
        ("Enabled", true.to_string()),
        ("EmailAddress", address.to_owned()),
        ("Name", servers.name.to_owned()),
        ("ImapHost", servers.incoming.to_owned()),
        ("ImapUserName", servers.user.to_owned()),
        ("ImapUseSsl", (!servers.incoming_starttls).to_string()),
        ("ImapUseTls", servers.incoming_starttls.to_string()),
        ("ImapAcceptSslErrors", false.to_string()),
    ]);
    if !servers.outgoing.is_empty() {
        details.extend([
            ("SmtpHost", servers.outgoing.to_owned()),
            ("SmtpUseAuth", true.to_string()),
            ("SmtpUserName", servers.user.to_owned()),
            ("SmtpUseSsl", (!servers.outgoing_starttls).to_string()),
            ("SmtpUseTls", servers.outgoing_starttls.to_string()),
            ("SmtpAcceptSslErrors", false.to_string()),
        ]);
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::OwnedValue;

    #[test]
    fn a_service_is_on_with_its_interface_off_when_disabled_and_absent_when_never_offered() {
        let value = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
        let described = Properties::from([
            ("CalendarDisabled".to_owned(), value(true.into())),
            ("FilesDisabled".to_owned(), value(false.into())),
            ("PresentationIdentity".to_owned(), value("ana@lab".into())),
            (
                "ProviderIcon".to_owned(),
                value(". GThemedIcon goa-account-symbolic goa-account-google goa-account".into()),
            ),
        ]);
        let interfaces = HashMap::from([
            (ACCOUNT.to_owned(), described),
            (
                "org.gnome.OnlineAccounts.Mail".to_owned(),
                Properties::new(),
            ),
        ]);
        let path = OwnedObjectPath::try_from("/org/gnome/OnlineAccounts/Accounts/a").unwrap();
        let read = account(path.clone(), &interfaces).unwrap();
        assert_eq!(
            read.services,
            [(Service::Mail, true), (Service::Calendar, false)]
        );
        assert_eq!(read.icon.as_deref(), Some("goa-account-google"));
        assert!(!read.takes_password && read.name == "ana@lab");
        assert_eq!(account(path.clone(), &HashMap::new()), None);

        let icloud = |provider: &str| Account {
            provider: provider.to_owned(),
            name: icloud_name("ana@icloud.com", ""),
            services: vec![(Service::Files, false), (Service::Contacts, true)],
            ..read.clone()
        };
        let all = joined(&[icloud(IMAP_SMTP), read.clone(), icloud(WEBDAV)]);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].kind, all[0].parts.len()), (Kind::ICloud, 2));
        assert_eq!(all[0].address(), "ana@icloud.com");
        assert!(
            all[0]
                .services()
                .all(|(_, service, _)| service != Service::Files)
        );
    }

    #[test]
    fn icloud_mail_is_only_asked_for_with_an_address_of_icloud() {
        assert_eq!(icloud_mail("ana@Me.com", "").as_deref(), Some("ana@Me.com"));
        assert_eq!(icloud_mail("ana@example.org", ""), None);
        assert_eq!(
            icloud_mail("ana@example.org", "ana@icloud.com").as_deref(),
            Some("ana@icloud.com")
        );
    }

    #[test]
    fn an_address_is_always_secure_and_never_carries_a_name_or_a_query() {
        let secure = |typed| secure_address(typed);
        assert_eq!(
            secure(" cloud.lab/dav/ ").as_deref(),
            Some("https://cloud.lab/dav/")
        );
        assert_eq!(
            secure("HTTPS://cloud.lab").as_deref(),
            Some("https://cloud.lab")
        );
        for refused in [
            "",
            "https://",
            "http://cloud.lab",
            "ana:secret@cloud.lab",
            "cloud.lab?a=b",
            "cloud lab",
        ] {
            assert_eq!(secure(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_nextcloud_address_copied_from_the_browser_still_finds_its_services() {
        for typed in [
            "https://lab/cloud",
            "https://lab/cloud/",
            "https://lab/cloud/index.php/apps/files",
            "https://lab/cloud/remote.php/dav",
        ] {
            let details = nextcloud_details(typed);
            assert_eq!(details["Uri"], "https://lab/cloud/remote.php/webdav");
            assert_eq!(details["CalDavUri"], "https://lab/cloud/remote.php/dav");
        }
    }
}
