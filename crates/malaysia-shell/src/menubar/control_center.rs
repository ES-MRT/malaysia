use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use bk::level::LevelSlider;
use bk::style::text;
use bk::styles::{LevelSliderStyle, ShapeStyle, StateValue};
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use ctdesign::{
    BODY, CAPTION, CONTROL_CENTER_CIRCLE, CONTROL_CENTER_GAP, CONTROL_CENTER_LABEL_GAP,
    CONTROL_CENTER_MODULE, CONTROL_CENTER_MODULE_DARK, CONTROL_CENTER_MODULE_LIGHT,
    CONTROL_CENTER_OFF_DARK, CONTROL_CENTER_OFF_LIGHT, CONTROL_CENTER_PADDING,
    CONTROL_CENTER_SCREEN_MARGIN, CONTROL_CENTER_SLIDER_RADIUS, CONTROL_CENTER_TINT_DARK,
    CONTROL_CENTER_TINT_LIGHT, CONTROL_CENTER_TOP_GAP, CORNER_CONTROL_CENTER, HEADLINE,
    MENUBAR_MENU_GAP, MENUBAR_TITLE_OPEN_OUTSET_X, Rgba, SLIDER, TITLE_3,
};
use cursetools::bluez::{self, Bluetooth};
use cursetools::bus::{Feed, Live, report, run, system};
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
const GRID_ROWS: f32 = 3.0;
const BACKLIGHT: &str = "/sys/class/backlight";
const LEDS: &str = "/sys/class/leds";
const KEYBOARD_LED: &str = "kbd_backlight";
const SUN: &[u8] = include_bytes!("symbols/sun.svg");

#[derive(Clone, PartialEq)]
pub(super) struct Backlight {
    subsystem: &'static str,
    name: String,
    max: u32,
    level: u32,
}

pub(super) fn backlight() -> Option<Backlight> {
    device(BACKLIGHT, "backlight", "")
}

pub(super) fn keyboard_backlight() -> Option<Backlight> {
    device(LEDS, "leds", KEYBOARD_LED)
}

