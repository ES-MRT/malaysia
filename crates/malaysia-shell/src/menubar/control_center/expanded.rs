use bk::animation::use_animated;
use bk::styles::Animation;
use bk::symbol::Symbol;
use cursetools::backlight::Backlight;
use cursetools::bus::{Feed, report, run};
use cursetools::nm;
use cursetools::sound::{self, Output};
use freya_core::prelude::*;
use malaysia_config::ModuleSize;
use malaysia_design::{
    CONTROL_CENTER_GAP, CONTROL_CENTER_MODULE, CONTROL_CENTER_PADDING, CONTROL_CENTER_REFLOW_MS,
};
use torin::prelude::{Gaps, Position, Size};

use super::super::now_playing::{self, Playback};
use super::super::status::{Glyph, closes_on_escape};
use super::super::status_menu::{MenuRow, Row, Trailing};
use super::super::{battery, bluetooth, fast_user, focuses, settings_pane, wifi};
use super::catalog::Control;
use super::tiles::look;
use super::{DisplaySlider, Feeds, Placed, SoundSlider, panel_width, pitch, span};
use crate::localize::tr;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Expanded {
    target: State<Option<Control>>,
    shown: State<Option<Control>>,
    others_shown: State<bool>,
    outputs: State<Vec<Output>>,
    feeds: Feeds,
}

pub(super) fn use_expanded(feeds: Feeds) -> Expanded {
    Expanded {
        target: use_state(|| None),
        shown: use_state(|| None),
        others_shown: use_state(|| false),
        outputs: use_state(Vec::new),
        feeds,
    }
}

impl Expanded {
    pub(super) fn opener(self, control: Control, size: ModuleSize) -> Option<Callback<(), ()>> {
        let small_or_medium = matches!(size, ModuleSize::Small | ModuleSize::Medium);
        let opens = match control {
            Control::Wifi | Control::Bluetooth | Control::Focus => size != ModuleSize::Small,
            Control::Display => small_or_medium,
            Control::Sound => matches!(&*self.feeds.volume.feed.read(), Feed::Ready(_)),
            Control::Battery => matches!(
                &*self.feeds.supply.feed.read(),
                Feed::Ready(supply) if supply.battery.is_some()
            ),
            Control::NowPlaying | Control::FastUserSwitching => true,
            _ => false,
        };
        opens.then(|| Callback::new(move |_| self.open(control)))
    }

    fn open(mut self, control: Control) {
        match control {
            Control::Wifi => {
                self.others_shown.set(false);
                if let Feed::Ready(shown) = &*self.feeds.nm.feed.peek()
                    && let Some(device) = shown.wifi.as_ref().map(|path| path.to_string())
                {
                    run(move |bus| nm::scan(bus, &device), report("Wi-Fi scan"));
                }
            }
            Control::Sound => self.outputs.set(sound::outputs()),
            _ => {}
        }
        self.shown.set(Some(control));
        self.target.set(Some(control));
    }

    pub(super) fn opened(self) -> bool {
        self.target.read().is_some()
    }

    pub(super) fn escape(mut self, event: Event<KeyboardEventData>) {
        match self.target.peek().is_some() && event.key == Key::Named(NamedKey::Escape) {
            true => self.target.set(None),
            false => closes_on_escape(event),
        }
    }

    pub(super) fn collapse(self) -> impl Fn(Event<PressEventData>) {
        let open = self.target.peek().is_some();
        move |_| {
            if open {
                let mut target = self.target;
                target.set(None)
            }
        }
    }

