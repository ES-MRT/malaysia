use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::prelude::{BASE64_URL_SAFE_NO_PAD, Engine};
use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use zbus::blocking::connection::Builder;
use zbus::zvariant::Value;
use zeroize::Zeroizing;

const CLIENT: &str = "b155a604-3c31-4079-93b0-6bb6aa9d5464";
const REDIRECT: &str = "goa-oauth2://localhost/b155a604-3c31-4079-93b0-6bb6aa9d5464";
const AUTHORIZE: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const TOKEN: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const PROFILE: &str = "https://graph.microsoft.com/v1.0/me";
const SCOPES: [&str; 19] = [
    "offline_access",
    "user.read",
    "user.readbasic.all",
    "people.read",
    "files.readwrite",
    "files.readwrite.all",
    "sites.read.all",
    "sites.readwrite.all",
    "mail.readwrite",
    "mail.readwrite.shared",
    "mail.send",
    "mail.send.shared",
    "mailboxsettings.read",
    "calendars.readwrite",
    "calendars.readwrite.shared",
    "contacts.readwrite",
    "contacts.readwrite.shared",
    "tasks.readwrite",
    "tasks.readwrite.shared",
];
const HANDLER: &str = "org.gnome.OnlineAccounts.OAuth2";
const HANDLER_PATH: &str = "/org/gnome/OnlineAccounts/OAuth2";
const BROWSER_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const REQUEST_SECONDS: &str = "30";

static WAITING: Mutex<Option<Sender<String>>> = Mutex::new(None);

pub struct SignedIn {
    pub identity: String,
    pub name: String,
    pub credentials: HashMap<&'static str, Value<'static>>,
}

struct Handler;

#[zbus::interface(name = "org.gnome.OnlineAccounts.OAuth2")]
impl Handler {
    fn response(&self, client: &str, address: &str) {
        if client == CLIENT
            && let Some(waiting) = wait_with(None)
        {
            let _ = waiting.send(address.to_owned());
        }
    }
}

fn wait_with(next: Option<Sender<String>>) -> Option<Sender<String>> {
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::replace(&mut waiting, next)
}

pub fn stop_waiting() {
    wait_with(None);
}

pub fn sign_in() -> zbus::Result<Option<SignedIn>> {
    let verifier = verifier()?;
    let (sender, answered) = channel();
    wait_with(Some(sender));
    let _handler = Builder::session()?
        .serve_at(HANDLER_PATH, Handler)?
        .allow_name_replacements(true)
        .replace_existing_names(true)
        .name(HANDLER)?
        .build()?;
    async_io::block_on(bk::portal::open_uri(&page(&verifier), false));
    let answer = answered.recv_timeout(BROWSER_TIMEOUT);
    let Some(code) = answer.ok().as_deref().and_then(code).map(str::to_owned) else {
        return Ok(None);
    };
    let form = format!(
        "client_id={CLIENT}&grant_type=authorization_code&redirect_uri={}&code={code}&code_verifier={}",
        in_a_query(REDIRECT),
        *verifier
    );
    let tokens = asked(TOKEN, "--data-binary", &form)?;
    let access = text(&tokens, "access_token")?;
    let bearer = format!("Authorization: Bearer {access}");
    let profile = asked(PROFILE, "--header", &bearer)?;
    let identity = identity(&profile)?;
    let mut credentials = HashMap::from([
        ("authorization_code", Value::from(code)),
        ("refresh_token", text(&tokens, "refresh_token")?.into()),
        ("access_token", access.into()),
    ]);
    if let Some(seconds) = tokens["expires_in"].as_u64() {
        let at = SystemTime::now() + Duration::from_secs(seconds);
        let micros = at.duration_since(UNIX_EPOCH).unwrap_or_default();
        credentials.insert(
            "access_token_expires_at",
            (micros.as_micros() as i64).into(),
        );
    }
    Ok(Some(SignedIn {
        name: text(&profile, "userPrincipalName").unwrap_or_else(|_| identity.clone()),
        identity,
        credentials,
    }))
}

