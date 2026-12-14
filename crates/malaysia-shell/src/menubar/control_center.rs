use bk::controls::Slider;
use bk::style::text;
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use ctdesign::{
    BODY, CAPTION, CONTROL_CENTER_GAP, CONTROL_CENTER_MODULE, CONTROL_CENTER_PADDING,
    CONTROL_CENTER_SLIDER, HEADLINE, TITLE_3,
};
use cursetools::bluez::{self, Bluetooth};
use cursetools::bus::{Feed, Live, report, run};
use cursetools::nm::{self, Link, Nm};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Size};

use super::mpris::Playing;
use super::now_playing::{artwork, transport};
use super::sound::{self, Volume};
use super::status::{Glyph, closes_on_escape, use_fitted};
use super::status_menu::use_mirror;
use crate::localize::tr;

const COLUMNS: f32 = 4.0;
const BACKLIGHT: &str = "/sys/class/backlight";
const SUN: &[u8] = include_bytes!("symbols/sun.svg");

#[derive(Clone, PartialEq)]
pub(super) struct Backlight {
    name: String,
    max: u32,
    level: u32,
}

pub(super) fn backlight() -> Option<Backlight> {
    let device = std::fs::read_dir(BACKLIGHT).ok()?.flatten().next()?.path();
    let read = |file: &str| -> Option<u32> {
        std::fs::read_to_string(device.join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    Some(Backlight {
        name: device.file_name()?.to_string_lossy().into_owned(),
        max: read("max_brightness").filter(|max| *max > 0)?,
        level: read("brightness")?,
    })
}

fn set_brightness(name: String, level: u32) {
    std::thread::spawn(move || {
        let set = zbus::blocking::Connection::system().and_then(|bus| {
            bus.call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1/session/auto",
                Some("org.freedesktop.login1.Session"),
                "SetBrightness",
                &("backlight", name.as_str(), level),
            )
            .map(drop)
        });
        if let Err(error) = set {
            eprintln!("the brightness was not changed: {error}");
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Feeds {
    pub(super) nm: Live<Nm>,
    pub(super) bluetooth: Live<Bluetooth>,
    pub(super) playing: Live<Playing>,
    pub(super) volume: Live<Volume>,
}

fn width() -> f32 {
    COLUMNS * CONTROL_CENTER_MODULE + (COLUMNS - 1.0) * CONTROL_CENTER_GAP
}

pub(super) fn panel_size(feeds: Feeds, backlight: bool) -> (f32, f32) {
    let sound = matches!(&*feeds.volume.feed.peek(), Feed::Ready(_));
    let sliders = f32::from(u8::from(backlight) + u8::from(sound));
    let grid = 3.0 * CONTROL_CENTER_MODULE + 2.0 * CONTROL_CENTER_GAP;
    let slides = sliders * (CONTROL_CENTER_SLIDER + CONTROL_CENTER_GAP);
    (
        width() + 2.0 * CONTROL_CENTER_PADDING,
        grid + slides + 2.0 * CONTROL_CENTER_PADDING,
    )
}

pub(super) struct ControlCenter {
    pub(super) area: Area,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
}

impl App for ControlCenter {
    fn render(&self) -> impl IntoElement {
        let feeds = self.feeds;
        let _ = feeds.volume.feed.read();
        use_fitted(self.area, panel_size(feeds, self.backlight.is_some()));
        let pair = CONTROL_CENTER_MODULE * 2.0 + CONTROL_CENTER_GAP;
        let toggles = rect()
            .width(Size::px(pair))
            .spacing(CONTROL_CENTER_GAP)
            .child(WifiTile { nm: feeds.nm })
            .child(BluetoothTile {
                bluetooth: feeds.bluetooth,
            });
        let top = rect()
            .direction(Direction::Horizontal)
            .spacing(CONTROL_CENTER_GAP)
            .child(toggles)
            .child(PlayingTile {
                playing: feeds.playing,
            });
        rect()
            .expanded()
            .on_global_key_down(closes_on_escape)
            .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
            .spacing(CONTROL_CENTER_GAP)
            .child(top)
            .child(AppearanceTile)
            .maybe_child(
                self.backlight
                    .clone()
                    .map(|backlight| DisplaySlider { backlight }),
            )
            .maybe_child(match &*feeds.volume.feed.read() {
                Feed::Ready(volume) => Some(SoundSlider { volume: *volume }),
                _ => None,
            })
    }
}

fn module(width: f32, height: f32) -> Rect {
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(CONTROL_CENTER_MODULE / 2.0)
        .background(color(resolved().shell.tile))
}

fn circle(glyph: Glyph, lit: bool) -> Element {
    let shell = resolved().shell;
    let side = CONTROL_CENTER_MODULE - 2.0 * CONTROL_CENTER_PADDING;
    let (fill, ink) = match lit {
        true => (shell.tile_active, shell.tile_text_active),
        false => (shell.tile, over_glass(resolved().menu).fg),
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .background(color(fill))
        .center()
        .child(glyph.image(ink, TITLE_3))
        .into_element()
}

fn toggle_tile(
    glyph: Glyph,
    lit: bool,
    title: &str,
    detail: String,
    press: impl Fn() + 'static,
) -> Element {
    let menu = over_glass(resolved().menu);
    module(
        CONTROL_CENTER_MODULE * 2.0 + CONTROL_CENTER_GAP,
        CONTROL_CENTER_MODULE,
    )
    .a11y_role(AccessibilityRole::Switch)
    .a11y_alt(title.to_owned())
    .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
    .direction(Direction::Horizontal)
    .content(Content::flex())
    .cross_align(Alignment::Center)
    .spacing(CONTROL_CENTER_PADDING)
    .on_press(move |_| press())
    .child(circle(glyph, lit))
    .child(
        rect()
            .width(Size::flex(1.0))
            .child(text(title.to_owned(), HEADLINE, menu.fg))
            .child(text(detail, CAPTION, menu.shortcut_color)),
    )
    .into_element()
}

#[derive(PartialEq)]
struct WifiTile {
    nm: Live<Nm>,
}

impl Component for WifiTile {
    fn render(&self) -> impl IntoElement {
        let Feed::Ready(nm) = self.nm.feed.read().clone() else {
            return rect().into_element();
        };
        let detail = match (&nm.current, nm.wifi_enabled) {
            (_, false) => tr!("off").to_owned(),
            (Some(current), true) if current.link == Link::Connected => {
                current.network.name.clone()
            }
            _ => tr!("not-connected").to_owned(),
        };
        let on = nm.wifi_enabled;
        toggle_tile(
            Glyph::Symbol(Symbol::Wifi),
            on,
            tr!("wifi"),
            detail,
            move || {
                run(
                    move |bus| nm::set_wifi_enabled(bus, !on),
                    report("Wi-Fi power"),
                )
            },
        )
    }
}

#[derive(PartialEq)]
struct BluetoothTile {
    bluetooth: Live<Bluetooth>,
}

impl Component for BluetoothTile {
    fn render(&self) -> impl IntoElement {
        let Feed::Ready(bluetooth) = self.bluetooth.feed.read().clone() else {
            return rect().into_element();
        };
        let Some(adapter) = bluetooth.adapter.map(|path| path.to_string()) else {
            return rect().into_element();
        };
        let on = bluetooth.powered;
        let detail = match on {
            true => tr!("on"),
            false => tr!("off"),
        };
        toggle_tile(
            Glyph::Symbol(Symbol::Bluetooth),
            on,
            tr!("bluetooth"),
            detail.to_owned(),
            move || {
                let adapter = adapter.clone();
                run(
                    move |bus| bluez::power(bus, &adapter, !on),
                    report("Bluetooth power"),
                )
            },
        )
    }
}

#[derive(PartialEq)]
struct PlayingTile {
    playing: Live<Playing>,
}

impl Component for PlayingTile {
    fn render(&self) -> impl IntoElement {
        let side = CONTROL_CENTER_MODULE * 2.0 + CONTROL_CENTER_GAP;
        let menu = over_glass(resolved().menu);
        let tile = module(side, side)
            .content(Content::flex())
            .corner_radius(CONTROL_CENTER_MODULE / 2.0 - CONTROL_CENTER_GAP / 2.0)
            .padding(Gaps::new_all(
                CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
            ));
        match self.playing.feed.read().clone() {
            Feed::Ready(playing) => tile
                .child(artwork(
                    &playing,
                    CONTROL_CENTER_MODULE - 2.0 * CONTROL_CENTER_PADDING,
                ))
                .child(rect().height(Size::flex(1.0)))
                .child(text(playing.title.clone(), HEADLINE, menu.fg))
                .child(text(playing.subtitle.clone(), CAPTION, menu.shortcut_color))
                .child(rect().height(Size::flex(1.0)))
                .child(transport(&playing, BODY))
                .into_element(),
            _ => tile
                .center()
                .child(text(tr!("not-playing"), CAPTION, menu.shortcut_color))
                .into_element(),
        }
    }
}

#[derive(PartialEq)]
struct AppearanceTile;

impl Component for AppearanceTile {
    fn render(&self) -> impl IntoElement {
        let dark = resolved().scheme.is_dark();
        module(CONTROL_CENTER_MODULE, CONTROL_CENTER_MODULE)
            .a11y_role(AccessibilityRole::Switch)
            .a11y_alt(tr!("dark-mode"))
            .center()
            .on_press(move |_| {
                let scheme = if dark { "light" } else { "dark" };
                let stored = malaysia_config::store("appearance", "automatic_scheme", false)
                    .and_then(|_| malaysia_config::store("appearance", "color_scheme", scheme));
                if let Err(error) = stored {
                    eprintln!("the appearance was not saved: {error}");
                }
            })
            .child(circle(Glyph::Symbol(Symbol::CircleHalf), dark))
    }
}

fn slider_module(
    title: &'static str,
    slider: Element,
    leading: Element,
    trailing: Element,
) -> Element {
    let menu = over_glass(resolved().menu);
    module(width(), CONTROL_CENTER_SLIDER)
        .content(Content::flex())
        .corner_radius(CONTROL_CENTER_SLIDER / 2.0 - CONTROL_CENTER_GAP / 2.0)
        .padding(Gaps::new_symmetric(
            CONTROL_CENTER_GAP / 2.0,
            CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
        ))
        .child(text(title, HEADLINE, menu.fg))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(CONTROL_CENTER_PADDING)
                .child(leading)
                .child(rect().width(Size::flex(1.0)).child(slider))
                .child(trailing),
        )
        .into_element()
}

#[derive(PartialEq)]
struct DisplaySlider {
    backlight: Backlight,
}

impl Component for DisplaySlider {
    fn render(&self) -> impl IntoElement {
        let Backlight { name, max, level } = self.backlight.clone();
        let value = use_mirror(
            level as f32 / max as f32,
            Callback::new(move |wanted: f32| {
                set_brightness(name.clone(), (wanted * max as f32).round() as u32)
            }),
        );
        let ink = over_glass(resolved().menu).shortcut_color;
        slider_module(
            tr!("display"),
            Slider::new(tr!("display"), value)
                .continuous(false)
                .into_element(),
            Glyph::Svg(SUN).image(ink, CAPTION).into(),
            Glyph::Svg(SUN).image(ink, TITLE_3).into(),
        )
    }
}

#[derive(PartialEq)]
struct SoundSlider {
    volume: Volume,
}

impl Component for SoundSlider {
    fn render(&self) -> impl IntoElement {
        let value = use_mirror(self.volume.level, Callback::new(sound::set_level));
        let ink = over_glass(resolved().menu).shortcut_color;
        let speaker = match self.volume.muted {
            true => Symbol::SpeakerSlash,
            false => Symbol::SpeakerWave,
        };
        slider_module(
            tr!("sound"),
            Slider::new(tr!("sound"), value)
                .continuous(false)
                .into_element(),
            rect()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("mute"))
                .on_press(|_| sound::toggle_mute())
                .child(Glyph::Symbol(speaker).image(ink, CAPTION))
                .into_element(),
            Glyph::Symbol(Symbol::SpeakerWave)
                .image(ink, TITLE_3)
                .into(),
        )
    }
}