    pub(super) fn around(
        self,
        grid: Element,
        grid_size: (f32, f32),
        placed: &Placed,
        backlight: &Option<Backlight>,
        measure: impl FnMut(Event<SizedEventData>) + 'static,
    ) -> ((f32, f32), Element) {
        let progress = use_animated(
            f32::from(u8::from(self.target.read().is_some())),
            Animation::Spring {
                duration_ms: CONTROL_CENTER_REFLOW_MS,
                bounce: 0.0,
            },
        );
        let grid = rect()
            .width(Size::fill())
            .opacity(1.0 - progress)
            .maybe_child((progress < 1.0).then_some(grid));
        let content = rect().width(Size::fill()).height(Size::fill()).child(grid);
        let Some(control) = self.shown.read().filter(|_| progress > 0.0) else {
            return (grid_size, content.into_element());
        };
        let (top, rows) = self.content(control, backlight);
        let top_height = top
            .as_ref()
            .map_or(0.0, |(_, height)| height + CONTROL_CENTER_GAP);
        let width = panel_width() - 2.0 * CONTROL_CENTER_PADDING;
        let height = top_height + rows.iter().map(Row::height).sum::<f32>();
        let from = placed
            .modules
            .iter()
            .zip(&placed.cells)
            .find(|((placed, _), _)| *placed == control)
            .map_or((0.0, 0.0, width, height), |(&(_, size), &(column, row))| {
                let (columns, rows) = size.cells();
                (
                    pitch(column),
                    pitch(row),
                    span(columns as f32),
                    span(rows as f32),
                )
            });
        let between = |from: f32, to: f32| from + (to - from) * progress;
        let size = (
            grid_size.0,
            between(grid_size.1, height + 2.0 * CONTROL_CENTER_PADDING),
        );
        let detail = rect()
            .position(
                Position::new_absolute()
                    .left(between(from.0, 0.0))
                    .top(between(from.1, 0.0)),
            )
            .width(Size::px(between(from.2, width)))
            .height(Size::px(between(from.3, height)))
            .overflow(Overflow::Clip)
            .on_sized(measure)
            .opacity(progress)
            .on_press(|event: Event<PressEventData>| event.stop_propagation())
            .child(
                rect()
                    .width(Size::px(width))
                    .maybe_child(top.map(|(top, height)| {
                        rect()
                            .width(Size::fill())
                            .height(Size::px(height))
                            .margin(Gaps::new(0.0, 0.0, CONTROL_CENTER_GAP, 0.0))
                            .child(top)
                    }))
                    .children(rows.into_iter().map(|row| {
                        MenuRow {
                            row,
                            stays_open: true,
                        }
                        .into_element()
                    })),
            );
        (size, content.child(detail).into_element())
    }

    fn content(
        self,
        control: Control,
        backlight: &Option<Backlight>,
    ) -> (Option<(Element, f32)>, Vec<Row>) {
        let feeds = self.feeds;
        match control {
            Control::Wifi => (
                None,
                match &*feeds.nm.feed.read() {
                    Feed::Ready(shown) => wifi::rows(shown, self.others_shown),
                    _ => Vec::new(),
                },
            ),
            Control::Bluetooth => (
                None,
                match &*feeds.bluetooth.feed.read() {
                    Feed::Ready(shown) => bluetooth::rows(shown),
                    _ => Vec::new(),
                },
            ),
            Control::Focus => (
                None,
                match &*feeds.focus.feed.read() {
                    Feed::Ready(on) => focuses::rows(*on),
                    _ => Vec::new(),
                },
            ),
            Control::Battery => (
                None,
                match &*feeds.supply.feed.read() {
                    Feed::Ready(shown) => battery::rows(shown, &feeds.profiles.feed.read()),
                    _ => Vec::new(),
                },
            ),
            Control::FastUserSwitching => (None, fast_user::rows()),
            Control::NowPlaying => (
                Some((
                    Playback {
                        live: feeds.playing,
                    }
                    .into_element(),
                    now_playing::panel_size().1,
                )),
                Vec::new(),
            ),
            Control::Display => (
                backlight.clone().map(|backlight| {
                    (
                        DisplaySlider {
                            title: tr!("display"),
                            backlight,
                        }
                        .into_element(),
                        CONTROL_CENTER_MODULE,
                    )
                }),
                vec![
                    look_row(Control::DarkMode, feeds),
                    look_row(Control::NightShift, feeds),
                    Row::Separator,
                    Row::action(tr!("display-settings"), || settings_pane("displays")),
                ],
            ),
            Control::Sound => {
                let top = match &*feeds.volume.feed.read() {
                    Feed::Ready(volume) => Some((
                        SoundSlider {
                            volume: *volume,
                            output: None,
                        }
                        .into_element(),
                        CONTROL_CENTER_MODULE,
                    )),
                    _ => None,
                };
                let mut rows = vec![Row::Header(tr!("sound-output").to_owned())];
                rows.extend(
                    self.outputs
                        .read()
                        .iter()
                        .map(|output| self.output_row(output)),
                );
                rows.push(Row::Separator);
                rows.push(Row::action(tr!("sound-settings"), || {
                    settings_pane("sound")
                }));
                (top, rows)
            }
            _ => (None, Vec::new()),
        }
    }

    fn output_row(self, output: &Output) -> Row {
        let name = output.name.clone();
        let mut outputs = self.outputs;
        Row::Item {
            leading: Some((Glyph::Symbol(Symbol::SpeakerWave), output.current)),
            label: output.label.clone(),
            trailing: Trailing::None,
            enabled: true,
            press: Callback::new(move |_| {
                sound::set_default(sound::SINK, name.clone());
                for output in outputs.write().iter_mut() {
                    output.current = output.name == name;
                }
            }),
        }
    }
}

fn look_row(control: Control, feeds: Feeds) -> Row {
    let look = look(control, feeds, &None);
    Row::Item {
        leading: Some((look.glyph, look.lit)),
        label: control.title().to_owned(),
        trailing: Trailing::None,
        enabled: look.enabled,
        press: look.press.unwrap_or_else(|| Callback::new(|_| {})),
    }
}
