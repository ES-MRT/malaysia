use bk::animation::use_animated;
use bk::prelude::ScrollView;
use bk::styles::Animation;
use bk::symbol::Symbol;
use config::{Enhancements, ModuleSize};
use ctdesign::MENU_POPOVER;
use design::{
    CONTROL_CENTER_CARD_RADIUS, CONTROL_CENTER_DISPLAY_TOGGLES, CONTROL_CENTER_IDLE_PLAYING_CARD,
    CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_MODULE, CONTROL_CENTER_OUTPUTS_AREA,
    CONTROL_CENTER_PADDING, CONTROL_CENTER_REFLOW_MS, MENUBAR_STATUS_MENU_WIDTH,
};
use freya_core::prelude::*;
use services::backlight::Backlight;
use services::bus::{Feed, report, run};
use services::sound::{self, DeviceType, Output};
use services::{nm, power};
use torin::prelude::{Alignment, Direction, Gaps, Position, Size};

use super::catalog::Control;
use super::edit::reflow;
use super::tiles::{WAVEFORM, idle_playing};
use super::{
    BarVolume, DisplaySlider, Feeds, Placed, bar_volume_height, display_rows, display_toggles,
    panel_width, pitch, span,
};
use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::look::glyph::Glyph;
use crate::shared::player::now_playing::{self, Playback};
use crate::shared::status::item::closes_on_escape;
use crate::shared::status::menu::{MenuRow, Row, Trailing};
use crate::shared::status::{
    battery, bluetooth, focuses, mirroring, sound_enhancements, users, wifi,
};

