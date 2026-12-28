use bk::prelude::*;
use bk::views::feedback::Alert;
use ctappearance::byte_count;
use services::bus::run_while_shown;
use services::gpu::fan_mode::FanMode;
use services::gpu::power_limit::{self, PowerLimit, PowerMode};
use services::gpu::{Brake, Card, shader_cache};
use services::groups::refused;

use crate::controls::{embedded, secondary, use_synced};
use crate::graphics_fan::CardFan;
use crate::graphics_live::EVERY;
use crate::localize::tr;

#[derive(PartialEq)]
pub struct Performance {
    pub card: Card,
    pub limit: Option<PowerLimit>,
    pub fan: Option<FanMode>,
    pub brake: Option<Brake>,
}

impl Component for Performance {
    fn render(&self) -> impl IntoElement {
        let asked = use_state(|| None::<u32>);
        let failed = use_state(|| false);
        let customizes = use_state(|| false);
        let (fan_asked, fan_failed) = (use_state(|| None), use_state(|| false));
        let fan = self.fan.map(|now| CardFan {
            now,
            asked: fan_asked,
            failed: fan_failed,
        });
        let limit = self.limit.map(|limit| CardMode {
            card: self.card.clone(),
            limit,
            asked,
            failed,
            customizes,
        });
        let is_offered = |mode| self.limit.is_some_and(|limit| limit.watts(mode).is_some());
        let brake =
            self.brake.map(|brake| match brake {
                Brake::Nothing => Row::value(tr!("graphics-brake"), tr!("graphics-brake-nothing")),
                Brake::Power => Row::value(tr!("graphics-brake"), tr!("graphics-brake-power"))
                    .detail(match is_offered(PowerMode::Most) {
                        true => tr!("graphics-brake-power-note"),
                        false => tr!("graphics-brake-power-usual"),
                    }),
                Brake::Heat => Row::value(tr!("graphics-brake"), tr!("graphics-brake-heat"))
                    .detail(match (is_offered(PowerMode::Quiet), self.fan.is_some()) {
                        (true, true) => tr!("graphics-brake-heat-fan-note"),
                        (true, false) => tr!("graphics-brake-heat-note"),
                        (false, _) => tr!("graphics-brake-heat-usual"),
                    }),
                Brake::Other => Row::value(tr!("graphics-brake"), tr!("graphics-brake-other")),
            });
        let rows: Vec<Row> = limit
            .iter()
            .flat_map(CardMode::rows)
            .chain(fan.as_ref().map(CardFan::row))
            .chain(brake)
            .collect();
        let section = rows
            .into_iter()
            .fold(Section::titled(tr!("graphics-performance")), Section::row);
        let notes = [
            limit.map(|limit| limit.note()),
            fan.and_then(|fan| fan.note()),
        ];
        let note = notes.into_iter().flatten().collect::<Vec<_>>().join(" ");
        embedded(Form::new().section(match note.is_empty() {
            true => section,
            false => section.footer(note),
        }))
    }
}

#[derive(Clone, PartialEq)]
struct CardMode {
    card: Card,
    limit: PowerLimit,
    asked: State<Option<u32>>,
    failed: State<bool>,
    customizes: State<bool>,
}

impl CardMode {
    fn watts(&self) -> u32 {
        let now = self.limit.now.round() as u32;
        self.asked.read().unwrap_or(now)
    }

    fn mode(&self) -> PowerMode {
        match *self.customizes.read() {
            true => PowerMode::Custom,
            false => self.limit.mode_of(self.watts()),
        }
    }

    fn note(&self) -> &'static str {
        match (*self.failed.read(), self.mode()) {
            (true, _) => tr!("graphics-power-limit-failed"),
            (false, PowerMode::Balanced) => tr!("graphics-mode-own-limit"),
            (false, _) => tr!("graphics-mode-administrator"),
        }
    }

    fn rows(&self) -> Vec<Row> {
        let (mode, watts) = (self.mode(), self.watts());
        let detail = match mode {
            PowerMode::Quiet => tr!("graphics-mode-quiet-note", watts = watts),
            PowerMode::Balanced => tr!("graphics-mode-balanced-note", watts = watts),
            PowerMode::Most => tr!("graphics-mode-most-note", watts = watts),
            PowerMode::Custom => tr!("graphics-mode-custom-note").to_owned(),
        };
        let menu = Row::new(tr!("graphics-mode"))
            .detail(detail)
            .control(ModePicker(self.clone()));
        let slider = (mode == PowerMode::Custom).then(|| {
            Row::new(tr!("graphics-power-limit"))
                .detail(tr!("graphics-up-to", watts = watts))
                .control(LimitSlider(self.clone()))
        });
        [menu].into_iter().chain(slider).collect()
    }

    fn ask(&self, watts: u32) {
        let (mut asked, mut failed) = (self.asked, self.failed);
        failed.set(false);
        if watts == self.watts() {
            return;
        }
        asked.set(Some(watts));
        let card = self.card.clone();
        run_while_shown(
            move || {
                power_limit::set(&card, watts)?;
                std::thread::sleep(2 * EVERY);
                std::io::Result::Ok(())
            },
            move |changed| {
                asked.set(None);
                if let Err(error) = changed {
                    failed.set(!refused(&error));
                    eprintln!("the power limit was not changed: {error}");
                }
            },
        );
    }
}

