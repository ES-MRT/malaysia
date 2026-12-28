use bk::prelude::*;
use services::bus::run_while_shown;
use services::gpu::fan_mode::{self, FanMode};
use services::groups::refused;

use crate::controls::use_synced;
use crate::graphics_live::EVERY;
use crate::localize::tr;

#[derive(Clone, PartialEq)]
pub struct CardFan {
    pub now: FanMode,
    pub asked: State<Option<FanMode>>,
    pub failed: State<bool>,
}

impl CardFan {
    fn mode(&self) -> FanMode {
        self.asked.read().unwrap_or(self.now)
    }

    pub fn note(&self) -> Option<&'static str> {
        match (*self.failed.read(), self.mode()) {
            (true, _) => Some(tr!("graphics-fan-failed")),
            (false, FanMode::Automatic) => None,
            (false, _) => Some(tr!("graphics-fan-note")),
        }
    }

    pub fn row(&self) -> Row {
        let detail = match self.mode() {
            FanMode::Automatic => tr!("graphics-fan-automatic-note"),
            FanMode::Quiet => tr!("graphics-fan-quiet-note"),
            FanMode::Cool => tr!("graphics-fan-cool-note"),
        };
        Row::new(tr!("graphics-fan"))
            .detail(detail)
            .control(FanPicker(self.clone()))
    }

    fn ask(&self, mode: FanMode) {
        let (mut asked, mut failed) = (self.asked, self.failed);
        failed.set(false);
        asked.set(Some(mode));
        run_while_shown(
            move || {
                fan_mode::set(mode)?;
                std::thread::sleep(2 * EVERY);
                std::io::Result::Ok(())
            },
            move |changed| {
                asked.set(None);
                if let Err(error) = changed {
                    failed.set(!refused(&error));
                    eprintln!("the fan was not changed: {error}");
                }
            },
        );
    }
}

#[derive(PartialEq)]
struct FanPicker(CardFan);

impl Component for FanPicker {
    fn render(&self) -> impl IntoElement {
        let fan = self.0.clone();
        let shown = use_synced(fan.mode() as usize, move |index: usize| {
            fan.ask(FanMode::ALL[index]);
            Ok(())
        });
        [
            tr!("graphics-fan-automatic"),
            tr!("graphics-fan-quiet"),
            tr!("graphics-fan-cool"),
        ]
        .into_iter()
        .fold(
            PopUpButton::new(tr!("graphics-fan"), shown),
            PopUpButton::item,
        )
        .disabled(self.0.asked.read().is_some())
    }
}
