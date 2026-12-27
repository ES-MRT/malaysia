use std::rc::Rc;

use bk::prelude::*;
use config::LockScreen;
use design::{
    LOCK_FIELD_BOTTOM, LOCK_FIELD_FONT, LOCK_FIELD_VEIL, LOCK_FOOT_BOTTOM, LOCK_FOOT_GAP,
    LOCK_MESSAGE_WIDTH, LOCK_POWER_BUTTON, LOCK_POWER_FONT, LOCK_POWER_GAP, LOCK_POWER_SYMBOL,
    LOCK_POWER_WIDTH,
};
use nix::unistd::getuid;
use services::accounts;
use services::bus::{run_while_shown, system};
use torin::prelude::{Direction, Gaps};

use super::{INK, LOCKED};
use crate::localize::tr;
use crate::power::{Power, allowed_without_asking, run_in_background};

const POWER: &[u8] = include_bytes!("power.svg");
const MESSAGE_LINES: usize = 3;

#[derive(Clone, Default, PartialEq)]
pub(super) struct Extras {
    pub(super) picture: Option<Bytes>,
    power: Vec<Power>,
}

pub(super) fn use_extras(settings: &LockScreen) -> State<Extras> {
    let mut extras = use_state(Extras::default);
    let (show_user, show_power) = (settings.show_user, settings.show_power_buttons);
    use_hook(move || {
        let read = move || {
            LOCKED.wait();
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

#[derive(PartialEq)]
pub(super) struct Foot {
    pub(super) settings: Rc<LockScreen>,
    pub(super) extras: State<Extras>,
    pub(super) time_is_over: bool,
}

impl Component for Foot {
    fn render(&self) -> impl IntoElement {
        let settings = &self.settings;
        let message = match self.time_is_over {
            true => Some(tr!("lock-time-is-over").to_owned()),
            false => Some(settings.message.clone())
                .filter(|message| settings.show_message && !message.is_empty()),
        };
        let power_height = LOCK_POWER_BUTTON + LOCK_POWER_GAP + LOCK_POWER_FONT.line_height as f32;
        rect()
            .min_height(Size::px(LOCK_FIELD_BOTTOM))
            .padding(Gaps::new(LOCK_FOOT_GAP, 0.0, LOCK_FOOT_BOTTOM, 0.0))
            .main_align(Alignment::End)
            .cross_align(Alignment::Center)
            .spacing(LOCK_FOOT_GAP)
            .maybe_child(message.map(|message| {
                text(message, LOCK_FIELD_FONT, INK)
                    .max_lines(MESSAGE_LINES)
                    .text_align(TextAlign::Center)
                    .max_width(Size::px(LOCK_MESSAGE_WIDTH))
            }))
            .maybe_child(settings.show_power_buttons.then(|| {
                rect()
                    .height(Size::px(power_height))
                    .direction(Direction::Horizontal)
                    .children(
                        self.extras
                            .read()
                            .power
                            .iter()
                            .map(|&power| PowerButton { power }.into_element()),
                    )
            }))
    }
}

#[derive(PartialEq)]
struct PowerButton {
    power: Power,
}

impl Component for PowerButton {
    fn render(&self) -> impl IntoElement {
        let power = self.power;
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
                if power == Power::Sleep || *armed.peek() {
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