pub fn details() -> HashMap<&'static str, String> {
    let on = [
        "FilesEnabled",
        "MailEnabled",
        "CalendarEnabled",
        "ContactsEnabled",
    ];
    on.map(|service| (service, true.to_string()))
        .into_iter()
        .chain([
            ("OAuth2AuthorizationUri", AUTHORIZE.to_owned()),
            ("OAuth2TokenUri", TOKEN.to_owned()),
            ("OAuth2ClientId", CLIENT.to_owned()),
            ("OAuth2RedirectUri", REDIRECT.to_owned()),
            ("OAuth2ClientSecret", String::new()),
        ])
        .collect()
}

fn verifier() -> io::Result<Zeroizing<String>> {
    let mut random = Zeroizing::new([0; 32]);
    std::fs::File::open("/dev/urandom")?.read_exact(random.as_mut())?;
    Ok(Zeroizing::new(BASE64_URL_SAFE_NO_PAD.encode(*random)))
}

fn page(verifier: &str) -> String {
    format!(
        "{AUTHORIZE}?response_type=code&redirect_uri={}&client_id={CLIENT}&scope={}\
         &code_challenge_method=S256&code_challenge={}",
        in_a_query(REDIRECT),
        SCOPES.join("%20"),
        BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
    )
}

fn in_a_query(address: &str) -> String {
    address.replace(':', "%3A").replace('/', "%2F")
}

fn code(answer: &str) -> Option<&str> {
    let (_, query) = answer.strip_prefix(REDIRECT)?.split_once('?')?;
    query
        .split(['&', '#'])
        .find_map(|field| field.strip_prefix("code="))
        .filter(|code| !code.is_empty())
}

fn asked(address: &str, option: &str, secret: &str) -> io::Result<Json> {
    let mut curl = Command::new("curl")
        .args(["--silent", "--show-error", "--fail", "--proto", "=https"])
        .args([
            "--max-time",
            REQUEST_SECONDS,
            option,
            "@-",
            "--url",
            address,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let sent = curl
        .stdin
        .take()
        .map_or(Ok(()), |mut stdin| stdin.write_all(secret.as_bytes()));
    let output = curl.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!("curl: {}", output.status)));
    }
    sent?;
    let answer = Zeroizing::new(output.stdout);
    Ok(serde_json::from_slice(&answer)?)
}

fn identity(profile: &Json) -> io::Result<String> {
    text(profile, "mail").or_else(|_| text(profile, "userPrincipalName"))
}

fn text(answer: &Json, key: &str) -> io::Result<String> {
    answer[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other(format!("Microsoft's answer has no {key}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_with_no_mailbox_is_known_by_its_sign_in_name() {
        let profile = |text: &str| serde_json::from_str::<Json>(text).unwrap();
        let mailless = profile(r#"{"mail": null, "userPrincipalName": "ana@example.com"}"#);
        assert_eq!(identity(&mailless).unwrap(), "ana@example.com");
        let with_mail = profile(r#"{"mail": "a@example.org", "userPrincipalName": "b"}"#);
        assert_eq!(identity(&with_mail).unwrap(), "a@example.org");
        assert!(identity(&profile("{}")).is_err());
    }

    #[test]
    fn only_an_answer_to_the_own_address_gives_its_code() {
        let answer = |query: &str| format!("{REDIRECT}{query}");
        assert_eq!(code(&answer("?code=M.C5%2A&state=1")), Some("M.C5%2A"));
        assert_eq!(code(&answer("/?session=2&code=a#b")), Some("a"));
        for refused in ["?error=access_denied", "?code=", ""] {
            assert_eq!(code(&answer(refused)), None, "{refused}");
        }
        assert_eq!(code("goa-oauth2://localhost/other?code=a"), None);
    }

    #[test]
    fn the_page_carries_the_hash_of_the_verifier_as_rfc_7636_writes_it() {
        let page = page("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert!(page.ends_with("&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(!page.contains(' ') && !page.contains("dBjft"));
    }
}
