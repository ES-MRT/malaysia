use bk::interaction::{Interaction, use_interaction};
use bk::style::text;
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use config::{Displays, Dock, ModuleSize, SpaceLayout, Tiling, local_minute};
use ctdesign::{CAPTION, HEADLINE, MENU_POPOVER};
use design::{
    CONTROL_CENTER_ARTWORK, CONTROL_CENTER_ARTWORK_DARK, CONTROL_CENTER_ARTWORK_LIGHT,
    CONTROL_CENTER_ARTWORK_RADIUS, CONTROL_CENTER_CIRCLE, CONTROL_CENTER_DISABLED_OPACITY,
    CONTROL_CENTER_GAP, CONTROL_CENTER_GLYPH, CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_LIT,
    CONTROL_CENTER_LIT_INK, CONTROL_CENTER_MODULE, CONTROL_CENTER_PADDING,
    CONTROL_CENTER_PLAY_GLYPH, CONTROL_CENTER_SMALL_GLYPH, CONTROL_CENTER_SUBTITLE_DARK,
    CONTROL_CENTER_TRANSPORT, CONTROL_CENTER_TRANSPORT_GAP, shell_palette,
};
use freya_core::prelude::*;
use services::backlight::{self, Backlight};
use services::bluez;
use services::bus::{Feed, report, run};
use services::nm::{self, Link};
use services::power::POWER_SAVER;
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use super::catalog::Control;
use super::controls::{self, Ticking};
use super::{DisplaySlider, Feeds, SUN, SoundSlider, UnavailableSlider, module_fill, off_fill};
use crate::localize::tr;
use crate::shared::base::account::own;
use crate::shared::base::apps::{open_shell, toggle_stage_manager};
use crate::shared::look::colors::scheme;
use crate::shared::look::glyph::Glyph;
use crate::shared::orders::HAIBARA;
use crate::shared::player::now_playing::{artwork, transport};
use crate::shared::status::menu::dark_glass;
use crate::shared::status::{battery, capture, focuses};

const DOCK: &[u8] = include_bytes!("symbols/cc-dock.svg");
const AIRDROP: &[u8] = include_bytes!("symbols/cc-airdrop.svg");
const HEARING: &[u8] = include_bytes!("symbols/cc-hearing.svg");
pub(super) const RECORD: &[u8] = include_bytes!("symbols/cc-record.svg");
const STOPWATCH: &[u8] = include_bytes!("symbols/cc-stopwatch.svg");
const TIMER: &[u8] = include_bytes!("symbols/cc-timer.svg");
const ALARM: &[u8] = include_bytes!("symbols/cc-alarm.svg");
const CALCULATOR: &[u8] = include_bytes!("symbols/cc-calculator.svg");
const NIGHT_SHIFT: &[u8] = include_bytes!("symbols/cc-night-shift.svg");
pub(super) const WAVEFORM: &[u8] = include_bytes!("symbols/cc-waveform.svg");

pub(super) struct Look {
    pub(super) glyph: Glyph,
    pub(super) value: Option<String>,
    pub(super) lit: bool,
    pub(super) enabled: bool,
    pub(super) press: Option<Callback<(), ()>>,
    pub(super) expand: Option<Callback<(), ()>>,
}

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

    fn switched_off(glyph: Glyph) -> Look {
        Look {
            value: Some(tr!("off").to_owned()),
            ..Look::off(glyph)
        }
    }

    pub(super) fn toggle(
        glyph: Glyph,
        lit: bool,
        value: Option<String>,
        press: impl Fn() + 'static,
    ) -> Look {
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
    pub(super) live: bool,
}

