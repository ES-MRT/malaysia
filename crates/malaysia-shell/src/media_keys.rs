use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use bk::canvas::Canvas;
use bk::extension::connection;
use bk::platform::RunError;
use bk::prelude::{Animation, Palette, use_animated_opacity};
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, TemplateRenderingMode};
use bk::theme::{color, resolved};
use ctdesign::{HEADLINE, MENUBAR_HEIGHT, Rgba};
use cursetools::backlight::{self, Backlight};
use cursetools::bus::Feed;
use cursetools::sound::{self, Volume};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use malaysia_config::Focuses;
use malaysia_design::{
    HAIBARA_SHADOW_BLUR_LIGHT, HAIBARA_SHADOW_Y, INDICATOR_BAR, INDICATOR_GAP, INDICATOR_HEIGHT,
    INDICATOR_INK_DARK, INDICATOR_MARGIN, INDICATOR_PADDING_END, INDICATOR_PADDING_START,
    INDICATOR_RADIUS, INDICATOR_SEGMENT_GAP, INDICATOR_STAY_MS, INDICATOR_SUN, INDICATOR_SYMBOL,
    INDICATOR_TOP, INDICATOR_UNLIT, INDICATOR_WIDTH, NOTIFICATION_SLIDE_OUT_MS,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::haibara::edge;
use crate::layer::{self, Strip, StripHandle};
use crate::localize::tr;
use crate::menubar::focuses::{self, FocusOn};
use crate::menubar::mpris;
use crate::menubar::system_menu::{SYSTEM_MENU, SYSTEM_MENU_PATH};
use crate::notifications::view::veil;
use crate::tools::call;

const NAME: &str = "org.malaysia.MediaKeys";
const PATH: &str = "/org/malaysia/MediaKeys";
const STEPS: u32 = 16;
const VOLUME_UNITS: u32 = 1024;
const STAY: Duration = Duration::from_millis(INDICATOR_STAY_MS);
const SHADOW_ROOM: f32 = HAIBARA_SHADOW_Y + HAIBARA_SHADOW_BLUR_LIGHT;
const TOP: f32 = MENUBAR_HEIGHT as f32 + INDICATOR_TOP;
const SUN: &[u8] = include_bytes!("menubar/symbols/sun.svg");
const KEYBOARD: &[u8] = include_bytes!("menubar/symbols/bar-keyboard-brightness.svg");
const MOON: &[u8] = include_bytes!("menubar/symbols/bar-focus.svg");
const WAVE_CENTRE: (f32, f32) = (21.2, 22.8);
const WAVE_RADII: [f32; 3] = [9.3, 15.1, 20.9];
const WAVE_COS: f32 = 0.857;
const WAVE_SIN: f32 = 0.515;

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "media-keys",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Right,
        size: (
            (SHADOW_ROOM + INDICATOR_WIDTH + INDICATOR_MARGIN) as u32,
            (TOP + INDICATOR_HEIGHT + SHADOW_ROOM) as u32,
        ),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: Some((INDICATOR_RADIUS as u32, 0)),
        glass: false,
    };
    layer::run(strip, |_, strip| {
        strip.input(&[]);
        AppComponent::new(MediaKeys { strip })
    })
}

enum Key {
    Display { up: bool },
    Keyboard { up: bool },
    Volume { up: bool },
    Mute,
    Player(&'static str),
    Followed(Option<String>),
    DoNotDisturb,
}

struct Keys(Sender<Key>);

#[zbus::interface(name = "org.malaysia.MediaKeys", spawn = false)]
impl Keys {
    fn brightness_down(&self) {
        let _ = self.0.send(Key::Display { up: false });
    }

    fn brightness_up(&self) {
        let _ = self.0.send(Key::Display { up: true });
    }

    fn keyboard_brightness_down(&self) {
        let _ = self.0.send(Key::Keyboard { up: false });
    }

    fn keyboard_brightness_up(&self) {
        let _ = self.0.send(Key::Keyboard { up: true });
    }

    fn previous_track(&self) {
        let _ = self.0.send(Key::Player("Previous"));
    }

    fn play_pause(&self) {
        let _ = self.0.send(Key::Player("PlayPause"));
    }

    fn next_track(&self) {
        let _ = self.0.send(Key::Player("Next"));
    }

    fn mute(&self) {
        let _ = self.0.send(Key::Mute);
    }

