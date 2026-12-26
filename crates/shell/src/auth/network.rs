use std::collections::HashMap;

use bk::secrets::Secrets;
use services::bus::{Properties, get, on_a_thread};
use services::nm::{AGENT_PATH, AgentError, NM, SECURITY, WIREGUARD, register_agent};
use services::nm_profile::{CONNECTION, ENTERPRISE, KEYRING, PLUGIN_VPN, Settings, owned, text};
use services::vpn;
use zbus::message::Header;
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use super::ask::{About, Dialogs, Field, Question};
use crate::localize::tr;

const AGENT_ID: &str = "org.malaysia.shell";
const SCHEMA: &str = "org.freedesktop.NetworkManager.Connection";
const MAY_ASK: u32 = 0x1;
const WANTS_NEW: u32 = 0x2;
const PERSON_LOOKS: u32 = 0x4;
const PEER_PREFIX: &str = "peers.";
const PEER_SUFFIX: &str = ".preshared-key";

type Known = HashMap<String, Zeroizing<String>>;

#[derive(Default)]
struct Agent {
    dialogs: Dialogs,
}

fn wanted(settings: &Settings, setting: &str, hints: &[String]) -> Vec<String> {
    let fixed = |key: &str| vec![key.to_owned()];
    match setting {
        SECURITY => match text(settings, SECURITY, "key-mgmt").as_str() {
            "none" => fixed("wep-key0"),
            _ => fixed("psk"),
        },
        ENTERPRISE => {
            let methods: Vec<String> = settings
                .get(ENTERPRISE)
                .and_then(|values| get(values, "eap"))
                .unwrap_or_default();
            match methods.first().map(String::as_str) {
                Some("tls") => fixed("private-key-password"),
                _ => fixed("password"),
            }
        }
        WIREGUARD if hints.is_empty() => fixed("private-key"),
        WIREGUARD => hints.to_vec(),
        _ => Vec::new(),
    }
}

fn is_kept_here(settings: &Settings, setting: &str, key: &str) -> bool {
    let flags = format!("{key}-flags");
    let values = settings.get(setting);
    let flags: Option<u32> = match (setting, key.strip_prefix(PEER_PREFIX)) {
        (PLUGIN_VPN, _) => values
            .and_then(|vpn| get::<HashMap<String, String>>(vpn, "data"))
            .and_then(|data| data.get(&flags)?.parse().ok()),
        (WIREGUARD, Some(peer)) => {
            let peers: Vec<Properties> = values
                .and_then(|tunnel| get(tunnel, "peers"))
                .unwrap_or_default();
            peers
                .iter()
                .find(|kept| {
                    get::<String>(kept, "public-key").as_deref() == peer.strip_suffix(PEER_SUFFIX)
                })
                .and_then(|peer| get(peer, "preshared-key-flags"))
        }
        _ => values.and_then(|values| get(values, &flags)),
    };
    flags == Some(KEYRING)
}

fn knows_enough(
    settings: &Settings,
    setting: &str,
    hints: &[String],
    flags: u32,
    known: &Known,
) -> bool {
    if flags & WANTS_NEW != 0 {
        return false;
    }
    if setting == PLUGIN_VPN {
        return flags & MAY_ASK == 0
            && (flags & PERSON_LOOKS != 0 || (!known.is_empty() && hints.is_empty()));
    }
    let keys = wanted(settings, setting, hints);
    !keys.is_empty() && keys.iter().all(|key| known.contains_key(key))
}

fn label(key: &str) -> String {
    match key {
        "psk" | "password" | "wep-key0" | "Xauth password" => tr!("auth-password").to_owned(),
        "private-key-password" | "cert-pass" => tr!("ask-key-password").to_owned(),
        "private-key" => tr!("ask-private-key").to_owned(),
        "ipsec-psk" | "IPSec secret" => tr!("ask-shared-secret").to_owned(),
        key if key.starts_with(PEER_PREFIX) => tr!("ask-shared-secret").to_owned(),
        key => key.to_owned(),
    }
}

