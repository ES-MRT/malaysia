use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use bk::platform::Timers;
use bk::prelude::*;
use bk::views::feedback::Alert;
use serde::{Deserialize, Serialize};
use services::accounts;
use services::bus::run_in_background;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

use crate::localize::tr;
use crate::shared::base::power::{self, Power};

const HOME: &str = config::SETUP_HOME;
const ACCOUNT: &str = "account";
const KEPT_HOME: &str = "kept-home";
const HOMES: &str = "/home";
const FIRST_ID: u32 = 1000;
const GREETD: &str = "GREETD_SOCK";
const SESSION: &str = "malaysia-session";
const PATIENCE: Duration = Duration::from_secs(20);
const PREVIEW: Duration = Duration::from_secs(3);
const LONGEST_REQUEST: usize = 4096;
const LONGEST_RESPONSE: u32 = 65536;

pub fn first_login() -> Option<String> {
    let login = std::fs::read_to_string(Path::new(HOME).join(ACCOUNT)).ok()?;
    Some(login.trim().to_owned()).filter(|login| !login.is_empty())
}

pub fn kept_home() -> bool {
    Path::new(HOME).join(KEPT_HOME).exists()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Home {
    Free,
    Usable,
    OfAnother,
}

pub fn home_of(login: &str) -> Home {
    if first_login().as_deref() == Some(login) {
        return Home::Free;
    }
    match std::fs::metadata(Path::new(HOMES).join(login)) {
        Ok(home) if home.uid() == FIRST_ID => Home::Usable,
        Ok(_) => Home::OfAnother,
        Err(_) => Home::Free,
    }
}

pub fn create(
    bus: &Connection,
    login: &str,
    name: &str,
    hash: &str,
    hint: &str,
    keeps_home: bool,
) -> zbus::Result<OwnedObjectPath> {
    let half_made = match first_login() {
        Some(before) => accounts::read_users(bus)?
            .into_iter()
            .find(|user| user.login == before),
        None => None,
    };
    match half_made {
        Some(user) if user.login == login => {
            accounts::rename(bus, &user.path, name)?;
            accounts::set_password(bus, &user.path, hash, hint)?;
            return Ok(user.path);
        }
        Some(user) => accounts::delete(bus, user.id, false)?,
        None => {}
    }
    let home = Path::new(HOME);
    std::fs::write(home.join(ACCOUNT), login)?;
    match keeps_home {
        true => std::fs::write(home.join(KEPT_HOME), "")?,
        false => match std::fs::remove_file(home.join(KEPT_HOME)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
            _ => {}
        },
    }
    accounts::create(bus, login, name, true, hash, hint)
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request<'a> {
    CreateSession {
        username: &'a str,
    },
    PostAuthMessageResponse {
        response: Option<&'a str>,
    },
    StartSession {
        cmd: [&'a str; 1],
        env: [&'a str; 0],
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Response {
    Success,
    Error { description: String },
    AuthMessage { auth_message_type: String },
}

fn ask(greetd: &mut (impl Read + Write), request: &Request) -> io::Result<Response> {
    let mut written = Zeroizing::new(Vec::with_capacity(LONGEST_REQUEST));
    serde_json::to_writer(&mut *written, request)?;
    let length = u32::try_from(written.len()).map_err(io::Error::other)?;
    greetd.write_all(&length.to_ne_bytes())?;
    greetd.write_all(&written)?;
    let mut length = [0; 4];
    greetd.read_exact(&mut length)?;
    let length = u32::from_ne_bytes(length);
    if length > LONGEST_RESPONSE {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut response = vec![0; length as usize];
    greetd.read_exact(&mut response)?;
    Ok(serde_json::from_slice(&response)?)
}

fn log_in(greetd: &mut (impl Read + Write), login: &str, password: &str) -> io::Result<()> {
    let mut password = Some(password);
    let mut answer = ask(greetd, &Request::CreateSession { username: login })?;
    loop {
        let response = match answer {
            Response::Success => break,
            Response::Error { description } => return Err(io::Error::other(description)),
            Response::AuthMessage { auth_message_type } => match auth_message_type.as_str() {
                "info" | "error" => None,
                "secret" if password.is_some() => password.take(),
                asked => return Err(io::Error::other(format!("greetd asks for more: {asked}"))),
            },
        };
        answer = ask(greetd, &Request::PostAuthMessageResponse { response })?;
    }
    let start = Request::StartSession {
        cmd: [SESSION],
        env: [],
    };
    match ask(greetd, &start)? {
        Response::Success => Ok(()),
        Response::Error { description } => Err(io::Error::other(description)),
        Response::AuthMessage { .. } => Err(io::ErrorKind::InvalidData.into()),
    }
}

fn enter(login: &str, password: &str) -> io::Result<()> {
    let socket = std::env::var_os(GREETD).ok_or(io::ErrorKind::NotFound)?;
    let mut greetd = UnixStream::connect(socket)?;
    greetd.set_read_timeout(Some(PATIENCE))?;
    log_in(&mut greetd, login, password)?;
    power::run(Power::LogOut).map_err(io::Error::other)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Setup {
    secret: State<Option<Zeroizing<String>>>,
    pub refused: State<bool>,
    pub found_home: State<Home>,
    pub keeps_home: State<bool>,
}

pub fn use_setup() -> Setup {
    Setup {
        secret: use_state(|| None),
        refused: use_state(|| false),
        found_home: use_state(|| Home::Free),
        keeps_home: use_state(|| false),
    }
}

impl Setup {
    pub fn keeping_home(mut self, keeps: bool) -> Setup {
        self.keeps_home.set(keeps);
        self
    }

    pub fn keep(mut self, secret: Zeroizing<String>) {
        self.secret.set(Some(secret));
    }

    pub fn folder_alert(self, login: &str, keep: impl Into<Callback<(), ()>>) -> Alert {
        let title = tr!("greetings-kept-home", login = login.to_owned());
        let symbol = Image::system(Symbol::Folder).size(ctdesign::DIALOG_ALERT_ICON);
        match *self.found_home.peek() {
            Home::OfAnother => Alert::new(title, tr!("greetings-kept-home-of-another"))
                .confirm(tr!("greetings-kept-home-rename"), |_| {})
                .single_button(),
            _ => Alert::new(title, tr!("greetings-kept-home-detail"))
                .confirm(tr!("greetings-kept-home-use"), keep)
                .cancel(tr!("greetings-kept-home-rename"), |_| {}),
        }
        .icon(symbol)
    }

    pub fn enter(mut self, login: String, preview: bool, failed: impl FnOnce() + 'static) {
        let secret = self.secret.write().take();
        if preview {
            Timers::get().after(PREVIEW, || std::process::exit(0));
            return;
        }
        run_in_background(
            move || match secret {
                Some(secret) => enter(&login, &secret),
                None => Err(io::ErrorKind::NotFound.into()),
            },
            move |entered| {
                if let Err(error) = entered {
                    eprintln!("greetings did not open the new account: {error}");
                    self.refused.set(true);
                    failed();
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(stream: &mut UnixStream) -> serde_json::Value {
        let mut length = [0; 4];
        stream.read_exact(&mut length).unwrap();
        let mut request = vec![0; u32::from_ne_bytes(length) as usize];
        stream.read_exact(&mut request).unwrap();
        serde_json::from_slice(&request).unwrap()
    }

    fn answer(stream: &mut UnixStream, response: &str) {
        let length = u32::try_from(response.len()).unwrap();
        stream.write_all(&length.to_ne_bytes()).unwrap();
        stream.write_all(response.as_bytes()).unwrap();
    }

    fn greetd(responses: &'static [&'static str]) -> (io::Result<()>, Vec<serde_json::Value>) {
        let (mut own, mut other) = UnixStream::pair().unwrap();
        let serving = std::thread::spawn(move || {
            responses
                .iter()
                .map(|response| {
                    let request = told(&mut other);
                    answer(&mut other, response);
                    request
                })
                .collect()
        });
        let entered = log_in(&mut own, "ana", "example");
        (entered, serving.join().unwrap())
    }

    #[test]
    fn the_password_is_given_once_and_only_when_greetd_asks_for_a_secret() {
        let secret = r#"{"type":"auth_message","auth_message_type":"secret","auth_message":""}"#;
        let info = r#"{"type":"auth_message","auth_message_type":"info","auth_message":""}"#;
        let success = r#"{"type":"success"}"#;
        let responses: &[&str] = Box::leak(Box::new([info, secret, success, success]));
        let (entered, requests) = greetd(responses);
        assert!(entered.is_ok());
        assert_eq!(
            requests,
            [
                serde_json::json!({"type": "create_session", "username": "ana"}),
                serde_json::json!({"type": "post_auth_message_response", "response": null}),
                serde_json::json!({"type": "post_auth_message_response", "response": "example"}),
                serde_json::json!({"type": "start_session", "cmd": ["malaysia-session"], "env": []}),
            ]
        );
        let twice: &[&str] = Box::leak(Box::new([secret, secret]));
        assert!(greetd(twice).0.is_err());
    }
}
