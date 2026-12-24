use std::io::BufRead;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use futures_channel::oneshot;
use malaysia_design::{AUTH_SHAKE_DISTANCE, AUTH_SHAKE_MS, AUTH_SHAKES};
use nix::unistd::{Uid, User, getuid};
use zeroize::Zeroizing;

use super::helper::{self, Answer};
use super::panel::{self, Panel};
use crate::apps::themed_icon;
use crate::localize::tr;
use crate::menubar::fast_user::{Account, login};

const APP_ID: &str = "org.malaysia.Authenticate";

#[derive(Clone, Debug, PartialEq)]
struct Request {
    cookie: String,
    message: String,
    badge: Option<PathBuf>,
    accounts: Vec<Account>,
    own_offered: bool,
}

pub fn run() -> Result<(), RunError> {
    let Some(request) = read_request(&mut std::io::stdin().lock()) else {
        std::process::exit(1);
    };
    panel::run(APP_ID, request.message.clone(), move || ask(&request))
}

fn read_request(input: &mut impl BufRead) -> Option<Request> {
    let mut field = || {
        let mut field = Vec::new();
        input.read_until(0, &mut field).ok()?;
        (field.pop() == Some(0)).then_some(())?;
        String::from_utf8(field).ok()
    };
    let (cookie, message, icon_name, uids) = (field()?, field()?, field()?, field()?);
    let uids = uids.split(',').filter_map(|uid| uid.parse().ok()).collect();
    let accounts = accounts(uids);
    let own_offered = accounts.first().is_some_and(|first| first.login == login());
    Some(Request {
        cookie,
        message,
        badge: themed_icon(&icon_name),
        accounts,
        own_offered,
    })
}

fn accounts(mut uids: Vec<u32>) -> Vec<Account> {
    let own = getuid().as_raw();
    uids.sort_by_key(|uid| (*uid != own, *uid != 0));
    uids.into_iter()
        .filter_map(|uid| User::from_uid(Uid::from_raw(uid)).ok().flatten())
        .map(|user| {
            let gecos = user.gecos.to_string_lossy();
            let name = match gecos.split(',').next().map(str::trim) {
                Some(full) if !full.is_empty() => full.to_owned(),
                _ => user.name.clone(),
            };
            Account {
                login: user.name,
                name,
            }
        })
        .collect()
}

pub fn shake_offset(elapsed: Duration) -> f32 {
    let fraction = elapsed.as_secs_f32() / Duration::from_millis(AUTH_SHAKE_MS).as_secs_f32();
    if fraction >= 1.0 {
        return 0.0;
    }
    let turns = fraction * AUTH_SHAKES as f32;
    AUTH_SHAKE_DISTANCE * (1.0 - fraction) * (turns * std::f32::consts::TAU).sin()
}

fn ask(request: &Request) -> impl IntoElement + use<> {
    let field = use_state(PasswordField::default);
    let chosen = use_state(|| 0usize);
    let refused = use_state(|| None::<Instant>);
    let told = use_state(|| None::<String>);
    let chosen_login = request
        .accounts
        .get(*chosen.read())
        .map(|account| account.login.clone());
    let cookie = request.cookie.clone();
    let submit = move |password: Zeroizing<String>| {
        let Some(login) = chosen_login.clone() else {
            return;
        };
        let (answer, answered) = oneshot::channel();
        let cookie = cookie.clone();
        std::thread::spawn(move || answer.send(helper::authenticate(&login, &cookie, password)));
        spawn(async move {
            let (mut field, mut refused, mut told) = (field, refused, told);
            match answered.await.unwrap_or(Answer::Failed(None)) {
                Answer::Authenticated => std::process::exit(0),
                Answer::Failed(said) => {
                    field.write().reset();
                    told.set(Some(
                        said.unwrap_or_else(|| tr!("auth-incorrect").to_owned()),
                    ));
                    refused.set(Some(Instant::now()));
                }
            }
        });
    };
    let users = request.accounts.iter().fold(
        PopUpButton::new(tr!("auth-user-name"), chosen).width(Size::fill()),
        |picker, account| picker.item(account.name.clone()),
    );
    let prompt = match (&*told.read(), request.own_offered) {
        (Some(said), _) => said.clone(),
        (None, true) => tr!("auth-message").to_owned(),
        (None, false) => tr!("auth-message-administrator").to_owned(),
    };
    panel::panel(
        Panel {
            badge: request.badge.clone(),
            title: request.message.clone(),
            message: None,
            prompt,
            who: users.into(),
            field,
            refused: *refused.read(),
        },
        submit,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_four_fields_each_ended_by_nul_and_a_cut_one_is_none() {
        let mut input = &b"cookie\0Authentication is required.\0\0\x30\0rest"[..];
        let request = read_request(&mut input).unwrap();
        assert_eq!(request.cookie, "cookie");
        assert_eq!(request.message, "Authentication is required.");
        assert_eq!(request.badge, None);
        assert_eq!(
            request.accounts.first().map(|root| root.login.as_str()),
            Some("root")
        );
        assert_eq!(input, b"rest");
        assert_eq!(read_request(&mut &b"cookie\0message"[..]), None);
    }

    #[test]
    fn the_shake_starts_and_ends_at_rest() {
        assert_eq!(shake_offset(Duration::ZERO), 0.0);
        assert_eq!(shake_offset(Duration::from_millis(AUTH_SHAKE_MS)), 0.0);
        assert!(
            shake_offset(Duration::from_millis(
                AUTH_SHAKE_MS / (4 * AUTH_SHAKES as u64)
            )) > 0.0
        );
    }
}