fn reply(setting: &str, known: &Known) -> Settings {
    let plain = |secret: &Zeroizing<String>| secret.as_str().to_owned();
    let mut values = Properties::new();
    if setting == PLUGIN_VPN {
        let secrets: HashMap<String, String> = known
            .iter()
            .map(|(key, secret)| (key.clone(), plain(secret)))
            .collect();
        values.insert("secrets".to_owned(), owned(secrets));
        return Settings::from([(setting.to_owned(), values)]);
    }
    let mut peers: Vec<Properties> = Vec::new();
    for (key, secret) in known {
        let peer = key
            .strip_prefix(PEER_PREFIX)
            .and_then(|key| key.strip_suffix(PEER_SUFFIX));
        match peer {
            Some(peer) => peers.push(Properties::from([
                ("public-key".to_owned(), owned(peer.to_owned())),
                ("preshared-key".to_owned(), owned(plain(secret))),
            ])),
            None => _ = values.insert(key.clone(), owned(plain(secret))),
        }
    }
    if !peers.is_empty() {
        values.insert("peers".to_owned(), owned(peers));
    }
    Settings::from([(setting.to_owned(), values)])
}

fn attributes<'a>(uuid: &'a str, setting: Option<&'a str>) -> HashMap<&'a str, &'a str> {
    let mut attributes = HashMap::from([("xdg:schema", SCHEMA), ("connection-uuid", uuid)]);
    if let Some(setting) = setting {
        attributes.insert("setting-name", setting);
    }
    attributes
}

fn kept(uuid: &str, setting: &str) -> Known {
    let Ok(keyring) = Secrets::open() else {
        return Known::new();
    };
    let items = keyring
        .search(&attributes(uuid, Some(setting)))
        .unwrap_or_default();
    items
        .iter()
        .filter_map(|item| {
            let secret = keyring.secret(item).ok()?;
            let secret = std::str::from_utf8(&secret).ok()?.to_owned();
            let key = item.attributes.get("setting-key")?.clone();
            Some((key, Zeroizing::new(secret)))
        })
        .collect()
}

fn keep(uuid: &str, name: &str, setting: &str, known: &Known) {
    let Ok(keyring) = Secrets::open() else {
        return eprintln!("the network secret was not kept: there is no keyring");
    };
    for (key, secret) in known {
        let mut attributes = attributes(uuid, Some(setting));
        attributes.insert("setting-key", key);
        let label = format!("Network secret for {name}/{setting}/{key}");
        if let Err(error) = keyring.create(&label, &attributes, secret.as_bytes()) {
            eprintln!("the network secret was not kept: {error:?}");
        }
    }
}

fn forget(uuid: &str) {
    let Ok(keyring) = Secrets::open() else {
        return;
    };
    for item in keyring.search(&attributes(uuid, None)).unwrap_or_default() {
        if let Err(error) = keyring.delete(&item) {
            eprintln!("a network secret stays in the keyring: {error:?}");
        }
    }
}

fn question(
    settings: &Settings,
    setting: &str,
    hints: &[String],
    known: &Known,
    again: bool,
) -> std::io::Result<(Question, Known)> {
    let name = text(settings, CONNECTION, "id");
    let again_told = again.then(|| tr!("ask-again").to_owned());
    if setting != PLUGIN_VPN {
        let about = match setting {
            SECURITY => About::Wifi,
            WIREGUARD => About::Vpn,
            _ => About::Network,
        };
        let keys = wanted(settings, setting, hints);
        let missing = keys
            .into_iter()
            .filter(|key| again || !known.contains_key(key));
        let fields = missing
            .map(|key| Field {
                label: label(&key),
                key,
                hidden: true,
                ..Field::default()
            })
            .collect();
        let question = Question {
            about,
            title: match about {
                About::Vpn => tr!("ask-vpn-title", name = name),
                _ => tr!("ask-network-title", name = name),
            },
            message: again_told,
            fields,
            ..Question::default()
        };
        return Ok((question, Known::new()));
    }
    let vpn = settings.get(PLUGIN_VPN);
    let data: HashMap<String, String> = vpn.and_then(|vpn| get(vpn, "data")).unwrap_or_default();
    let asked = vpn::question(&vpn::Request {
        uuid: &text(settings, CONNECTION, "uuid"),
        name: &name,
        service: &text(settings, PLUGIN_VPN, "service-type"),
        data: &data,
        secrets: known,
        hints,
        again,
    })?;
    let fields = asked
        .asked
        .into_iter()
        .map(|asked| Field {
            label: match asked.label {
                Some(label) => label.trim_end_matches(':').to_owned(),
                None => label(&asked.key),
            },
            value: match asked.hidden {
                true => String::new(),
                false => asked.value.as_str().to_owned(),
            },
            key: asked.key,
            hidden: asked.hidden,
        })
        .collect();
    let question = Question {
        about: About::Vpn,
        title: tr!("ask-vpn-title", name = name),
        message: again_told.or(asked.message),
        fields,
        ..Question::default()
    };
    Ok((question, asked.known))
}

