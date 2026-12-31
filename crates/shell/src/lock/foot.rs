use bk::prelude::*;
use config::LockScreen;
use design::{
    LOCK_FIELD_FONT, LOCK_FIELD_VEIL, LOCK_FOOT_BOTTOM, LOCK_FOOT_GAP, LOCK_MESSAGE_WIDTH,
    LOCK_POWER_BUTTON, LOCK_POWER_FONT, LOCK_POWER_GAP, LOCK_POWER_SYMBOL, LOCK_POWER_WIDTH,
};
use nix::unistd::getuid;
use services::accounts;
use services::bus::{run_while_shown, system};
use services::lock_layout::MESSAGE_LINES;
use torin::prelude::{Direction, Gaps};

use super::{INK, LOCKED};
use crate::localize::tr;
use crate::shared::base::power::{Power, allowed_without_asking, run_in_background};

const POWER: &[u8] = include_bytes!("power.svg");

#[derive(Clone, Default, PartialEq)]
pub(super) struct Extras {
    pub(super) picture: Option<Bytes>,
    power: Vec<Power>,
}

pub(super) fn use_extras(settings: &LockScreen, edited: bool) -> State<Extras> {
    let mut extras = use_state(Extras::default);
    let show_user = settings.show_user || edited;
    let show_power = settings.show_power_buttons || edited;
    use_hook(move || {
        let read = move || {
            if !edited {
                LOCKED.wait();
            }
            Extras {
                picture: show_user
                    .then(|| accounts::picture(&system().ok()?, getuid().as_raw()))
                    .flatten(),
                power: match show_power {
                    true => allowed_without_asking(),
                    false => Vec::new(),
                },
            }
        };
        run_while_shown(read, move |read| extras.set(read));
    });
    extras
}

pub(super) fn message(settings: &LockScreen, time_is_over: bool) -> Option<String> {
    match time_is_over {
        true => Some(tr!("lock-time-is-over").to_owned()),
        false => settings.shown_message().map(str::to_owned),
    }
}

#[derive(PartialEq)]
pub(super) struct Foot {
    pub(super) message: Option<String>,
    pub(super) shows_power: bool,
    pub(super) works: bool,
    pub(super) extras: State<Extras>,
}

impl Component for Foot {
    fn render(&self) -> impl IntoElement {
        let power_height = LOCK_POWER_BUTTON + LOCK_POWER_GAP + LOCK_POWER_FONT.line_height as f32;
        rect()
            .expanded()
            .padding(Gaps::new(LOCK_FOOT_GAP, 0.0, LOCK_FOOT_BOTTOM, 0.0))
            .main_align(Alignment::End)
            .cross_align(Alignment::Center)
            .spacing(LOCK_FOOT_GAP)
            .maybe_child(self.message.clone().map(|message| {
                text(message, LOCK_FIELD_FONT, INK)
                    .max_lines(MESSAGE_LINES)
                    .text_align(TextAlign::Center)
                    .width(Size::px(LOCK_MESSAGE_WIDTH))
            }))
            .maybe_child(self.shows_power.then(|| {
                rect()
                    .height(Size::px(power_height))
                    .direction(Direction::Horizontal)
                    .children(self.extras.read().power.iter().map(|&power| {
                        PowerButton {
                            power,
                            works: self.works,
                        }
                        .into_element()
                    }))
            }))
    }
}

#[derive(PartialEq)]
struct PowerButton {
    power: Power,
    works: bool,
}

impl Component for PowerButton {
    fn render(&self) -> impl IntoElement {
        let PowerButton { power, works } = *self;
        let mut armed = use_state(|| false);
        let title = match (power, *armed.read()) {
            (Power::Restart, false) => tr!("lock-restart"),
            (Power::Restart, true) => tr!("lock-restart-confirm"),
            (Power::ShutDown, false) => tr!("lock-shut-down"),
            (Power::ShutDown, true) => tr!("lock-shut-down-confirm"),
            _ => tr!("lock-sleep"),
        };
        let symbol = match power {
            Power::Restart => Image::system(Symbol::ArrowClockwise),
            Power::ShutDown => Image::data(POWER).rendering_mode(TemplateRenderingMode::Template),
            _ => Image::system(Symbol::Moon),
        };
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(title)
            .width(Size::px(LOCK_POWER_WIDTH))
            .cross_align(Alignment::Center)
            .spacing(LOCK_POWER_GAP)
            .on_pointer_leave(move |_| armed.set_if_modified(false))
            .on_press(move |_| {
                if works && (power == Power::Sleep || *armed.peek()) {
                    run_in_background(power);
                }
                armed.set(power != Power::Sleep && !*armed.peek());
            })
            .child(
                rect()
                    .width(Size::px(LOCK_POWER_BUTTON))
                    .height(Size::px(LOCK_POWER_BUTTON))
                    .corner_radius(LOCK_POWER_BUTTON / 2.0)
                    .background(color(LOCK_FIELD_VEIL))
                    .center()
                    .child(symbol.size(LOCK_POWER_SYMBOL).color(INK)),
            )
            .child(text(title, LOCK_POWER_FONT, INK))
    }
}
