use std::io::BufRead;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use bk::app::use_animation_timeline;
use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use bk::views::feedback::Alert;
use ctdesign::{DIALOG_ALERT_BADGE, DIALOG_ALERT_ICON};
use freya_core::integration::AppComponent;
use futures_channel::oneshot;
use malaysia_design::{AUTH_FIELD_GAP, AUTH_SHAKE_DISTANCE, AUTH_SHAKE_MS, AUTH_SHAKES};
use nix::unistd::{Uid, User, getuid};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use torin::prelude::Position;

use super::helper::{self, Answer};
use crate::apps::themed_icon;
use crate::layer::{self, Strip};
use crate::localize::tr;
use crate::menubar::fast_user::{Account, login};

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
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(1);
    });
    let strip = Strip {
        namespace: "authenticate",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
        glass: false,
    };
    layer::run(strip, move |_, _| AppComponent::new(Authenticate(request)))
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

fn shake_offset(elapsed: Duration) -> f32 {
    let fraction = elapsed.as_secs_f32() / Duration::from_millis(AUTH_SHAKE_MS).as_secs_f32();
    if fraction >= 1.0 {
        return 0.0;
    }
    let turns = fraction * AUTH_SHAKES as f32;
    AUTH_SHAKE_DISTANCE * (1.0 - fraction) * (turns * std::f32::consts::TAU).sin()
}

struct Authenticate(Request);

impl App for Authenticate {
    fn render(&self) -> impl IntoElement {
        let request = &self.0;
        let mut field = use_state(PasswordField::default);
        let chosen = use_state(|| 0usize);
        let shaken = use_state(|| None::<Instant>);
        let told = use_state(|| None::<String>);
        let elapsed = (*shaken.read()).map(|at| at.elapsed());
        let shaking = elapsed.is_some_and(|elapsed| elapsed < Duration::from_millis(AUTH_SHAKE_MS));
        use_animation_timeline(shaking);
        let offset = elapsed.map_or(0.0, shake_offset);
        let badge = request.badge.clone().map(|icon| {
            rect()
                .position(
                    Position::new_absolute()
                        .left(DIALOG_ALERT_ICON - DIALOG_ALERT_BADGE)
                        .top(DIALOG_ALERT_ICON - DIALOG_ALERT_BADGE),
                )
                .child(
                    Image::contents_of_file(icon)
                        .app_icon()
                        .frame(DIALOG_ALERT_BADGE, DIALOG_ALERT_BADGE),
                )
        });
        let icon = rect()
            .width(Size::px(DIALOG_ALERT_ICON))
            .height(Size::px(DIALOG_ALERT_ICON))
            .child(Image::system(Symbol::LockFill).size(DIALOG_ALERT_ICON))
            .maybe_child(badge);
        let chosen_login = request
            .accounts
            .get(*chosen.read())
            .map(|account| account.login.clone());
        let cookie = request.cookie.clone();
        let confirm = move |_| {
            let (Some(login), Some(password)) = (chosen_login.clone(), field.write().take()) else {
                return;
            };
            let (answer, answered) = oneshot::channel();
            let cookie = cookie.clone();
            std::thread::spawn(move || {
                answer.send(helper::authenticate(&login, &cookie, password))
            });
            spawn(async move {
                let (mut field, mut shaken, mut told) = (field, shaken, told);
                match answered.await.unwrap_or(Answer::Failed(None)) {
                    Answer::Authenticated => std::process::exit(0),
                    Answer::Failed(said) => {
                        field.write().reset();
                        told.set(Some(
                            said.unwrap_or_else(|| tr!("auth-incorrect").to_owned()),
                        ));
                        shaken.set(Some(Instant::now()));
                    }
                }
            });
        };
        let users = request.accounts.iter().fold(
            PopUpButton::new(tr!("auth-user-name"), chosen).width(Size::fill()),
            |picker, account| picker.item(account.name.clone()),
        );
        let message = match (&*told.read(), request.own_offered) {
            (Some(said), _) => said.clone(),
            (None, true) => tr!("auth-message").to_owned(),
            (None, false) => tr!("auth-message-administrator").to_owned(),
        };
        rect().expanded().center().offset_x(offset).child(
            Alert::new(request.message.clone(), message)
                .icon(icon)
                .accessory_view(
                    VStack::new()
                        .spacing(AUTH_FIELD_GAP)
                        .child(users)
                        .child(SecureField::new(field, tr!("auth-password")).auto_focus(true)),
                )
                .confirm(tr!("auth-ok"), confirm)
                .cancel(tr!("cancel"), |_| std::process::exit(1)),
        )
    }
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