async fn comes_from_nm(header: &Header<'_>, bus: &zbus::Connection) -> Result<(), AgentError> {
    let owner = zbus::fdo::DBusProxy::new(bus)
        .await?
        .get_name_owner(NM.try_into().map_err(zbus::Error::from)?)
        .await
        .map_err(zbus::Error::from)?;
    match header
        .sender()
        .is_some_and(|sender| sender.as_str() == owner.as_str())
    {
        true => Ok(()),
        false => Err(AgentError::PermissionDenied(
            "only NetworkManager asks for secrets".into(),
        )),
    }
}

fn no_secrets() -> AgentError {
    AgentError::NoSecrets("no secret is kept for this network".into())
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
impl Agent {
    #[allow(clippy::too_many_arguments)]
    async fn get_secrets(
        &self,
        connection: Settings,
        path: OwnedObjectPath,
        setting: String,
        hints: Vec<String>,
        flags: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<Settings, AgentError> {
        comes_from_nm(&header, bus).await?;
        let uuid = text(&connection, CONNECTION, "uuid");
        let name = text(&connection, CONNECTION, "id");
        let again = flags & WANTS_NEW != 0;
        let looked = (uuid.clone(), setting.clone());
        let mut known = on_a_thread(move || kept(&looked.0, &looked.1))
            .await
            .unwrap_or_default();
        if knows_enough(&connection, &setting, &hints, flags, &known) {
            return Ok(reply(&setting, &known));
        }
        let can_ask = setting == PLUGIN_VPN || !wanted(&connection, &setting, &hints).is_empty();
        if flags & MAY_ASK == 0 || !can_ask {
            return Err(no_secrets());
        }
        let request = (connection, setting.clone(), hints, known.clone());
        let prepared = on_a_thread(move || {
            let (connection, setting, hints, known) = request;
            let question = question(&connection, &setting, &hints, &known, again);
            (question, connection)
        });
        let (question, connection) = prepared.await.map_err(|_| no_secrets())?;
        let (mut question, found) = question.map_err(|error| {
            eprintln!("the VPN did not say what it needs: {error}");
            AgentError::UserCanceled("the VPN window was closed".into())
        })?;
        known.extend(found);
        if question.fields.is_empty() {
            return Ok(reply(&setting, &known));
        }
        question.offers_to_remember = question
            .fields
            .iter()
            .any(|field| is_kept_here(&connection, &setting, &field.key));
        question.allow = Some(tr!("ask-connect").to_owned());
        let answer = self
            .dialogs
            .ask(&format!("{path} {setting}"), &question)
            .await
            .ok_or_else(|| AgentError::UserCanceled("the person cancelled".into()))?;
        let typed: Known = answer
            .values
            .into_iter()
            .map(|(key, value)| (key, Zeroizing::new(value)))
            .collect();
        if answer.remember {
            let kept: Known = typed
                .iter()
                .filter(|(key, secret)| {
                    !secret.is_empty() && is_kept_here(&connection, &setting, key)
                })
                .map(|(key, secret)| (key.clone(), secret.clone()))
                .collect();
            let setting = setting.clone();
            std::thread::spawn(move || keep(&uuid, &name, &setting, &kept));
        }
        known.extend(typed);
        Ok(reply(&setting, &known))
    }

    fn cancel_get_secrets(&self, path: OwnedObjectPath, setting: String) {
        self.dialogs.close(&format!("{path} {setting}"));
    }

    async fn save_secrets(
        &self,
        connection: Settings,
        _path: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), AgentError> {
        comes_from_nm(&header, bus).await?;
        let saved = on_a_thread(move || {
            let uuid = text(&connection, CONNECTION, "uuid");
            let name = text(&connection, CONNECTION, "id");
            for setting in [SECURITY, ENTERPRISE, PLUGIN_VPN, WIREGUARD] {
                let known = owned_here(&connection, setting);
                if !known.is_empty() {
                    keep(&uuid, &name, setting, &known);
                }
            }
        });
        let _ = saved.await;
        Ok(())
    }

    async fn delete_secrets(
        &self,
        connection: Settings,
        _path: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> Result<(), AgentError> {
        comes_from_nm(&header, bus).await?;
        let deleted = on_a_thread(move || forget(&text(&connection, CONNECTION, "uuid")));
        let _ = deleted.await;
        Ok(())
    }
}

fn owned_here(settings: &Settings, setting: &str) -> Known {
    let Some(values) = settings.get(setting) else {
        return Known::new();
    };
    let mut found: HashMap<String, String> = get(values, "secrets").unwrap_or_default();
    for key in [
        "psk",
        "wep-key0",
        "password",
        "private-key-password",
        "private-key",
    ] {
        if let Some(secret) = get::<String>(values, key).filter(|_| setting != PLUGIN_VPN) {
            found.insert(key.to_owned(), secret);
        }
    }
    for peer in get::<Vec<Properties>>(values, "peers").unwrap_or_default() {
        if let (Some(public), Some(secret)) = (
            get::<String>(&peer, "public-key"),
            get::<String>(&peer, "preshared-key"),
        ) {
            found.insert(format!("{PEER_PREFIX}{public}{PEER_SUFFIX}"), secret);
        }
    }
    found
        .into_iter()
        .filter(|(key, _)| is_kept_here(settings, setting, key))
        .map(|(key, secret)| (key, Zeroizing::new(secret)))
        .collect()
}

pub fn start() {
    std::thread::spawn(|| {
        if let Err(error) = serve() {
            eprintln!("the network agent does not run: {error}");
        }
    });
}

fn serve() -> zbus::Result<()> {
    let bus = zbus::blocking::connection::Builder::system()?
        .serve_at(AGENT_PATH, Agent::default())?
        .build()?;
    super::each_time_it_runs(&bus, NM, || register_agent(&bus, AGENT_ID))
}

#[cfg(test)]
mod tests {
    use super::*;
    use services::nm_profile::put;

    fn plugin(flags: &str) -> Settings {
        let mut settings = Settings::new();
        let data = HashMap::from([("password-flags".to_owned(), flags.to_owned())]);
        put(&mut settings, PLUGIN_VPN, "data", data);
        settings
    }

    #[test]
    fn only_a_secret_the_profile_leaves_to_the_agent_goes_to_the_keyring() {
        assert!(is_kept_here(&plugin("1"), PLUGIN_VPN, "password"));
        assert!(!is_kept_here(&plugin("0"), PLUGIN_VPN, "password"));
        assert!(!is_kept_here(&plugin("2"), PLUGIN_VPN, "password"));
        assert!(!is_kept_here(&plugin("1"), PLUGIN_VPN, "cert-pass"));
        let mut wifi = Settings::new();
        put(&mut wifi, SECURITY, "psk", "secret".to_owned());
        assert!(owned_here(&wifi, SECURITY).is_empty());
        put(&mut wifi, SECURITY, "psk-flags", KEYRING);
        assert_eq!(owned_here(&wifi, SECURITY)["psk"].as_str(), "secret");
    }

    #[test]
    fn editing_a_vpn_never_asks_and_connecting_goes_through_its_plugin() {
        let vpn = plugin("1");
        let known = Known::from([("password".to_owned(), Zeroizing::default())]);
        let none = Known::new();
        let enough = |flags, known| knows_enough(&vpn, PLUGIN_VPN, &[], flags, known);
        assert!(enough(PERSON_LOOKS, &none) && enough(PERSON_LOOKS, &known));
        assert!(enough(0, &known) && !enough(0, &none));
        assert!(!enough(MAY_ASK, &known));
        assert!(!enough(MAY_ASK | PERSON_LOOKS | WANTS_NEW, &known));
        let mut wifi = Settings::new();
        put(&mut wifi, SECURITY, "key-mgmt", "wpa-psk".to_owned());
        let psk = Known::from([("psk".to_owned(), Zeroizing::default())]);
        let enough = |flags, known| knows_enough(&wifi, SECURITY, &[], flags, known);
        assert!(enough(MAY_ASK, &psk) && !enough(PERSON_LOOKS, &none));
        assert!(!enough(MAY_ASK | WANTS_NEW, &psk));
    }

    #[test]
    fn each_kind_of_network_gets_its_secrets_in_the_shape_it_reads() {
        let known = |key: &str| Known::from([(key.to_owned(), Zeroizing::new("s".to_owned()))]);
        let vpn = reply(PLUGIN_VPN, &known("password"));
        let secrets: HashMap<String, String> = get(&vpn[PLUGIN_VPN], "secrets").unwrap();
        assert_eq!(secrets["password"], "s");
        let wifi = reply(SECURITY, &known("psk"));
        assert_eq!(text(&wifi, SECURITY, "psk"), "s");
        let tunnel = reply(WIREGUARD, &known("peers.abc=.preshared-key"));
        let peers: Vec<Properties> = get(&tunnel[WIREGUARD], "peers").unwrap();
        assert_eq!(get::<String>(&peers[0], "public-key").unwrap(), "abc=");
        assert_eq!(get::<String>(&peers[0], "preshared-key").unwrap(), "s");
    }
}