fn device(class: &str, subsystem: &'static str, named: &str) -> Option<Backlight> {
    let device = std::fs::read_dir(class)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().contains(named))
        })?;
    let read = |file: &str| -> Option<u32> {
        std::fs::read_to_string(device.join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    Some(Backlight {
        subsystem,
        name: device.file_name()?.to_string_lossy().into_owned(),
        max: read("max_brightness").filter(|max| *max > 0)?,
        level: read("brightness")?,
    })
}

fn set_brightness(subsystem: &'static str, name: String, level: u32) {
    type Wanted = (&'static str, String, u32);
    static LEVELS: OnceLock<Sender<Wanted>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let (levels, wanted) = channel::<Wanted>();
        std::thread::spawn(move || {
            while let Ok(first) = wanted.recv() {
                let mut latest = vec![first];
                while let Ok(newer) = wanted.try_recv() {
                    latest.retain(|(subsystem, name, _)| (*subsystem, name) != (newer.0, &newer.1));
                    latest.push(newer);
                }
                for (subsystem, name, level) in latest {
                    let set = system().and_then(|bus| {
                        bus.call_method(
                            Some("org.freedesktop.login1"),
                            "/org/freedesktop/login1/session/auto",
                            Some("org.freedesktop.login1.Session"),
                            "SetBrightness",
                            &(subsystem, name.as_str(), level),
                        )
                        .map(drop)
                    });
                    if let Err(error) = set {
                        eprintln!("the brightness was not changed: {error}");
                    }
                }
            }
        });
        levels
    });
    let _ = levels.send((subsystem, name, level));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Feeds {
    pub(super) nm: Live<Nm>,
    pub(super) bluetooth: Live<Bluetooth>,
    pub(super) playing: Live<Playing>,
    pub(super) volume: Live<Volume>,
}

fn span(cells: f32) -> f32 {
    cells * CONTROL_CENTER_MODULE + (cells - 1.0) * CONTROL_CENTER_GAP
}

fn panel_width() -> f32 {
    span(COLUMNS) + 2.0 * CONTROL_CENTER_PADDING
}

pub(super) fn panel_size(feeds: Feeds, backlight: bool) -> (f32, f32) {
    let sound = matches!(&*feeds.volume.feed.peek(), Feed::Ready(_));
    let sliders = f32::from(u8::from(backlight) + u8::from(sound));
    (
        panel_width(),
        span(GRID_ROWS + sliders) + 2.0 * CONTROL_CENTER_PADDING,
    )
}

pub(super) fn anchored(item: Area, bar_width: f32) -> Area {
    let mut area = item;
    area.origin.x =
        bar_width - CONTROL_CENTER_SCREEN_MARGIN - panel_width() + MENUBAR_TITLE_OPEN_OUTSET_X;
    area.size.height += CONTROL_CENTER_TOP_GAP - MENUBAR_MENU_GAP;
    area
}

fn scheme(light: Rgba, dark: Rgba) -> Rgba {
    resolved().scheme.pick([light, dark, dark])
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
        let toggles = rect()
            .width(Size::px(span(2.0)))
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
            .corner_radius(CORNER_CONTROL_CENTER.fitted)
            .background(color(scheme(
                CONTROL_CENTER_TINT_LIGHT,
                CONTROL_CENTER_TINT_DARK,
            )))
            .on_global_key_down(closes_on_escape)
            .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
            .spacing(CONTROL_CENTER_GAP)
            .child(top)
            .child(AppearanceTile)
            .maybe_child(self.backlight.clone().map(|backlight| DisplaySlider {
                title: tr!("display"),
                backlight,
            }))
            .maybe_child(match &*feeds.volume.feed.read() {
                Feed::Ready(volume) => Some(SoundSlider { volume: *volume }),
                _ => None,
            })
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Module {
    Display(Backlight),
    Keyboard(Backlight),
    Sound(Live<Volume>),
}

pub(super) fn module_panel_size() -> (f32, f32) {
    (
        panel_width(),
        CONTROL_CENTER_MODULE + 2.0 * CONTROL_CENTER_PADDING,
    )
}

pub(super) struct ModulePanel {
    pub(super) area: Area,
    pub(super) module: Module,
}

impl App for ModulePanel {
    fn render(&self) -> impl IntoElement {
        use_fitted(self.area, module_panel_size());
        let slider = match &self.module {
            Module::Display(backlight) => Some(
                DisplaySlider {
                    title: tr!("display"),
                    backlight: backlight.clone(),
                }
                .into_element(),
            ),
            Module::Keyboard(backlight) => Some(
                DisplaySlider {
                    title: tr!("keyboard-brightness"),
                    backlight: backlight.clone(),
                }
                .into_element(),
            ),
            Module::Sound(volume) => match &*volume.feed.read() {
                Feed::Ready(volume) => Some(SoundSlider { volume: *volume }.into_element()),
                _ => None,
            },
        };
        rect()
            .expanded()
            .corner_radius(CORNER_CONTROL_CENTER.fitted)
            .background(color(scheme(
                CONTROL_CENTER_TINT_LIGHT,
                CONTROL_CENTER_TINT_DARK,
            )))
            .on_global_key_down(closes_on_escape)
            .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
            .maybe_child(slider)
    }
}

fn module(width: f32, height: f32) -> Rect {
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(CONTROL_CENTER_MODULE / 2.0)
        .background(color(scheme(
            CONTROL_CENTER_MODULE_LIGHT,
            CONTROL_CENTER_MODULE_DARK,
        )))
}

fn circle(glyph: Glyph, lit: bool, accented: bool, side: f32) -> Rect {
    let shell = resolved().shell;
    let menu = over_glass(resolved().menu);
    let dark = resolved().scheme.is_dark();
    let (fill, ink) = match (lit, dark) {
        (false, _) => (
            scheme(CONTROL_CENTER_OFF_LIGHT, CONTROL_CENTER_OFF_DARK),
            menu.fg,
        ),
        (true, false) => (shell.tile_active, shell.tile_text_active),
        (true, true) if accented => (menu.fg, shell.tile_active),
        (true, true) => (menu.fg, CONTROL_CENTER_MODULE_DARK),
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .background(color(fill))
        .center()
        .child(glyph.image(ink, TITLE_3))
}

fn toggle_tile(
    glyph: Glyph,
    lit: bool,
    title: &str,
    detail: String,
    press: Option<Box<dyn Fn()>>,
) -> Element {
    let menu = over_glass(resolved().menu);
    let tile = module(span(2.0), CONTROL_CENTER_MODULE)
        .a11y_role(AccessibilityRole::Switch)
        .a11y_alt(title.to_owned())
        .padding(Gaps::new_all(
            (CONTROL_CENTER_MODULE - CONTROL_CENTER_CIRCLE) / 2.0,
        ))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(CONTROL_CENTER_LABEL_GAP)
        .child(circle(glyph, lit, true, CONTROL_CENTER_CIRCLE))
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(text(title.to_owned(), HEADLINE, menu.fg))
                .child(text(detail, CAPTION, menu.shortcut_color)),
        );
    match press {
        Some(press) => tile.on_press(move |_| press()).into_element(),
        None => tile.into_element(),
    }
}

#[derive(PartialEq)]
struct WifiTile {
    nm: Live<Nm>,
}

impl Component for WifiTile {
    fn render(&self) -> impl IntoElement {
        let glyph = Glyph::Symbol(Symbol::Wifi);
        let nm = match self.nm.feed.read().clone() {
            Feed::Ready(nm) if nm.wifi.is_some() => nm,
            _ => return toggle_tile(glyph, false, tr!("wifi"), tr!("off").to_owned(), None),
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
            glyph,
            on,
            tr!("wifi"),
            detail,
            Some(Box::new(move || {
                run(
                    move |bus| nm::set_wifi_enabled(bus, !on),
                    report("Wi-Fi power"),
                )
            })),
        )
    }
}

#[derive(PartialEq)]
struct BluetoothTile {
    bluetooth: Live<Bluetooth>,
}

impl Component for BluetoothTile {
    fn render(&self) -> impl IntoElement {
        let glyph = Glyph::Symbol(Symbol::Bluetooth);
        let ready = match self.bluetooth.feed.read().clone() {
            Feed::Ready(bluetooth) => bluetooth
                .adapter
                .map(|path| (path.to_string(), bluetooth.powered)),
            _ => None,
        };
        let Some((adapter, on)) = ready else {
            return toggle_tile(glyph, false, tr!("bluetooth"), tr!("off").to_owned(), None);
        };
        let detail = match on {
            true => tr!("on"),
            false => tr!("off"),
        };
        toggle_tile(
            glyph,
            on,
            tr!("bluetooth"),
            detail.to_owned(),
            Some(Box::new(move || {
                let adapter = adapter.clone();
                run(
                    move |bus| bluez::power(bus, &adapter, !on),
                    report("Bluetooth power"),
                )
            })),
        )
    }
}

#[derive(PartialEq)]
struct PlayingTile {
    playing: Live<Playing>,
}

impl Component for PlayingTile {
    fn render(&self) -> impl IntoElement {
        let menu = over_glass(resolved().menu);
        let tile = module(span(2.0), span(2.0))
            .content(Content::flex())
            .padding(Gaps::new_all(
                CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
            ));
        match self.playing.feed.read().clone() {
            Feed::Ready(playing) => tile
                .child(artwork(&playing, CONTROL_CENTER_CIRCLE))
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
        circle(
            Glyph::Symbol(Symbol::CircleHalf),
            dark,
            false,
            CONTROL_CENTER_MODULE,
        )
        .a11y_role(AccessibilityRole::Switch)
        .a11y_alt(tr!("dark-mode"))
        .on_press(move |_| {
            let scheme = if dark { "light" } else { "dark" };
            let stored = malaysia_config::store("appearance", "automatic_scheme", false)
                .and_then(|_| malaysia_config::store("appearance", "color_scheme", scheme));
            if let Err(error) = stored {
                eprintln!("the appearance was not saved: {error}");
            }
        })
    }
}

fn slider_module(
    title: &'static str,
    value: State<f32>,
    leading: Element,
    trailing: Element,
) -> Element {
    let menu = over_glass(resolved().menu);
    let fill = menu.fg;
    let slider = LevelSlider::new(title, value).style(move |style| LevelSliderStyle {
        height: SLIDER.mini.track,
        track_height: SLIDER.mini.track,
        knob_size: None,
        fill: StateValue::new(ShapeStyle::Color(fill)),
        ..style
    });
    module(span(COLUMNS), CONTROL_CENTER_MODULE)
        .content(Content::flex())
        .corner_radius(CONTROL_CENTER_SLIDER_RADIUS)
        .padding(Gaps::new_symmetric(
            CONTROL_CENTER_PADDING,
            2.0 * CONTROL_CENTER_PADDING,
        ))
        .child(text(title, HEADLINE, menu.fg))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(CONTROL_CENTER_LABEL_GAP)
                .child(leading)
                .child(rect().width(Size::flex(1.0)).child(slider))
                .child(trailing),
        )
        .into_element()
}

#[derive(PartialEq)]
struct DisplaySlider {
    title: &'static str,
    backlight: Backlight,
}

impl Component for DisplaySlider {
    fn render(&self) -> impl IntoElement {
        let Backlight {
            subsystem,
            name,
            max,
            level,
        } = self.backlight.clone();
        let value = use_mirror(
            level as f32 / max as f32,
            Callback::new(move |wanted: f32| {
                set_brightness(
                    subsystem,
                    name.clone(),
                    (wanted * max as f32).round() as u32,
                )
            }),
        );
        let ink = over_glass(resolved().menu).shortcut_color;
        slider_module(
            self.title,
            value,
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
        let ink = over_glass(resolved().menu).fg;
        let speaker = match self.volume.muted {
            true => Symbol::SpeakerSlash,
            false => Symbol::SpeakerWave,
        };
        slider_module(
            tr!("sound"),
            value,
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
