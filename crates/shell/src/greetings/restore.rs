use bk::app::{Launch, Shortcut};
use bk::pasteboard::Pasteboard;
use bk::platform::{RunError, WindowControls};
use bk::prelude::*;
use bk::styles::FormStyle;
use ctappearance::replace_file;
use ctdesign::{FOOTNOTE, HEADLINE, MONO, SPACE_2, SPACE_3, SPACE_4};
use design::{RESTORE_HEIGHT, RESTORE_WIDTH};
use people::spinner;
use serde::{Deserialize, Serialize};
use services::bus::run_while_shown;
use services::software_update::install_apps;
use torin::prelude::Gaps;

use crate::localize::tr;

pub const APP_ID: &str = "org.malaysia.Restore";
const OWNER_ONLY: u32 = 0o600;
const SWITCH_SYSTEM: &str = "sudo nixos-rebuild switch";
const SWITCH_HOME: &str = "home-manager switch";

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
pub enum AccountFile {
    #[default]
    System,
    Home,
    HomeApart,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Restore {
    pub system: Vec<String>,
    pub account: Option<String>,
    pub account_file: AccountFile,
    pub source: String,
    pub keeps_old_configuration: bool,
    pub flatpaks: Vec<(String, String)>,
}

fn file() -> std::path::PathBuf {
    config::state_home().join("malaysia/restore.json")
}

impl Restore {
    pub fn gives_lines(&self) -> bool {
        !self.system.is_empty() || self.account.is_some()
    }

    pub fn is_empty(&self) -> bool {
        !self.gives_lines() && self.flatpaks.is_empty()
    }

    pub fn store(&self) -> std::io::Result<()> {
        replace_file(&file(), &serde_json::to_vec(self)?, OWNER_ONLY)
    }

    fn load() -> std::io::Result<Restore> {
        Ok(serde_json::from_slice(&std::fs::read(file())?)?)
    }

    fn commands(&self) -> String {
        match (self.account_file, &self.account) {
            (AccountFile::HomeApart, Some(_)) if self.system.is_empty() => SWITCH_HOME.to_owned(),
            (AccountFile::HomeApart, Some(_)) => format!("{SWITCH_SYSTEM}\n{SWITCH_HOME}"),
            _ => SWITCH_SYSTEM.to_owned(),
        }
    }

    fn groups(&self) -> Vec<(&'static str, String)> {
        let system =
            (!self.system.is_empty()).then(|| (tr!("restore-system-file"), self.system.join("\n")));
        let account = self.account.clone().map(|lines| {
            let file = match self.account_file {
                AccountFile::System => tr!("restore-account-in-system"),
                AccountFile::Home => tr!("restore-home-file"),
                AccountFile::HomeApart => tr!("restore-home-file-apart"),
            };
            (file, lines)
        });
        system.into_iter().chain(account).collect()
    }
}

pub fn run() -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    let restore = Restore::load().unwrap_or_else(|error| {
        eprintln!("there is nothing to restore: {error}");
        Restore::default()
    });
    if restore.is_empty() {
        return Ok(());
    }
    let title = match restore.gives_lines() {
        true => tr!("restore-lines"),
        false => tr!("restore-apps"),
    };
    Application::new(APP_ID)
        .name(title)
        .window(title, move || Window {
            restore: restore.clone(),
        })
        .options(|window| window.size((RESTORE_WIDTH, RESTORE_HEIGHT)))
        .run()
}

pub fn note(text: impl Into<std::borrow::Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(FOOTNOTE)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
        .width(Size::fill())
}

fn close() {
    std::process::exit(0)
}

#[derive(PartialEq)]
struct Window {
    restore: Restore,
}

impl Component for Window {
    fn render(&self) -> impl IntoElement {
        let mut in_lines = use_state(|| self.restore.gives_lines());
        let has_apps = !self.restore.flatpaks.is_empty();
        let controls = WindowControls::get();
        let view: Element = match *in_lines.read() {
            true => Lines {
                restore: self.restore.clone(),
                done: Callback::new(move |()| match has_apps {
                    true => {
                        controls.set_title(tr!("restore-apps"));
                        in_lines.set(false);
                    }
                    false => close(),
                }),
            }
            .into_element(),
            false => Apps {
                restore: self.restore.clone(),
            }
            .into_element(),
        };
        rect()
            .expanded()
            .padding(Gaps::new_all(SPACE_4))
            .child(view)
    }
}

fn footer(leading: Option<Element>, buttons: [Button; 2]) -> impl IntoElement {
    HStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .maybe_child(leading)
        .child(Spacer::new())
        .children(buttons)
}

#[derive(PartialEq)]
struct Lines {
    restore: Restore,
    done: Callback<(), ()>,
}