    fn volume_down(&self) {
        let _ = self.0.send(Key::Volume { up: false });
    }

    fn volume_up(&self) {
        let _ = self.0.send(Key::Volume { up: true });
    }

    fn do_not_disturb(&self) {
        let _ = self.0.send(Key::DoNotDisturb);
    }
}

async fn serve(keys: Sender<Key>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Keys(keys)).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

#[derive(Clone, Copy, PartialEq)]
enum Indicator {
    Display(f32),
    Keyboard(f32),
    Volume(Volume),
    DoNotDisturb(bool),
}

fn act(pressed: Receiver<Key>, indicators: UnboundedSender<Indicator>) {
    let mut last_volume = None;
    let mut player = None::<String>;
    for key in pressed {
        let indicator = match key {
            Key::Display { up } => dim(backlight::display(), up, 1).map(Indicator::Display),
            Key::Keyboard { up } => dim(backlight::keyboard(), up, 0).map(Indicator::Keyboard),
            Key::Volume { up } => recent(last_volume)
                .or_else(current_volume)
                .map(|volume| Indicator::Volume(turn(volume, up))),
            Key::Mute => current_volume().map(|volume| {
                let muted = !volume.muted;
                sound::set_muted(muted);
                let level = recent(last_volume).map_or(volume.level, |last| last.level);
                Indicator::Volume(Volume {
                    level,
                    muted,
                    ..volume
                })
            }),
            Key::Player(method) => {
                if let Some(player) = &player {
                    mpris::control(player, method);
                }
                None
            }
            Key::Followed(followed) => {
                player = followed;
                None
            }
            Key::DoNotDisturb => {
                let on = FocusOn(Focuses::load().current());
                focuses::set(focuses::toggled(on), i64::MAX);
                Some(Indicator::DoNotDisturb(Focuses::load().current().is_some()))
            }
        };
        if let Some(indicator) = indicator {
            let _ = indicators.unbounded_send(indicator);
        }
        if let Some(Indicator::Volume(volume)) = indicator {
            last_volume = Some((volume, Instant::now()));
            let body = (f64::from(volume.level), volume.muted, volume.playing);
            if let Err(error) = call(SYSTEM_MENU, SYSTEM_MENU_PATH, "VolumeKeyPressed", &body) {
                eprintln!("the menu bar did not show the volume: {error}");
            }
        }
    }
}

fn recent(last: Option<(Volume, Instant)>) -> Option<Volume> {
    last.filter(|(_, at)| at.elapsed() < STAY)
        .map(|(volume, _)| volume)
}

fn current_volume() -> Option<Volume> {
    match sound::read() {
        Feed::Ready(volume) => Some(volume),
        _ => None,
    }
}

fn turn(volume: Volume, up: bool) -> Volume {
    if volume.muted {
        sound::set_muted(false);
    }
    let units = (volume.level * VOLUME_UNITS as f32).round() as u32;
    let level = next_level(units, VOLUME_UNITS, up, 0) as f32 / VOLUME_UNITS as f32;
    sound::set_level(level);
    Volume {
        level,
        muted: false,
        ..volume
    }
}

fn dim(backlight: Option<Backlight>, up: bool, lowest_step: u32) -> Option<f32> {
    let Backlight {
        subsystem,
        name,
        max,
        level,
    } = backlight?;
    let level = next_level(level, max, up, lowest_step);
    if let Err(error) = backlight::store(subsystem, &name, level) {
        eprintln!("the brightness was not changed: {error}");
        return None;
    }
    Some(level as f32 / max as f32)
}

fn next_level(level: u32, max: u32, up: bool, lowest_step: u32) -> u32 {
    let steps = STEPS.min(max);
    let mut grid = (lowest_step..=steps).map(|step| (step * max + steps / 2) / steps);
    match up {
        true => grid.find(|step| *step > level).unwrap_or(max),
        false => grid.rfind(|step| *step < level).unwrap_or(level),
    }
}

fn speaker(volume: Volume) -> String {
    let (centre, middle) = WAVE_CENTRE;
    let waves: String = match volume.muted {
        true => r#"<path d="M8.8 8.8 37.2 37.2"/>"#.to_owned(),
        false => WAVE_RADII
            .iter()
            .take((volume.level * WAVE_RADII.len() as f32).ceil() as usize)
            .map(|radius| {
                let x = centre + radius * WAVE_COS;
                let (top, bottom) = (middle - radius * WAVE_SIN, middle + radius * WAVE_SIN);
                format!(
                    r#"<path d="M{x:.2} {top:.2}A{radius} {radius} 0 0 1 {x:.2} {bottom:.2}"/>"#
                )
            })
            .collect(),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 46 46"><path fill="currentColor" d="M11.7 17.65H15.45L21.53 12.04A1.3 1.3 0 0 1 22.41 11.7H22.8A1.3 1.3 0 0 1 24.1 13V32.6A1.3 1.3 0 0 1 22.8 33.9H22.41A1.3 1.3 0 0 1 21.53 33.56L15.45 27.95H11.7A2.7 2.7 0 0 1 9 25.25V20.35A2.7 2.7 0 0 1 11.7 17.65Z"/><g fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round">{waves}</g></svg>"#
    )
}

fn ink() -> Rgba {
    match resolved().scheme.is_dark() {
        true => INDICATOR_INK_DARK,
        false => Palette::current().label,
    }
}

impl Indicator {
    fn symbol(self) -> Image {
        let (image, size) = match self {
            Indicator::Display(_) => (Image::data(SUN), INDICATOR_SUN),
            Indicator::Keyboard(_) => (Image::data(KEYBOARD), INDICATOR_SYMBOL),
            Indicator::Volume(volume) => (Image::data(speaker(volume)), INDICATOR_SYMBOL),
            Indicator::DoNotDisturb(_) => (Image::data(MOON), INDICATOR_SYMBOL),
        };
        image
            .rendering_mode(TemplateRenderingMode::Template)
            .size(size)
            .color(ink())
    }

