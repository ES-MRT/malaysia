use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use config::{LockScreen, NEVER_ASK, Wallpaper};
use ctdesign::SETTINGS;
use torin::prelude::Gaps;

use crate::arrange::Screen;
use crate::controls::{
    BLACK, StoredSwitch, embedded, keep, pane_form, saved, trailing, use_synced,
};
use crate::localize::tr;
use crate::lock_preview::{Group, Header, Stage, edit_on_screen, use_look};
use crate::lock_wallpaper::{Slide, Track, close_wallpaper_chooser, slide, use_shared};
use crate::{clock_appearance, lock_displays, lock_wallpaper};

pub use crate::lock_wallpaper::show_wallpaper_chooser;

pub const DOMAIN: &str = "lock-screen";
const NEVER_SLEEP: i64 = 0;
const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const GO: Animation = Animation::Ease { duration_ms: 320 };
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

fn timing(section: Section, settings: &LockScreen, battery: bool) -> Section {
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
        true => section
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
        false => section.row(display_row(
            tr!("lock-display"),
            "display-sleep-seconds",
            on_power,
        )),
    };
    timing.row(password_row(settings))
}

fn customized_row(settings: &LockScreen) -> Row {
    let title = tr!("lock-customize");
    let switch = StoredSwitch {
        domain: DOMAIN,
        key: "customized",
        label: title,
        on: settings.customized,
    };
    let edit = settings.customized.then(|| {
        Button::new(tr!("lock-edit-on-screen"))
            .on_press(|_| edit_on_screen())
            .into_element()
    });
    let controls = edit.into_iter().chain([switch.into_element()]);
    Row::new(title)
        .detail(match settings.customized {
            true => tr!("lock-customize-on-detail"),
            false => tr!("lock-customize-off-detail"),
        })
        .control(trailing(controls.collect()))
}

fn shown_rows(section: Section, settings: &LockScreen) -> Section {
    let message = Row::new(tr!("alert-message")).control(Message {
        on: settings.show_message,
        message: settings.message.clone(),
    });
    section
        .row(switch(
            "show-user",
            tr!("lock-user-and-photo"),
            settings.show_user,
        ))
        .row(
            match settings.show_message && !settings.message.is_empty() {
                true => message.detail(settings.message.clone()),
                false => message,
            },
        )
        .row(switch(
            "show-power-buttons",
            tr!("lock-show-power"),
            settings.show_power_buttons,
        ))
}

pub fn pane(battery: bool, screens: &[Screen], account: String, picture: Option<Bytes>) -> Pane {
    let settings = use_settings();
    let shared = use_shared();
    let look = use_look(&settings, screens, account, picture);
    let slide = *slide().read();
    let stage = Stage {
        all: use_state(|| false),
        large: use_state(|| false),
        chooses_wallpaper: matches!(slide, Slide::Opening | Slide::Open),
        go_to: use_state(|| None),
    };
    let mut go_to = stage.go_to;
    use_side_effect(move || {
        let wanted = *go_to.read();
        match wanted {
            Some(Group::Wallpaper) if *lock_wallpaper::slide().peek() == Slide::Open => {
                go_to.set(None);
            }
            Some(_) => close_wallpaper_chooser(),
            None => {}
        }
    });
    let titled = |group, title| {
        Section::new().header(GroupTitle {
            group,
            title,
            go_to,
        })
    };
    let clock = titled(Some(Group::Clock), tr!("clock"));
    let wallpaper = titled(Some(Group::Wallpaper), tr!("lock-wallpaper"));
    let shown = titled(Some(Group::Shown), tr!("lock-what-shows"));
    let displays = titled(None, tr!("lock-displays"));
    let locking = titled(None, tr!("lock-locking"));
    let options = Form::new()
        .style(|style| FormStyle {
            header_padding: [
                0.0,
                style.header_padding[1],
                style.header_padding[2],
                style.header_padding[3],
            ],
            ..style
        })
        .section(Section::new().row(customized_row(&settings)))
        .section(clock_appearance::rows(
            clock,
            &settings,
            settings.customized,
        ))
        .section(lock_wallpaper::section(wallpaper, &shared))
        .section(shown_rows(shown, &settings));
    let options = match settings.customized && !look.displays.is_empty() {
        true => options.section(lock_displays::section(displays, &look, stage.all)),
        false => options,
    };
    let options = options
        .section(timing(locking, &settings, battery))
        .section(Section::new().header(Restore {
            disabled: settings.looks_untouched() && !shared.own,
        }));
    let header = Header {
        look,
        own_wallpaper: shared.own,
        stage,
    };
    let form = match slide {
        Slide::Closed => options,
        _ => pane_form(Track {
            options: embedded(options).into_element(),
        }),
    };
    Pane::new(
        DOMAIN,
        tr!("lock-title"),
        Symbol::LockScreen,
        BLACK,
        form.pinned(Section::new().header(header)),
    )
    .topic(tr!("clock-typeface"))
    .toolbar(ToolbarItem::new(
        ToolbarItemPlacement::PrimaryAction,
        ShowLarge { open: stage.large },
    ))
}

#[derive(PartialEq)]
struct ShowLarge {
    open: State<bool>,
}

impl Component for ShowLarge {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        Button::new(tr!("lock-show-large")).on_press(move |_| open.set(true))
    }
}

#[derive(PartialEq)]
struct GroupTitle {
    group: Option<Group>,
    title: &'static str,
    go_to: State<Option<Group>>,
}

impl Component for GroupTitle {
    fn render(&self) -> impl IntoElement {
        let scroll = use_hook(try_consume_context::<ScrollController>);
        let settled = use_hook(|| *slide().peek() == Slide::Closed);
        let mut sized = use_state(|| false);
        let (group, mut go_to) = (self.group, self.go_to);
        let title = self.title;
        use_side_effect(move || {
            let wanted = group.is_some() && *go_to.read() == group;
            if settled && wanted && *sized.read() {
                if let Some(scroll) = scroll {
                    let top = ScrollPosition::id(title, Some(Alignment::Start));
                    scroll.scroll_to(top, GO);
                }
                go_to.set(None);
            }
        });
        let font = Font {
            weight: SETTINGS.form_header_weight,
            ..FormStyle::tengen().header_font
        };
        rect()
            .width(Size::fill())
            .padding(Gaps::new(SETTINGS.form_header_padding_top, 0.0, 0.0, 0.0))
            .on_sized(move |_| sized.set_if_modified(true))
            .child(Text::new(title).font(font))
            .id(title)
    }
}

#[derive(PartialEq)]
struct Restore {
    disabled: bool,
}

impl Component for Restore {
    fn render(&self) -> impl IntoElement {
        let mut asking = use_state(|| false);
        rect()
            .width(Size::fill())
            .cross_align(Alignment::End)
            .child(
                Button::new(tr!("lock-restore"))
                    .disabled(self.disabled)
                    .on_press(move |_| asking.set(true)),
            )
            .alert(asking, || {
                Alert::new(tr!("lock-restore-question"), tr!("lock-restore-detail")).confirm(
                    tr!("display-revert"),
                    |()| {
                        let _ = saved("the lock screen's look", LockScreen::restore_look());
                        let _ = saved("the lock wallpaper", Wallpaper::forget_lock());
                    },
                )
            })
    }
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