fn mode_name(mode: PowerMode) -> &'static str {
    match mode {
        PowerMode::Quiet => tr!("graphics-mode-quiet"),
        PowerMode::Balanced => tr!("graphics-mode-balanced"),
        PowerMode::Most => tr!("graphics-mode-most"),
        PowerMode::Custom => tr!("graphics-mode-custom"),
    }
}

#[derive(PartialEq)]
struct ModePicker(CardMode);

impl Component for ModePicker {
    fn render(&self) -> impl IntoElement {
        let card = self.0.clone();
        let limit = card.limit;
        let is_offered =
            |mode: &PowerMode| *mode == PowerMode::Custom || limit.watts(*mode).is_some();
        let modes: Vec<PowerMode> = PowerMode::ALL.into_iter().filter(is_offered).collect();
        let current = card.mode();
        let names = modes.clone().into_iter().map(mode_name);
        let chosen = modes.iter().position(|mode| *mode == current);
        let shown = use_synced(chosen.unwrap_or_default(), move |index: usize| {
            let mut customizes = card.customizes;
            customizes.set(modes[index] == PowerMode::Custom);
            if let Some(watts) = limit.watts(modes[index]) {
                card.ask(watts);
            }
            Ok(())
        });
        names
            .fold(
                PopUpButton::new(tr!("graphics-mode"), shown),
                PopUpButton::item,
            )
            .disabled(self.0.asked.read().is_some())
    }
}

#[derive(PartialEq)]
struct LimitSlider(CardMode);

impl Component for LimitSlider {
    fn render(&self) -> impl IntoElement {
        let card = self.0.clone();
        let limit = card.limit;
        let (least, most) = (limit.least.ceil(), limit.most.floor());
        let shown = use_synced(card.watts() as f32, move |wanted: f32| {
            card.ask(wanted.round() as u32);
            Ok(())
        });
        let end = |watts: f32| secondary(format!("{watts:.0} W")).font(CAPTION);
        VStack::new()
            .width(Size::px(design::SETTINGS_GRAPHICS_LIMIT))
            .child(
                Slider::new(tr!("graphics-power-limit"), shown)
                    .range(least..=most)
                    .continuous(false)
                    .disabled(self.0.asked.read().is_some()),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(end(least))
                    .child(Spacer::new())
                    .child(end(most)),
            )
    }
}

#[derive(PartialEq)]
pub struct ShaderCache;

impl Component for ShaderCache {
    fn render(&self) -> impl IntoElement {
        let mut size = use_state(|| None::<u64>);
        let mut empties = use_state(|| false);
        let mut asks = use_state(|| false);
        let mut failure = use_state(|| None::<String>);
        use_hook(move || run_while_shown(shader_cache::size, move |found| size.set(Some(found))));
        let held = *size.read();
        let detail = match (*empties.read(), held) {
            (true, _) => Some(tr!("graphics-cache-emptying").to_owned()),
            (false, Some(0)) => Some(tr!("graphics-cache-empty").to_owned()),
            (false, Some(held)) => Some(tr!("graphics-cache-size", size = byte_count(held))),
            (false, None) => None,
        };
        let button = HStack::new()
            .child(
                Button::new(tr!("graphics-cache-empty-ellipsis"))
                    .disabled(*empties.read() || held.unwrap_or(0) == 0)
                    .on_press(move |_| asks.set(true)),
            )
            .alert(asks, move || {
                let held = byte_count(held.unwrap_or(0));
                Alert::new(
                    tr!("graphics-cache-question"),
                    tr!("graphics-cache-message", size = held),
                )
                .confirm(tr!("graphics-cache-confirm"), move |_| {
                    empties.set(true);
                    failure.set(None);
                    run_while_shown(
                        || (shader_cache::empty(), shader_cache::size()),
                        move |(emptied, left)| {
                            empties.set(false);
                            size.set(Some(left));
                            failure.set(emptied.err().map(|error| error.to_string()));
                        },
                    );
                })
            });
        let row = Row::new(tr!("graphics-cache")).control(button);
        let row = match detail {
            Some(detail) => row.detail(detail),
            None => row,
        };
        let section = Section::titled(tr!("graphics-maintenance")).row(row);
        embedded(Form::new().section(match failure.read().clone() {
            Some(error) => section.footer(tr!("graphics-cache-failed", error = error)),
            None => section,
        }))
    }
}
