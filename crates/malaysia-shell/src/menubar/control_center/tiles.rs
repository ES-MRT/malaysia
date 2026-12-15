use bk::style::text;
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use ctdesign::{
    BODY, CAPTION, CONTROL_CENTER_CIRCLE, CONTROL_CENTER_DISABLED_OPACITY, CONTROL_CENTER_GAP,
    CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_MODULE, CONTROL_CENTER_MODULE_DARK,
    CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_OFF_DARK, CONTROL_CENTER_OFF_LIGHT,
    CONTROL_CENTER_PADDING, HEADLINE, TITLE_3,
};
use cursetools::bluez;
use cursetools::bus::{Feed, report, run};
use cursetools::nm::{self, Link};
use freya_core::prelude::*;
use malaysia_config::{Dock, ModuleSize};
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use super::super::now_playing::{artwork, transport};
use super::catalog::Control;
use super::{Backlight, DisplaySlider, Feeds, SUN, SoundSlider, scheme};
use crate::localize::tr;

pub(super) struct Look {
    pub(super) glyph: Glyph,
    pub(super) value: Option<String>,
    pub(super) lit: bool,
    pub(super) enabled: bool,
    pub(super) press: Option<Callback<(), ()>>,
    pub(super) expand: Option<Callback<(), ()>>,
}

use super::super::status::Glyph;

impl Look {
    fn off(glyph: Glyph) -> Look {
        Look {
            glyph,
            value: None,
            lit: false,
            enabled: false,
            press: None,
            expand: None,
        }
    }