    fn reading(self) -> Element {
        let ink = ink();
        let (label, level) = match self {
            Indicator::Display(level) => (tr!("display"), level),
            Indicator::Keyboard(level) => (tr!("keyboard-brightness"), level),
            Indicator::Volume(Volume { muted: true, .. }) => (tr!("sound"), 0.0),
            Indicator::Volume(volume) => (tr!("sound"), volume.level),
            Indicator::DoNotDisturb(on) => {
                let state = match on {
                    true => tr!("indicator-do-not-disturb-on"),
                    false => tr!("indicator-do-not-disturb-off"),
                };
                return text(state, HEADLINE, ink)
                    .text_overflow(TextOverflow::Ellipsis)
                    .into_element();
            }
        };
        let lit = (level * STEPS as f32).round() as u32;
        let unlit = Rgba {
            a: ink.a * INDICATOR_UNLIT,
            ..ink
        };
        rect()
            .a11y_role(AccessibilityRole::ProgressIndicator)
            .a11y_alt(label)
            .a11y_builder(move |node| node.set_numeric_value(f64::from(level)))
            .width(Size::fill())
            .height(Size::px(INDICATOR_BAR))
            .corner_radius(INDICATOR_BAR / 2.0)
            .overflow(Overflow::Clip)
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .spacing(INDICATOR_SEGMENT_GAP)
            .children((0..STEPS).map(|segment| {
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .background(color(if segment < lit { ink } else { unlit }))
                    .into_element()
            }))
            .into_element()
    }
}

struct MediaKeys {
    strip: StripHandle,
}

impl App for MediaKeys {
    fn render(&self) -> impl IntoElement {
        let mut indicator = use_state(|| None::<Indicator>);
        let mut shown = use_state(|| false);
        use_hook(|| {
            let (keys, pressed) = channel();
            let (indicators, mut changed) = unbounded();
            let followed = keys.clone();
            std::thread::spawn(move || {
                mpris::watch_with(move |shown| {
                    let player = match shown {
                        Feed::Ready(playing) => Some(playing.player),
                        _ => None,
                    };
                    followed.send(Key::Followed(player)).is_ok()
                })
            });
            std::thread::spawn(move || {
                if let Err(error) = async_io::block_on(serve(keys)) {
                    eprintln!("The media keys do nothing: {error}");
                }
            });
            std::thread::spawn(move || act(pressed, indicators));
            spawn(async move {
                let mut next = changed.next().await;
                while next.is_some() {
                    indicator.set(next);
                    shown.set(true);
                    let stay = async_io::Timer::after(STAY);
                    let pressed_again = match select(changed.next(), stay).await {
                        Either::Left((again, _)) => Some(again),
                        Either::Right(_) => None,
                    };
                    next = match pressed_again {
                        Some(again) => again,
                        None => {
                            shown.set(false);
                            changed.next().await
                        }
                    };
                }
            });
        });
        let opacity = use_animated_opacity(
            f32::from(u8::from(*shown.read())),
            Animation::Ease {
                duration_ms: NOTIFICATION_SLIDE_OUT_MS,
            },
        );
        let glass = Canvas::new(u64::from(opacity.to_bits()), {
            let strip = self.strip.clone();
            move |_| {
                let pill = [SHADOW_ROOM, TOP, INDICATOR_WIDTH, INDICATOR_HEIGHT];
                let plate = (opacity > 0.0).then_some(pill.map(|edge| edge as i32));
                strip.plate(INDICATOR_RADIUS as u32, plate.as_slice(), opacity);
            }
        });
        let pill = indicator.read().filter(|_| opacity > 0.0).map(|indicator| {
            edge(rect(), resolved().scheme.is_dark())
                .opacity(opacity)
                .position(Position::new_absolute().left(SHADOW_ROOM).top(TOP))
                .width(Size::px(INDICATOR_WIDTH))
                .height(Size::px(INDICATOR_HEIGHT))
                .corner_radius(continuous_corner(INDICATOR_RADIUS))
                .background(color(veil()))
                .padding(Gaps::new(
                    0.0,
                    INDICATOR_PADDING_END,
                    0.0,
                    INDICATOR_PADDING_START,
                ))
                .spacing(INDICATOR_GAP)
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .width(Size::px(INDICATOR_SYMBOL))
                        .height(Size::px(INDICATOR_SYMBOL))
                        .center()
                        .child(indicator.symbol()),
                )
                .child(rect().width(Size::flex(1.0)).child(indicator.reading()))
        });
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(glass)
            .maybe_child(pill)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speaker_draws_one_wave_per_third_of_the_volume_and_only_a_slash_when_muted() {
        let paths = |level, muted| {
            let volume = Volume {
                level,
                muted,
                playing: false,
            };
            speaker(volume).matches("<path d=").count()
        };
        assert_eq!(paths(0.0, false), 0);
        assert_eq!(paths(0.0625, false), 1);
        assert_eq!(paths(0.375, false), 2);
        assert_eq!(paths(0.6875, false), 3);
        assert_eq!(paths(1.0, false), 3);
        assert_eq!(paths(1.0, true), 1);
    }

