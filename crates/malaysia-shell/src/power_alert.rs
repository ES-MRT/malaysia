use std::time::Duration;

use bk::platform::{RunError, Timers};
use bk::prelude::*;
use bk::views::feedback::Alert;
use ctdesign::DIALOG_ALERT_ICON;
use freya_core::integration::AppComponent;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::layer::{self, Strip};
use crate::localize::tr;
use crate::power::{self, Power};

const COUNTDOWN_SECONDS: u32 = 60;

pub fn run(power: Power) -> Result<(), RunError> {
    let strip = Strip {
        namespace: "power",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
    };
    layer::run(strip, move |_, _| AppComponent::new(Confirm(power)))
}

fn tick(seconds_left: u32) -> (u32, bool) {
    (seconds_left.saturating_sub(1), seconds_left == 1)
}

fn act(power: Power) {
    if let Err(error) = power::run(power) {
        eprintln!("logind did not take {power:?}: {error}");
    }
    std::process::exit(0);
}

fn texts(power: Power, seconds: u32) -> (&'static str, String, &'static str) {
    match power {
        Power::Restart => (
            tr!("restart-question"),
            tr!("restart-countdown", seconds = seconds),
            tr!("restart-now"),
        ),
        Power::LogOut => (
            tr!("log-out-question"),
            tr!("log-out-countdown", seconds = seconds),
            tr!("log-out-now"),
        ),
        _ => (
            tr!("shut-down-question"),
            tr!("shut-down-countdown", seconds = seconds),
            tr!("shut-down-now"),
        ),
    }
}

struct Confirm(Power);

impl App for Confirm {
    fn render(&self) -> impl IntoElement {
        let power = self.0;
        let seconds_left = use_state(|| COUNTDOWN_SECONDS);
        use_hook(move || {
            Timers::get().every(Duration::from_secs(1), move || {
                let mut seconds_left = seconds_left;
                let (next, due) = tick(*seconds_left.peek());
                seconds_left.set(next);
                if due {
                    act(power);
                }
            });
        });
        let (question, countdown, button) = texts(power, *seconds_left.read());
        rect()
            .expanded()
            .center()
            .on_global_key_down(move |event: Event<KeyboardEventData>| match event.key {
                Key::Named(NamedKey::Escape) => std::process::exit(0),
                Key::Named(NamedKey::Enter) => act(power),
                _ => {}
            })
            .child(
                Alert::new(question, countdown)
                    .icon(
                        Image::data(crate::about::drawing())
                            .frame(DIALOG_ALERT_ICON, DIALOG_ALERT_ICON),
                    )
                    .confirm(button, move |_| act(power))
                    .cancel(tr!("cancel"), |_| std::process::exit(0)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdown_acts_once_on_its_sixtieth_tick() {
        let mut seconds_left = COUNTDOWN_SECONDS;
        let due_on: Vec<u32> = (1..=COUNTDOWN_SECONDS + 5)
            .filter(|_| {
                let (next, due) = tick(seconds_left);
                seconds_left = next;
                due
            })
            .collect();
        assert_eq!(due_on, [COUNTDOWN_SECONDS]);
    }
}
