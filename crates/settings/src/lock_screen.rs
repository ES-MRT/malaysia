use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{LockScreen, NEVER_ASK};

use crate::controls::{BLACK, StoredSwitch, keep, trailing, use_synced};
use crate::localize::tr;

pub const DOMAIN: &str = "lock-screen";
const NEVER_SLEEP: i64 = 0;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DISPLAY_SLEEP: [i64; 13] = [
    MINUTE,
    2 * MINUTE,
    3 * MINUTE,
    5 * MINUTE,
    10 * MINUTE,
    20 * MINUTE,
    30 * MINUTE,
    HOUR,
    90 * MINUTE,
    2 * HOUR,
    150 * MINUTE,
    3 * HOUR,
    NEVER_SLEEP,
];
const PASSWORD_DELAY: [i64; 9] = [
    0,
    5,
    MINUTE,
    5 * MINUTE,
    15 * MINUTE,
    HOUR,
    4 * HOUR,
    8 * HOUR,
    NEVER_ASK,
];

pub fn use_settings() -> LockScreen {
    let settings = use_watched(|| vec![config::domain_path(DOMAIN)], LockScreen::load);
    settings.read().clone()
}

pub fn password_row(settings: &LockScreen) -> Row {
    Row::new(tr!("lock-require-password")).control(PasswordDelay {
        chosen: position(&PASSWORD_DELAY, NEVER_ASK, settings.password_delay()),
    })
}

pub fn show_user_row(settings: &LockScreen) -> Row {
    switch("show-user", tr!("lock-show-user"), settings.show_user)
}

fn switch(key: &'static str, label: &'static str, on: bool) -> Row {
    Row::new(label).control(StoredSwitch {
        domain: DOMAIN,
        key,
        label,
        on,
    })
}

pub fn pane(battery: bool) -> Pane {
    let settings = use_settings();
    let on_power = settings.display_sleep_seconds;
    let display_row = |title: &'static str, key: &'static str, seconds: u64| {
        let seconds = i64::try_from(seconds).unwrap_or(i64::MAX);
        let row = Row::new(title).control(DisplaySleep {
            title,
            key,
            chosen: position(&DISPLAY_SLEEP, NEVER_SLEEP, seconds),
        });
        match seconds {
            NEVER_SLEEP => row
                .detail(tr!("lock-display-never-detail"))
                .status(SystemColor::Yellow),
            _ => row,
        }
    };
    let timing = match battery {
        true => Section::new()
            .row(display_row(
                tr!("lock-display-battery"),
                "display-sleep-battery-seconds",
                settings.display_sleep_battery_seconds.unwrap_or(on_power),
            ))
            .row(display_row(
                tr!("lock-display-adapter"),
                "display-sleep-seconds",
                on_power,
            )),
        false => Section::new().row(display_row(
            tr!("lock-display"),
            "display-sleep-seconds",
            on_power,
        )),
    };
    let form = Form::new()
        .section(timing.row(password_row(&settings)))
        .section(
            Section::new()
                .row(show_user_row(&settings))
                .row(Row::new(tr!("lock-show-message")).control(Message {
                    on: settings.show_message,
                    message: settings.message,
                }))
                .row(switch(
                    "show-power-buttons",
                    tr!("lock-show-power"),
                    settings.show_power_buttons,
                )),
        );
    Pane::new(
        DOMAIN,
        tr!("place-lock-screen"),
        Symbol::LockScreen,
        BLACK,
        form,
    )
}

fn position(choices: &[i64], never: i64, seconds: i64) -> usize {
    let last = choices.len() - 1;
    match seconds == never {
        true => last,
        false => choices[..last]
            .iter()
            .position(|choice| *choice >= seconds)
            .unwrap_or(last - 1),
    }
}

#[derive(PartialEq)]
struct DisplaySleep {
    title: &'static str,
    key: &'static str,
    chosen: usize,
}

impl Component for DisplaySleep {
    fn render(&self) -> impl IntoElement {
        let key = self.key;
        let selection = use_synced(self.chosen, move |chosen| {
            let settings = LockScreen::load();
            if settings.password_delay_seconds.is_none() {
                keep(DOMAIN, "password-delay-seconds", settings.password_delay())?;
            }
            keep(DOMAIN, key, DISPLAY_SLEEP[chosen])
        });
        DISPLAY_SLEEP
            .iter()
            .fold(PopUpButton::new(self.title, selection), |popup, seconds| {
                let (hours, minutes) = (seconds / HOUR, seconds % HOUR / MINUTE);
                popup.item(match (hours, minutes) {
                    (0, 0) => tr!("lock-never").to_owned(),
                    (0, _) => tr!("lock-for-minutes", minutes = minutes),
                    (_, 0) => tr!("lock-for-hours", hours = hours),
                    _ => tr!("lock-for-hours-minutes", hours = hours, minutes = minutes),
                })
            })
    }
}

#[derive(PartialEq)]
struct PasswordDelay {
    chosen: usize,
}

impl Component for PasswordDelay {
    fn render(&self) -> impl IntoElement {
        let selection = use_synced(self.chosen, |chosen| {
            keep(DOMAIN, "password-delay-seconds", PASSWORD_DELAY[chosen])
        });
        PASSWORD_DELAY.iter().fold(
            PopUpButton::new(tr!("lock-require-password"), selection),
            |popup, &seconds| {
                popup.item(match seconds {
                    NEVER_ASK => tr!("lock-never").to_owned(),
                    0 => tr!("lock-immediately").to_owned(),
                    1..MINUTE => tr!("lock-after-seconds", seconds = seconds),
                    MINUTE..HOUR => tr!("lock-after-minutes", minutes = (seconds / MINUTE)),
                    _ => tr!("lock-after-hours", hours = (seconds / HOUR)),
                })
            },
        )
    }
}

#[derive(PartialEq)]
struct Message {
    on: bool,
    message: String,
}

impl Component for Message {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let message = self.message.clone();
        rect()
            .child(trailing(vec![
                StoredSwitch {
                    domain: DOMAIN,
                    key: "show-message",
                    label: tr!("lock-show-message"),
                    on: self.on,
                }
                .into_element(),
                Button::new(tr!("lock-set-message"))
                    .disabled(!self.on)
                    .on_press(move |_| open.set(true))
                    .into_element(),
            ]))
            .sheet(open, move || {
                MessageSheet {
                    message: message.clone(),
                    open,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct MessageSheet {
    message: String,
    open: State<bool>,
}

impl Component for MessageSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let message = use_state(|| self.message.clone());
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("lock-message-title")).font(HEADLINE))
            .child(TextField::new(message, tr!("lock-message-title")).auto_focus(true))
            .child(SheetButtons::new(
                tr!("cancel"),
                move |_| open.set(false),
                tr!("ok"),
                move |_| {
                    if keep(DOMAIN, "message", message.peek().trim()).is_ok() {
                        open.set(false);
                    }
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_time_shows_as_the_next_choice_that_is_not_shorter() {
        let shown = |seconds| DISPLAY_SLEEP[position(&DISPLAY_SLEEP, NEVER_SLEEP, seconds)];
        assert_eq!(shown(600), 600);
        assert_eq!(shown(601), 1200);
        assert_eq!(shown(NEVER_SLEEP), NEVER_SLEEP);
        assert_eq!(shown(i64::MAX), 3 * HOUR);
        let delay = |seconds| PASSWORD_DELAY[position(&PASSWORD_DELAY, NEVER_ASK, seconds)];
        assert_eq!(delay(0), 0);
        assert_eq!(delay(NEVER_ASK), NEVER_ASK);
    }
}