#[derive(Clone, Copy, PartialEq)]
enum SoundPage {
    Outputs { returned: bool },
    Enhancements,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Expanded {
    target: State<Option<Control>>,
    shown: State<Option<Control>>,
    others_shown: State<bool>,
    outputs: State<Vec<Output>>,
    sound_page: State<SoundPage>,
    feeds: Feeds,
}

pub(super) fn use_expanded(feeds: Feeds, outputs: &[Output]) -> Expanded {
    Expanded {
        target: use_state(|| None),
        shown: use_state(|| None),
        others_shown: use_state(|| false),
        outputs: use_state(|| outputs.to_vec()),
        sound_page: use_state(|| SoundPage::Outputs { returned: false }),
        feeds,
    }
}

pub(super) fn sound_size(feeds: Feeds, outputs: &[Output]) -> (f32, f32) {
    let under_volume = matches!(&*feeds.volume.feed.read(), Feed::Ready(_));
    let rows = sound_rows(
        feeds,
        outputs,
        false,
        Callback::new(|_| {}),
        Callback::new(|_| {}),
    );
    bar_size(under_volume, &bar_rows(under_volume, rows)).0
}

fn bar_rows(under_volume: bool, mut rows: Vec<Row>) -> Vec<Row> {
    if let Some(last) = rows.iter_mut().rfind(|row| **row == Row::Separator) {
        *last = Row::Rule;
    }
    if under_volume {
        rows.insert(0, Row::Separator);
    }
    rows
}

fn bar_size(under_volume: bool, rows: &[Row]) -> ((f32, f32), f32) {
    let volume = match under_volume {
        true => bar_volume_height(),
        false => 0.0,
    };
    let all = rows[usize::from(under_volume)..]
        .iter()
        .take_while(|row| !matches!(row, Row::Separator | Row::Rule))
        .map(Row::height)
        .sum::<f32>();
    let shown = all.min(CONTROL_CENTER_OUTPUTS_AREA - MENU_POPOVER.separator_margin);
    (
        (
            MENUBAR_STATUS_MENU_WIDTH - 2.0 * MENU_POPOVER.padding,
            volume + rows.iter().map(Row::height).sum::<f32>() - all + shown,
        ),
        shown,
    )
}

fn output_symbol(device: DeviceType) -> Symbol {
    match device {
        DeviceType::BuiltIn if power::has_battery() => Symbol::LaptopComputer,
        DeviceType::BuiltIn => Symbol::DesktopComputer,
        DeviceType::Hdmi => Symbol::Display,
        DeviceType::Usb | DeviceType::Bluetooth | DeviceType::Virtual => Symbol::SpeakerWave2Fill,
    }
}

fn sound_rows(
    feeds: Feeds,
    outputs: &[Output],
    returned: bool,
    chosen: Callback<String, ()>,
    enhance: Callback<(), ()>,
) -> Vec<Row> {
    let mut rows = vec![Row::Header(tr!("sound-output").to_owned())];
    rows.extend(outputs.iter().map(|output| {
        let (name, chosen) = (output.name.clone(), chosen.clone());
        Row::Item {
            leading: Some((
                Glyph::Symbol(output_symbol(output.device_type)),
                output.current,
            )),
            label: output.label.clone(),
            trailing: Trailing::None,
            enabled: true,
            press: Callback::new(move |_| chosen.call(name.clone())),
        }
    }));
    rows.push(Row::Separator);
    if let Feed::Ready(settings) = &*feeds.enhancements.feed.read() {
        rows.push(Row::Item {
            leading: Some((Glyph::Svg(WAVEFORM), settings.enabled)),
            label: tr!("sound-enhancements").to_owned(),
            trailing: Trailing::Page {
                state: sound_enhancements::state(settings).to_owned(),
                returned,
            },
            enabled: true,
            press: enhance,
        });
        rows.push(Row::Separator);
    }
    rows.push(Row::action(tr!("sound-settings"), || {
        settings_pane("sound")
    }));
    rows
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
            Control::ScreenMirroring => {
                matches!(&*self.feeds.mirroring.feed.read(), Feed::Ready(_))
            }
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
            Control::Sound => {
                self.outputs.set(sound::outputs());
                self.sound_page.set(SoundPage::Outputs { returned: false });
            }
            _ => {}
        }
        self.shown.set(Some(control));
        self.target.set(Some(control));
    }

    pub(super) fn opened(self) -> bool {
        self.target.read().is_some()
    }

    fn back(mut self) -> bool {
        if *self.sound_page.peek() == SoundPage::Enhancements {
            self.sound_page.set(SoundPage::Outputs { returned: true });
        } else if self.target.peek().is_some() {
            self.target.set(None);
        } else {
            return false;
        }
        true
    }

    pub(super) fn escape(self, event: Event<KeyboardEventData>) {
        if event.key != Key::Named(NamedKey::Escape) || !self.back() {
            closes_on_escape(event)
        }
    }

    pub(super) fn use_sound_page(self) -> f32 {
        use_animated(
            f32::from(u8::from(*self.sound_page.read() == SoundPage::Enhancements)),
            reflow(),
        )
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
        let page = self.use_sound_page();
        let grid = rect()
            .width(Size::px(panel_width() - 2.0 * CONTROL_CENTER_PADDING))
            .opacity(1.0 - progress)
            .maybe_child((progress < 1.0).then_some(grid));
        let content = rect()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::End)
            .child(grid);
        let Some(control) = self.shown.read().filter(|_| progress > 0.0) else {
            return (grid_size, content.into_element());
        };
        let ((width, height), pages) = self.detail(control, backlight, page);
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
        let card = (
            width + 2.0 * MENU_POPOVER.padding,
            height + 2.0 * MENU_POPOVER.padding,
        );
        let between = |from: f32, to: f32| from + (to - from) * progress;
        let size = (between(grid_size.0, card.0), between(grid_size.1, card.1));
        let detail = rect()
            .position(
                Position::new_absolute()
                    .left(between(from.0, -CONTROL_CENTER_PADDING))
                    .top(between(from.1, -CONTROL_CENTER_PADDING)),
            )
            .width(Size::px(between(from.2, card.0)))
            .height(Size::px(between(from.3, card.1)))
            .padding(Gaps::new_all(MENU_POPOVER.padding))
            .corner_radius(CONTROL_CENTER_CARD_RADIUS)
            .overflow(Overflow::Clip)
            .on_sized(measure)
            .opacity(progress)
            .on_press(|event: Event<PressEventData>| event.stop_propagation())
            .child(pages);
        (size, content.child(detail).into_element())
    }

    pub(super) fn detail(
        self,
        control: Control,
        backlight: &Option<Backlight>,
        page: f32,
    ) -> ((f32, f32), Element) {
        if control == Control::Sound {
            return self.bar_sound(true, page);
        }
        let (top, rows) = self.content(control, backlight);
        let gap = match rows.is_empty() {
            true => 0.0,
            false => CONTROL_CENTER_LABEL_GAP,
        };
        let top_height = top.as_ref().map_or(0.0, |(_, height)| height + gap);
        let width = panel_width() - 2.0 * MENU_POPOVER.padding;
        let height = top_height + rows.iter().map(Row::height).sum::<f32>();
        let first = rect()
            .width(Size::px(width))
            .maybe_child(top.map(|(top, height)| {
                rect()
                    .width(Size::fill())
                    .height(Size::px(height))
                    .margin(Gaps::new(0.0, 0.0, gap, 0.0))
                    .child(top)
            }))
            .children(rows.into_iter().map(|row| {
                MenuRow {
                    row,
                    stays_open: true,
                }
                .into_element()
            }));
        ((width, height), first.into_element())
    }

    pub(super) fn bar_sound(self, card: bool, page: f32) -> ((f32, f32), Element) {
        let volume = match &*self.feeds.volume.feed.read() {
            Feed::Ready(volume) => Some(BarVolume {
                volume: *volume,
                card,
            }),
            _ => None,
        };
        let mut rows = bar_rows(volume.is_some(), self.content(Control::Sound, &None).1);
        let ((width, height), shown) = bar_size(volume.is_some(), &rows);
        let size = match card {
            true => (panel_width() - 2.0 * MENU_POPOVER.padding, height),
            false => (width, height),
        };
        let mut listed = rows.split_off(usize::from(volume.is_some()));
        let below = listed.split_off(1 + self.outputs.read().len());
        let room =
            Platform::get().current_window().root_size.read().height - 2.0 * MENU_POPOVER.padding;
        let list = shown - (height - room).floor().max(0.0);
        let row = |row| {
            MenuRow {
                row,
                stays_open: true,
            }
            .into_element()
        };
        let first = rect()
            .width(Size::px(size.0))
            .maybe_child(volume)
            .children(rows.into_iter().map(row))
            .child(
                rect()
                    .height(Size::px(list.max(0.0)))
                    .child(ScrollView::new().children(listed.into_iter().map(row))),
            )
            .children(below.into_iter().map(row));
        self.paged(first, size, page)
    }

    fn paged(self, first: Rect, (width, height): (f32, f32), page: f32) -> ((f32, f32), Element) {
        let second = sound_enhancements::page_size();
        let between = |from: f32, to: f32| from + (to - from) * page;
        let size = (between(width, second.0), between(height, second.1));
        let pages = rect()
            .width(Size::px(size.0))
            .height(Size::px(size.1))
            .overflow(Overflow::Clip)
            .direction(Direction::Horizontal)
            .offset_x(match page < 1.0 {
                true => -page * width,
                false => 0.0,
            })
            .maybe_child((page < 1.0).then_some(first))
            .maybe_child((page > 0.0).then(|| self.enhancements_page()));
        (size, pages.into_element())
    }

    fn enhancements_page(self) -> sound_enhancements::Page {
        let mut sound_page = self.sound_page;
        sound_enhancements::Page {
            settings: match &*self.feeds.enhancements.feed.read() {
                Feed::Ready(settings) => settings.clone(),
                _ => Enhancements::default(),
            },
            output: self
                .outputs
                .read()
                .iter()
                .find(|output| output.current)
                .map(|output| output.label.clone())
                .unwrap_or_default(),
            back: Callback::new(move |_| sound_page.set(SoundPage::Outputs { returned: true })),
        }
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
            Control::ScreenMirroring => (
                None,
                match &*feeds.mirroring.feed.read() {
                    Feed::Ready(shown) => mirroring::rows(shown),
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
            Control::FastUserSwitching => (None, users::rows()),
            Control::NowPlaying => {
                let top = match &*feeds.playing.feed.read() {
                    Feed::Ready(_) => (
                        Playback {
                            live: feeds.playing,
                        }
                        .into_element(),
                        now_playing::panel_size().1,
                    ),
                    _ => (
                        idle_playing(),
                        CONTROL_CENTER_IDLE_PLAYING_CARD - 2.0 * MENU_POPOVER.padding,
                    ),
                };
                (Some(top), Vec::new())
            }
            Control::Display => {
                let slider = backlight.clone().map(|backlight| {
                    rect()
                        .width(Size::fill())
                        .height(Size::px(CONTROL_CENTER_MODULE))
                        .child(DisplaySlider {
                            title: tr!("display"),
                            backlight,
                        })
                });
                let inset = CONTROL_CENTER_PADDING - MENU_POPOVER.padding;
                let height = match slider {
                    Some(_) => CONTROL_CENTER_MODULE + CONTROL_CENTER_DISPLAY_TOGGLES,
                    None => CONTROL_CENTER_DISPLAY_TOGGLES,
                };
                let top = rect()
                    .width(Size::fill())
                    .padding(Gaps::new(inset, 0.0, 0.0, 0.0))
                    .maybe_child(slider)
                    .child(display_toggles(feeds).padding(Gaps::new_symmetric(0.0, inset)));
                (
                    Some((top.into_element(), inset + height)),
                    display_rows().into(),
                )
            }
            Control::Sound => {
                let (mut outputs, mut sound_page) = (self.outputs, self.sound_page);
                let rows = sound_rows(
                    feeds,
                    &self.outputs.read(),
                    *sound_page.read() == SoundPage::Outputs { returned: true },
                    Callback::new(move |name: String| {
                        sound::set_default(sound::SINK, name.clone());
                        for output in outputs.write().iter_mut() {
                            output.current = output.name == name;
                        }
                    }),
                    Callback::new(move |_| sound_page.set(SoundPage::Enhancements)),
                );
                (None, rows)
            }
            _ => (None, Vec::new()),
        }
    }
}