    #[test]
    fn a_press_moves_to_the_next_of_sixteen_steps_from_any_level_and_stops_at_the_ends() {
        assert_eq!(next_level(512, 1024, true, 0), 576);
        assert_eq!(next_level(512, 1024, false, 0), 448);
        assert_eq!(next_level(530, 1024, true, 0), 576);
        assert_eq!(next_level(530, 1024, false, 0), 512);
        assert_eq!(next_level(1024, 1024, true, 0), 1024);
        assert_eq!(next_level(1500, 1024, true, 0), 1024);
        assert_eq!(next_level(1500, 1024, false, 0), 1024);
        assert_eq!(next_level(0, 1024, false, 0), 0);
    }

    #[test]
    fn sixteen_presses_cross_a_light_whose_range_is_not_a_multiple_of_sixteen() {
        for max in [17, 100, 255, 1388, 96_000] {
            let crossed = |from, up| (0..16).fold(from, |level, _| next_level(level, max, up, 0));
            assert_eq!(crossed(0, true), max);
            assert_eq!(crossed(max, false), 0);
        }
    }

    #[test]
    fn a_light_with_fewer_than_sixteen_levels_moves_one_level_per_press() {
        assert_eq!(next_level(0, 3, true, 0), 1);
        assert_eq!(next_level(2, 3, true, 0), 3);
        assert_eq!(next_level(1, 3, false, 0), 0);
    }

    #[test]
    fn the_display_keeps_its_lowest_step_lit_and_a_dimmer_one_is_not_raised_by_the_down_key() {
        assert_eq!(next_level(12, 100, false, 1), 6);
        assert_eq!(next_level(6, 100, false, 1), 6);
        assert_eq!(next_level(2, 100, false, 1), 2);
        assert_eq!(next_level(1, 1, false, 1), 1);
        assert_eq!(next_level(0, 100, true, 1), 6);
    }
}