impl Component for Lines {
    fn render(&self) -> impl IntoElement {
        let restore = &self.restore;
        let groups = restore.groups();
        let text = groups
            .iter()
            .map(|(_, lines)| lines.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut copied = use_state(|| false);
        let done = self.done.clone();
        VStack::new()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(Text::new(tr!("restore-lines-detail")).width(Size::fill()))
            .child(
                rect().width(Size::fill()).height(Size::flex(1.0)).child(
                    ScrollView::new().expanded().child(
                        VStack::new()
                            .width(Size::fill())
                            .cross_align(Alignment::Start)
                            .spacing(SPACE_3)
                            .children(groups.into_iter().map(|(file, lines)| {
                                VStack::new()
                                    .width(Size::fill())
                                    .cross_align(Alignment::Start)
                                    .spacing(SPACE_2)
                                    .child(Text::new(file).font(HEADLINE).width(Size::fill()))
                                    .child(Text::new(lines).font(MONO).width(Size::fill()))
                            }))
                            .child(Text::new(tr!("restore-apply")).font(HEADLINE))
                            .child(Text::new(restore.commands()).font(MONO))
                            .child(note(tr!("restore-names")))
                            .maybe_child(
                                restore
                                    .keeps_old_configuration
                                    .then(|| note(tr!("restore-old-configuration"))),
                            ),
                    ),
                ),
            )
            .child(footer(
                None,
                [
                    Button::new(tr!("greetings-not-now"))
                        .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                        .on_press(move |_| done.call(())),
                    Button::new(match *copied.read() {
                        true => tr!("restore-copied-lines"),
                        false => tr!("restore-copy-lines"),
                    })
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| copied.set(Pasteboard::general().copy(&text))),
                ],
            ))
    }
}

#[derive(PartialEq)]
struct Apps {
    restore: Restore,
}

impl Component for Apps {
    fn render(&self) -> impl IntoElement {
        let apps = self.restore.flatpaks.clone();
        let count = apps.len();
        let wanted = use_hook(move || (0..count).map(|_| State::create(true)).collect::<Vec<_>>());
        let mut installing = use_state(|| false);
        let mut failed = use_state(|| None::<String>);
        let chosen: Vec<String> = apps
            .iter()
            .zip(&wanted)
            .filter(|(_, wanted)| *wanted.read())
            .map(|((id, _), _)| id.clone())
            .collect();
        let section = apps
            .iter()
            .zip(&wanted)
            .fold(Section::new(), |section, ((_, name), wanted)| {
                section.row(Row::new(name.clone()).check(Some(*wanted)))
            });
        let busy = *installing.read();
        VStack::new()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(SPACE_3)
            .child(
                Text::new(tr!(
                    "restore-apps-detail",
                    source = self.restore.source.clone()
                ))
                .width(Size::fill()),
            )
            .child(
                rect().width(Size::fill()).height(Size::flex(1.0)).child(
                    Form::new()
                        .style(|style| FormStyle {
                            padding: [0.0; 4],
                            ..style
                        })
                        .section(section),
                ),
            )
            .child(note(tr!("restore-apps-note")))
            .maybe_child(failed.read().clone().map(|failed| {
                Text::new(tr!("restore-apps-failed", reason = failed))
                    .foreground_style(ShapeStyle::System(SystemColor::Red))
                    .width(Size::fill())
            }))
            .child(footer(
                busy.then(|| spinner(tr!("restore-installing")).into_element()),
                [
                    Button::new(tr!("greetings-not-now"))
                        .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                        .disabled(busy)
                        .on_press(|_| close()),
                    Button::new(tr!("restore-install"))
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .disabled(busy || chosen.is_empty())
                        .on_press(move |_| {
                            let chosen = chosen.clone();
                            installing.set(true);
                            failed.set(None);
                            run_while_shown(
                                move || install_apps(&chosen),
                                move |installed| match installed {
                                    Ok(()) => close(),
                                    Err(error) => {
                                        installing.set(false);
                                        failed.set(Some(error.to_string()));
                                    }
                                },
                            );
                        }),
                ],
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_manager_apart_is_applied_with_its_own_command() {
        let apart = Restore {
            system: vec!["a".to_owned()],
            account: Some("b".to_owned()),
            account_file: AccountFile::HomeApart,
            ..Restore::default()
        };
        assert_eq!(
            apart.commands(),
            "sudo nixos-rebuild switch\nhome-manager switch"
        );
        let inside = Restore {
            account_file: AccountFile::Home,
            ..apart.clone()
        };
        assert_eq!(inside.commands(), "sudo nixos-rebuild switch");
        let only_home = Restore {
            system: Vec::new(),
            ..apart
        };
        assert_eq!(only_home.commands(), "home-manager switch");
    }
}