    fn toggle(glyph: Glyph, lit: bool, value: Option<String>, press: impl Fn() + 'static) -> Look {
        Look {
            glyph,
            value,
            lit,
            enabled: true,
            press: Some(Callback::new(move |_| press())),
            expand: None,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Tile {
    pub(super) control: Control,
    pub(super) size: ModuleSize,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
    pub(super) expand: Option<Callback<(), ()>>,
}

impl Component for Tile {
    fn render(&self) -> impl IntoElement {
        let feeds = self.feeds;
        match (self.control, self.size) {
            (Control::NowPlaying, size) => match self.expand.clone() {
                Some(expand) => rect()
                    .expanded()
                    .on_press(move |_| expand.call(()))
                    .child(playing(feeds, size))
                    .into_element(),
                None => playing(feeds, size),
            },
            (Control::Display, ModuleSize::Wide) => match self.backlight.clone() {
                Some(backlight) => DisplaySlider {
                    title: tr!("display"),
                    backlight,
                }
                .into_element(),
                None => module(self.control, self.size, Look::off(Glyph::Svg(SUN))),
            },
            (Control::Sound, ModuleSize::Wide) => match &*feeds.volume.feed.read() {
                Feed::Ready(volume) => SoundSlider { volume: *volume }.into_element(),
                _ => module(
                    self.control,
                    self.size,
                    Look::off(Glyph::Symbol(Symbol::SpeakerWave)),
                ),
            },
            (control, size) => {
                let look = look(control, feeds, &self.backlight);
                let look = match self.expand.clone() {
                    Some(expand) if toggles_apart(control) => Look {
                        expand: Some(expand),
                        ..look
                    },
                    Some(expand) => Look {
                        press: Some(expand),
                        enabled: true,
                        ..look
                    },
                    None => look,
                };
                module(control, size, look)
            }
        }
    }
}

pub(super) fn look(control: Control, feeds: Feeds, backlight: &Option<Backlight>) -> Look {
    match control {
        Control::Wifi => wifi(feeds),
        Control::Bluetooth => bluetooth(feeds),
        Control::DarkMode => {
            let dark = resolved().scheme.is_dark();
            Look::toggle(Glyph::Symbol(Symbol::CircleHalf), dark, None, move || {
                let scheme = if dark { "light" } else { "dark" };
                let stored = malaysia_config::store("appearance", "automatic_scheme", false)
                    .and_then(|_| malaysia_config::store("appearance", "color_scheme", scheme));
                if let Err(error) = stored {
                    eprintln!("the appearance was not saved: {error}");
                }
            })
        }
        Control::DockHiding => {
            let hidden = Dock::load().autohide;
            Look::toggle(
                Glyph::Symbol(Symbol::MenubarDockRectangle),
                hidden,
                None,
                move || {
                    if let Err(error) = Dock::store("autohide", !hidden) {
                        eprintln!("the Dock hiding was not saved: {error}");
                    }
                },
            )
        }
        Control::Focus => match &*feeds.do_not_disturb.feed.read() {
            Feed::Ready(state) => {
                let on = state.0;
                Look::toggle(Glyph::Symbol(Symbol::Moon), on, None, move || {
                    super::super::do_not_disturb::set(!on)
                })
            }
            _ => Look::off(Glyph::Symbol(Symbol::Moon)),
        },
        Control::Display => match backlight {
            Some(backlight) => Look {
                value: Some(percent(backlight.level as f32 / backlight.max as f32)),
                ..Look::toggle(Glyph::Svg(SUN), false, None, || {})
            },
            None => Look::off(Glyph::Svg(SUN)),
        },
        Control::Sound => match &*feeds.volume.feed.read() {
            Feed::Ready(volume) => Look {
                value: Some(percent(volume.level)),
                ..Look::toggle(Glyph::Symbol(Symbol::SpeakerWave), false, None, || {})
            },
            _ => Look::off(Glyph::Symbol(Symbol::SpeakerWave)),
        },
        _ => Look::off(glyph(control)),
    }
}

pub(super) fn toggles_apart(control: Control) -> bool {
    matches!(control, Control::Wifi | Control::Bluetooth | Control::Focus)
}

fn percent(level: f32) -> String {
    format!("{}%", (level * 100.0).round())
}

fn glyph(control: Control) -> Glyph {
    Glyph::Symbol(match control {
        Control::OpenApp => Symbol::SquareGrid,
        Control::LockScreen => Symbol::LockFill,
        Control::FastUserSwitching => Symbol::PersonCropCircle,
        Control::Screenshot => Symbol::RectangleDashed,
        Control::ScreenRecording => Symbol::CircleFill,
        Control::Home => Symbol::House,
        Control::AirDrop => Symbol::PaperPlane,
        Control::ScreenMirroring => Symbol::RectangleOnRectangle,
        Control::Vpn => Symbol::Vpn,
        Control::StageManager => Symbol::SquaresBelowRectangle,
        Control::LowPowerMode | Control::Battery => Symbol::Battery,
        Control::QuickNote => Symbol::SquareAndPencil,
        Control::VoiceMemo => Symbol::Mic,
        Control::NightShift => Symbol::Moon,
        Control::KeyboardBrightness => Symbol::Keyboard,
        Control::Timer | Control::Stopwatch | Control::Alarm => Symbol::Clock,
        Control::MusicRecognition => Symbol::MusicNote,
        Control::Calculator => Symbol::SquareGrid3x3,
        Control::Camera => Symbol::Camera,
        Control::AccessibilityShortcuts | Control::Hearing => Symbol::Accessibility,
        Control::TextSize => Symbol::TextFormatSize,
        Control::VoiceControl => Symbol::Mic,
        _ => Symbol::Circle,
    })
}

fn wifi(feeds: Feeds) -> Look {
    let glyph = Glyph::Symbol(Symbol::Wifi);
    let nm = match feeds.nm.feed.read().clone() {
        Feed::Ready(nm) if nm.wifi.is_some() => nm,
        _ => return Look::off(glyph),
    };
    let value = match (&nm.current, nm.wifi_enabled) {
        (_, false) => tr!("off").to_owned(),
        (Some(current), true) if current.link == Link::Connected => current.network.name.clone(),
        _ => tr!("not-connected").to_owned(),
    };
    let on = nm.wifi_enabled;
    Look::toggle(glyph, on, Some(value), move || {
        run(
            move |bus| nm::set_wifi_enabled(bus, !on),
            report("Wi-Fi power"),
        )
    })
}

fn bluetooth(feeds: Feeds) -> Look {
    let glyph = Glyph::Symbol(Symbol::Bluetooth);
    let ready = match feeds.bluetooth.feed.read().clone() {
        Feed::Ready(bluetooth) => bluetooth
            .adapter
            .map(|path| (path.to_string(), bluetooth.powered)),
        _ => None,
    };
    let Some((adapter, on)) = ready else {
        return Look::off(glyph);
    };
    let value = match on {
        true => tr!("on"),
        false => tr!("off"),
    };
    Look::toggle(glyph, on, Some(value.to_owned()), move || {
        let adapter = adapter.clone();
        run(
            move |bus| bluez::power(bus, &adapter, !on),
            report("Bluetooth power"),
        )
    })
}

fn tile_fill() -> Rect {
    rect().background(color(scheme(
        CONTROL_CENTER_MODULE_LIGHT,
        CONTROL_CENTER_MODULE_DARK,
    )))
}

pub(super) fn circle(glyph: &Glyph, lit: bool, accented: bool, side: f32) -> Rect {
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

pub(super) fn module(control: Control, size: ModuleSize, look: Look) -> Element {
    let menu = over_glass(resolved().menu);
    let title = control.title();
    let labels = rect()
        .width(Size::flex(1.0))
        .child(text(title, HEADLINE, menu.fg))
        .maybe_child(
            look.value
                .clone()
                .map(|value| text(value, CAPTION, menu.shortcut_color)),
        );
    let toggle = |circle: Rect| match (&look.expand, look.press.clone()) {
        (Some(_), Some(press)) if look.enabled => {
            circle.on_press(move |event: Event<PressEventData>| {
                event.stop_propagation();
                press.call(())
            })
        }
        _ => circle,
    };
    let shown = match size {
        ModuleSize::Small => circle(&look.glyph, look.lit, false, CONTROL_CENTER_MODULE),
        ModuleSize::Medium | ModuleSize::Wide => tile_fill()
            .expanded()
            .corner_radius(CONTROL_CENTER_MODULE / 2.0)
            .padding(Gaps::new_all(
                (CONTROL_CENTER_MODULE - CONTROL_CENTER_CIRCLE) / 2.0,
            ))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(toggle(circle(
                &look.glyph,
                look.lit,
                true,
                CONTROL_CENTER_CIRCLE,
            )))
            .child(labels),
        ModuleSize::Large => tile_fill()
            .expanded()
            .corner_radius(CONTROL_CENTER_MODULE / 2.0 - CONTROL_CENTER_GAP / 2.0)
            .padding(Gaps::new_all(
                CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
            ))
            .content(Content::flex())
            .child(toggle(circle(
                &look.glyph,
                look.lit,
                true,
                CONTROL_CENTER_CIRCLE,
            )))
            .child(rect().height(Size::flex(1.0)))
            .child(labels),
    };
    let shown = shown
        .a11y_role(AccessibilityRole::Switch)
        .a11y_alt(title)
        .opacity(match look.enabled {
            true => 1.0,
            false => CONTROL_CENTER_DISABLED_OPACITY,
        });
    match look.expand.or(look.press).filter(|_| look.enabled) {
        Some(press) => shown.on_press(move |_| press.call(())).into_element(),
        None => shown.into_element(),
    }
}

fn playing(feeds: Feeds, size: ModuleSize) -> Element {
    let menu = over_glass(resolved().menu);
    let tile = tile_fill()
        .expanded()
        .corner_radius(CONTROL_CENTER_MODULE / 2.0 - CONTROL_CENTER_GAP / 2.0)
        .content(Content::flex())
        .padding(Gaps::new_all(
            CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
        ));
    match (feeds.playing.feed.read().clone(), size) {
        (Feed::Ready(playing), ModuleSize::Large) => tile
            .child(artwork(&playing, CONTROL_CENTER_CIRCLE))
            .child(rect().height(Size::flex(1.0)))
            .child(text(playing.title.clone(), HEADLINE, menu.fg))
            .child(text(playing.subtitle.clone(), CAPTION, menu.shortcut_color))
            .child(rect().height(Size::flex(1.0)))
            .child(transport(&playing, BODY))
            .into_element(),
        (Feed::Ready(playing), _) => tile
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(artwork(&playing, CONTROL_CENTER_CIRCLE))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .child(text(playing.title.clone(), HEADLINE, menu.fg))
                    .child(text(playing.subtitle.clone(), CAPTION, menu.shortcut_color)),
            )
            .into_element(),
        _ => tile
            .center()
            .child(text(tr!("not-playing"), CAPTION, menu.shortcut_color))
            .into_element(),
    }
}
