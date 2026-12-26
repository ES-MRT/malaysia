use bk::prelude::*;
use bk::views::feedback::Alert;
use ctappearance::xdg::home;
use services::accounts::{self, User};
use services::bus::{Feed, Live, run_authorized, run_while_shown};
use services::{computer, shells};

use crate::account::own;
use crate::controls::{BLACK, TERMINAL, drawn_tile, embedded, secondary, trailing, unavailable};
use crate::localize::tr;
use crate::users::told;

#[derive(PartialEq)]
pub struct LoginShell {
    pub users: Live<Vec<User>>,
}

impl Component for LoginShell {
    fn render(&self) -> impl IntoElement {
        match own(self.users) {
            Some(user) => rect()
                .width(Size::fill())
                .child(rect().key(user.shell.clone()).child(Details { user }))
                .into_element(),
            None => match &*self.users.feed.read() {
                Feed::Loading => rect().into_element(),
                _ => unavailable(tr!("account-unavailable")).into_element(),
            },
        }
    }
}

#[derive(PartialEq)]
struct Details {
    user: User,
}

impl Component for Details {
    fn render(&self) -> impl IntoElement {
        let current = self.user.shell.clone();
        let offered = use_hook(|| shells::installed(&current));
        let mut versions = use_state(|| vec![None::<String>; offered.len()]);
        use_hook(|| {
            let asked = offered.clone();
            run_while_shown(
                move || asked.iter().map(|shell| shells::version(shell)).collect(),
                move |read| versions.set(read),
            )
        });
        let nixos = use_hook(computer::runs_nixos);
        let versions = versions.read().clone();
        let version = offered
            .iter()
            .zip(&versions)
            .find(|(shell, _)| **shell == current)
            .and_then(|(_, version)| version.clone());
        let mut details = Section::titled(tr!("shell-details"));
        if let Some(version) = version {
            details = details.row(Row::value(tr!("shell-version"), version));
        }
        details = details.row(Row::value(tr!("shell-location"), current.clone()));
        if let Some(file) = shells::configuration(&current) {
            let shown = home()
                .and_then(|home| Some(format!("~/{}", file.strip_prefix(home).ok()?.display())))
                .unwrap_or_else(|| file.display().to_string());
            let row = Row::new(tr!("shell-configuration"));
            details = details.row(match file.is_file() {
                true => row.control(trailing(vec![
                    secondary(shown).into_element(),
                    Button::new(tr!("shell-open"))
                        .on_press(move |_| {
                            spawn(bk::portal::open_file(file.clone(), false));
                        })
                        .into_element(),
                ])),
                false => row
                    .detail(tr!("shell-configuration-missing"))
                    .control(secondary(shown)),
            });
        }
        let installed = offered.iter().zip(&versions).fold(
            Section::titled(tr!("shell-installed")),
            |section, (shell, version)| {
                let told = match (*shell == current, version) {
                    (true, _) => tr!("shell-in-use").to_owned(),
                    (false, version) => version.clone().unwrap_or_default(),
                };
                section.row(Row::value(shells::name(shell).to_owned(), told))
            },
        );
        let installed = match nixos {
            true => installed.footer(tr!("shell-nixos")),
            false => installed,
        };
        embedded(Form::new())
            .section(
                Section::new().row(
                    Row::new(shells::name(&current).to_owned())
                        .detail(tr!("shell-description"))
                        .icon(drawn_tile(TERMINAL, BLACK)),
                ),
            )
            .section(
                Section::new()
                    .row(Row::new(tr!("users-shell")).control(ShellChoice {
                        user: self.user.clone(),
                        offered,
                    }))
                    .footer(tr!("shell-warning")),
            )
            .section(details)
            .section(installed)
    }
}

#[derive(PartialEq)]
struct ShellChoice {
    user: User,
    offered: Vec<String>,
}

impl Component for ShellChoice {
    fn render(&self) -> impl IntoElement {
        let stored = self
            .offered
            .iter()
            .position(|shell| *shell == self.user.shell)
            .unwrap_or_default();
        let mut selection = use_state(|| stored);
        let mut failing = use_state(|| false);
        let mut failure = use_state(|| "");
        let (path, offered) = (self.user.path.clone(), self.offered.clone());
        use_side_effect(move || {
            let wanted = *selection.read();
            if wanted == stored {
                return;
            }
            let (path, shell) = (path.clone(), offered[wanted].clone());
            run_authorized(
                move |bus| accounts::set_shell(bus, &path, &shell),
                move |changed| {
                    if let Err(error) = changed {
                        selection.set(stored);
                        failure.set(told(&error));
                        failing.set(true);
                    }
                },
            );
        });
        rect()
            .child(self.offered.iter().fold(
                PopUpButton::new(tr!("users-shell"), selection),
                |popup, shell| popup.item(shells::name(shell).to_owned()),
            ))
            .alert(failing, move || {
                Alert::new(*failure.read(), "").single_button()
            })
    }
}