impl Component for Tile {
    fn render(&self) -> impl IntoElement {
        let feeds = self.feeds;
        let interaction = use_interaction();
        let mut pressed = use_state(|| false);
        let _ = *pressed.read();
        match (self.control, self.size) {
            (Control::NowPlaying, size) => match self.expand.clone() {
                Some(expand) => interaction
                    .focus_ring(
                        interaction.attach(rect().expanded(), true),
                        CONTROL_CENTER_MODULE / 2.0,
                    )
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(self.control.title())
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
                None => UnavailableSlider {
                    control: self.control,
                }
                .into_element(),
            },
            (Control::Sound, ModuleSize::Wide) => match &*feeds.volume.feed.read() {
                Feed::Ready(volume) => SoundSlider {
                    volume: *volume,
                    output: self.expand.clone(),
                }
                .into_element(),
                _ => UnavailableSlider {
                    control: self.control,
                }
                .into_element(),
            },
            (Control::KeyboardBrightness, ModuleSize::Wide) => match backlight::keyboard() {
                Some(backlight) => DisplaySlider {
                    title: tr!("keyboard-brightness"),
                    backlight,
                }
                .into_element(),
                None => UnavailableSlider {
                    control: self.control,
                }
                .into_element(),
            },
            (Control::Timer | Control::Stopwatch, _) => Ticking(self.clone()).into_element(),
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
                let look = Look {
                    press: look.press.map(|press| {
                        Callback::new(move |_| {
                            press.call(());
                            pressed.toggle();
                        })
                    }),
                    ..look
                };
                module(control, size, look, self.live.then_some(interaction))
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
            let symbol = match dark {
                true => Symbol::Appearance,
                false => Symbol::AppearanceInverse,
            };
            Look::toggle(Glyph::Symbol(symbol), dark, None, move || {
                if let Err(error) = config::store_scheme(false, !dark) {
                    eprintln!("the appearance was not saved: {error}");
                }
            })
        }
        Control::NightShift => {
            let (minute, now) = local_minute();
            let night = Displays::load().night_shift;
            let on = night.on(minute, now);
            let ends = night.schedule_end(minute, now);
            Look::toggle(glyph(control), on, None, move || {
                if let Err(error) = Displays::store_night_shift("manual-on", !on)
                    .and(Displays::store_night_shift("manual-until", ends))
                {
                    eprintln!("Night Shift was not saved: {error}");
                }
            })
        }
        Control::DockHiding => {
            let hidden = Dock::load().autohide;
            Look::toggle(glyph(control), hidden, None, move || {
                if let Err(error) = Dock::store("autohide", !hidden) {
                    eprintln!("the Dock hiding was not saved: {error}");
                }
            })
        }
        Control::Tiling => {
            let automatic = Tiling::load().automatic;
            Look::toggle(glyph(control), automatic, None, move || {
                if let Err(error) = config::store(Tiling::DOMAIN, "automatic", !automatic) {
                    eprintln!("the automatic tiling was not saved: {error}");
                }
            })
        }
        Control::StageManager => {
            let on = matches!(&*feeds.stage.feed.read(), Feed::Ready(stage) if stage.enabled);
            Look::toggle(glyph(control), on, None, toggle_stage_manager)
        }
        Control::Focus => match *feeds.focus.feed.read() {
            Feed::Ready(on) => Look::toggle(
                focuses::glyph(on.0.unwrap_or_default()),
                on.0.is_some(),
                None,
                move || focuses::set(focuses::toggled(on), i64::MAX),
            ),
            _ => Look::off(glyph(control)),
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
        Control::KeyboardBrightness => match backlight::keyboard() {
            Some(keyboard) => shown(
                glyph(control),
                percent(keyboard.level as f32 / keyboard.max as f32),
            ),
            None => Look::off(glyph(control)),
        },
        Control::LowPowerMode => low_power(feeds),
        Control::Battery => match &*feeds.supply.feed.read() {
            Feed::Ready(supply) => match &supply.battery {
                Some(battery) => shown(glyph(control), format!("{:.0}%", battery.percentage)),
                None => Look::off(glyph(control)),
            },
            _ => Look::off(glyph(control)),
        },
        Control::Vpn => vpn(feeds),
        Control::ScreenMirroring => mirroring(feeds),
        Control::Timer => controls::timer(glyph(control)),
        Control::Stopwatch => controls::stopwatch(glyph(control)),
        Control::OpenApp => Look::toggle(glyph(control), false, None, || {
            std::thread::spawn(|| {
                if let Err(error) = HAIBARA.call("ShowApps", &()) {
                    eprintln!("the apps view did not open: {error}");
                }
            });
        }),
        Control::AccessibilityShortcuts => Look::toggle(glyph(control), false, None, || {
            open_shell(&["accessibility-shortcuts"])
        }),
        Control::Screenshot => Look::toggle(glyph(control), false, None, capture::open_toolbar),
        Control::ScreenRecording => {
            let capturing = super::capturing(feeds);
            Look::toggle(glyph(control), capturing, None, move || match capturing {
                true => capture::stop(),
                false => capture::open_toolbar(),
            })
        }
        Control::FastUserSwitching => shown(glyph(control), own().name),
        Control::AirDrop => Look::switched_off(glyph(control)),
        _ => Look::off(glyph(control)),
    }
}

pub(super) fn toggles_apart(control: Control) -> bool {
    matches!(control, Control::Wifi | Control::Bluetooth | Control::Focus)
}

fn low_power(feeds: Feeds) -> Look {
    let glyph = glyph(Control::LowPowerMode);
    let active = match &*feeds.profiles.feed.read() {
        Feed::Ready(profiles) if profiles.power_saver => profiles.active.clone(),
        _ => return Look::off(glyph),
    };
    let on_battery = matches!(&*feeds.supply.feed.read(), Feed::Ready(supply) if supply.on_battery);
    let on = active == POWER_SAVER;
    Look::toggle(glyph, on, None, move || {
        battery::set_low_power(!on, on_battery, &active)
    })
}

fn vpn(feeds: Feeds) -> Look {
    let glyph = glyph(Control::Vpn);
    let nm = match feeds.nm.feed.read().clone() {
        Feed::Ready(nm) if !nm.vpns.is_empty() => nm,
        _ => return Look::off(glyph),
    };
    let active = nm
        .vpns
        .iter()
        .filter(|vpn| vpn.active.is_some())
        .min_by_key(|vpn| vpn.of_another_app);
    let value = match active {
        Some(vpn) => vpn.name.clone(),
        None => tr!("not-connected").to_owned(),
    };
    let pressed = active.unwrap_or(&nm.vpns[0]);
    if pressed.of_another_app {
        return Look {
            lit: true,
            ..shown(glyph, value)
        };
    }
    let profile = pressed.profile.to_string();
    let pressed_active = pressed.active.as_ref().map(|path| path.to_string());
    Look::toggle(glyph, active.is_some(), Some(value), move || {
        let (profile, pressed_active) = (profile.clone(), pressed_active.clone());
        run(
            move |bus| match pressed_active.as_deref() {
                Some(active) => nm::deactivate(bus, active),
                None => nm::activate(bus, &profile).map(drop),
            },
            report("VPN"),
        )
    })
}

fn mirroring(feeds: Feeds) -> Look {
    let glyph = glyph(Control::ScreenMirroring);
    let feed = feeds.mirroring.feed.read();
    let Feed::Ready(mirroring) = &*feed else {
        return Look::off(glyph);
    };
    let sending = mirroring.devices.iter().find(|device| device.sending);
    let active = sending
        .map(|device| &device.name)
        .or(mirroring.sessions.first().map(|sender| &sender.name));
    Look {
        lit: active.is_some(),
        ..shown(glyph, active.map_or(tr!("off"), String::as_str).to_owned())
    }
}

fn shown(glyph: Glyph, value: String) -> Look {
    Look {
        value: Some(value),
        press: None,
        ..Look::toggle(glyph, false, None, || {})
    }
}

fn percent(level: f32) -> String {
    format!("{}%", (level * 100.0).round())
}

fn glyph(control: Control) -> Glyph {
    let svg = match control {
        Control::DockHiding => DOCK,
        Control::Tiling => SpaceLayout::MainAndStack.symbol().as_bytes(),
        Control::StageManager => return Glyph::Layered(Symbol::SquaresLeadingRectangle),
        Control::Screenshot => return Glyph::Layered(Symbol::MenubarDockRectangle),
        Control::AirDrop => AIRDROP,
        Control::Hearing => HEARING,
        Control::ScreenRecording => RECORD,
        Control::Stopwatch => STOPWATCH,
        Control::Timer => TIMER,
        Control::Alarm => ALARM,
        Control::Calculator => CALCULATOR,
        Control::NightShift => NIGHT_SHIFT,
        Control::VoiceMemo => WAVEFORM,
        _ => {
            return Glyph::Symbol(match control {
                Control::OpenApp => Symbol::SquareGrid,
                Control::LockScreen => Symbol::LockFill,
                Control::FastUserSwitching => Symbol::PersonCropCircle,
                Control::Home => Symbol::House,
                Control::ScreenMirroring => Symbol::RectangleOnRectangle,
                Control::Vpn => Symbol::Vpn,
                Control::LowPowerMode | Control::Battery => Symbol::Battery,
                Control::QuickNote => Symbol::SquareAndPencil,
                Control::MusicRecognition => Symbol::MusicNote,
                Control::Camera => Symbol::Camera,
                Control::AccessibilityShortcuts => Symbol::Accessibility,
                Control::TextSize => Symbol::TextFormatSize,
                Control::SpokenCommands => Symbol::Mic,
                Control::Focus => Symbol::MoonFill,
                Control::KeyboardBrightness => Symbol::LightMax,
                _ => Symbol::Circle,
            });
        }
    };
    Glyph::Svg(svg)
}

fn wifi(feeds: Feeds) -> Look {
    let glyph = Glyph::Symbol(Symbol::Wifi);
    let nm = match feeds.nm.feed.read().clone() {
        Feed::Ready(nm) if nm.wifi.is_some() => nm,
        _ => return Look::switched_off(glyph),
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
        return Look::switched_off(glyph);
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
    rect().background(color(module_fill()))
}

pub(super) fn circle(glyph: &Glyph, lit: bool, small: bool, side: f32) -> Rect {
    let shell = shell_palette(&resolved());
    let menu = over_glass(resolved().menu);
    let white = resolved().scheme.is_dark() || dark_glass(menu.fg);
    let (fill, ink) = match (lit, white) {
        (false, _) if small => (module_fill(), menu.fg),
        (false, _) => (off_fill(menu.fg), menu.fg),
        (true, false) => (shell.tile_active, shell.tile_text_active),
        (true, true) if !small => (CONTROL_CENTER_LIT, resolved().control_accent),
        (true, true) => (CONTROL_CENTER_LIT, CONTROL_CENTER_LIT_INK),
    };
    let font = match small {
        true => CONTROL_CENTER_SMALL_GLYPH,
        false => CONTROL_CENTER_GLYPH,
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .background(color(fill))
        .center()
        .child(glyph.image(ink, font))
}

pub(super) fn module(
    control: Control,
    size: ModuleSize,
    look: Look,
    focus: Option<Interaction>,
) -> Element {
    let menu = over_glass(resolved().menu);
    let title = control.title();
    let labels = rect()
        .width(Size::flex(1.0))
        .child(
            text(title, HEADLINE, menu.fg)
                .max_lines(2)
                .text_overflow(TextOverflow::Ellipsis),
        )
        .maybe_child(look.value.clone().map(|value| {
            text(
                value,
                CAPTION,
                scheme(menu.shortcut_color, CONTROL_CENTER_SUBTITLE_DARK),
            )
            .max_lines(2)
            .text_overflow(TextOverflow::Ellipsis)
        }));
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
        ModuleSize::Small => circle(&look.glyph, look.lit, true, CONTROL_CENTER_MODULE),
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
                false,
                CONTROL_CENTER_CIRCLE,
            )))
            .child(labels),
        ModuleSize::Large => tile_fill()
            .expanded()
            .corner_radius(CONTROL_CENTER_MODULE / 2.0)
            .padding(Gaps::new_all(
                CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0,
            ))
            .content(Content::flex())
            .child(toggle(circle(
                &look.glyph,
                look.lit,
                false,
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
    let Some(press) = look.expand.or(look.press).filter(|_| look.enabled) else {
        return shown.into_element();
    };
    let shown = match focus {
        Some(focus) => focus.focus_ring(focus.attach(shown, true), CONTROL_CENTER_MODULE / 2.0),
        None => shown,
    };
    shown.on_press(move |_| press.call(())).into_element()
}

fn empty_artwork() -> Rect {
    let fill = match dark_glass(over_glass(resolved().menu).fg) {
        true => scheme(CONTROL_CENTER_ARTWORK_LIGHT, CONTROL_CENTER_ARTWORK_DARK),
        false => shell_palette(&resolved()).tile,
    };
    rect()
        .width(Size::px(CONTROL_CENTER_ARTWORK))
        .height(Size::px(CONTROL_CENTER_ARTWORK))
        .corner_radius(CONTROL_CENTER_ARTWORK_RADIUS)
        .background(color(fill))
}

pub(super) fn idle_playing() -> Element {
    let inset = CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0;
    rect()
        .expanded()
        .padding(Gaps::new_symmetric(0.0, inset - MENU_POPOVER.padding))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(inset)
        .child(empty_artwork())
        .child(rect().width(Size::flex(1.0)).child(text(
            tr!("not-playing"),
            HEADLINE,
            over_glass(resolved().menu).fg,
        )))
        .child(
            rect()
                .width(Size::px(2.0 * CONTROL_CENTER_TRANSPORT))
                .child(transport(
                    None,
                    CONTROL_CENTER_PLAY_GLYPH,
                    CONTROL_CENTER_GLYPH,
                    false,
                    CONTROL_CENTER_TRANSPORT,
                    0.0,
                )),
        )
        .into_element()
}

fn playing(feeds: Feeds, size: ModuleSize) -> Element {
    let menu = over_glass(resolved().menu);
    let inset = CONTROL_CENTER_PADDING + CONTROL_CENTER_GAP / 2.0;
    let tile = tile_fill()
        .expanded()
        .corner_radius(CONTROL_CENTER_MODULE / 2.0)
        .content(Content::flex())
        .padding(Gaps::new_all(inset));
    let line = |label: Label| label.max_lines(1).text_overflow(TextOverflow::Ellipsis);
    match (feeds.playing.feed.read().clone(), size) {
        (Feed::Ready(playing), ModuleSize::Large) => tile
            .child(artwork(
                &playing,
                CONTROL_CENTER_ARTWORK,
                CONTROL_CENTER_ARTWORK_RADIUS,
            ))
            .child(rect().height(Size::flex(1.0)))
            .child(line(text(playing.title.clone(), HEADLINE, menu.fg)))
            .child(line(text(
                playing.subtitle.clone(),
                CAPTION,
                menu.shortcut_color,
            )))
            .child(rect().height(Size::flex(1.0)))
            .child(transport(
                Some(&playing),
                CONTROL_CENTER_PLAY_GLYPH,
                CONTROL_CENTER_GLYPH,
                true,
                CONTROL_CENTER_TRANSPORT,
                CONTROL_CENTER_TRANSPORT_GAP,
            ))
            .into_element(),
        (_, ModuleSize::Large) => tile
            .child(empty_artwork())
            .child(rect().height(Size::flex(1.0)))
            .child(text(tr!("not-playing"), HEADLINE, menu.fg))
            .child(rect().height(Size::px(CONTROL_CENTER_PADDING)))
            .child(transport(
                None,
                CONTROL_CENTER_PLAY_GLYPH,
                CONTROL_CENTER_GLYPH,
                true,
                CONTROL_CENTER_TRANSPORT,
                CONTROL_CENTER_TRANSPORT_GAP,
            ))
            .into_element(),
        (Feed::Ready(playing), _) => tile
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(artwork(
                &playing,
                CONTROL_CENTER_ARTWORK,
                CONTROL_CENTER_ARTWORK_RADIUS,
            ))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .child(line(text(playing.title.clone(), HEADLINE, menu.fg)))
                    .child(line(text(
                        playing.subtitle.clone(),
                        CAPTION,
                        menu.shortcut_color,
                    ))),
            )
            .into_element(),
        _ => tile
            .center()
            .child(text(tr!("not-playing"), CAPTION, menu.shortcut_color))
            .into_element(),
    }
}
