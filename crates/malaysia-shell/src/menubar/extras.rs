use std::rc::Rc;

use bk::menu::pop_up_tracking;
use ctdesign::{MENUBAR_STATUS_ITEM_WIDTH, Rgba};
use cursetools::bluez::{self, Bluetooth};
use cursetools::bus::{Feed, report, run, use_live};
use cursetools::nm::{self, Nm};
use cursetools::power::{POWER_SAVER, Profiles, Supply};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use malaysia_config::MenuBar;
use torin::prelude::{Area, Direction, Size};

use super::battery;
use super::control_center::{self, ControlCenter, Feeds, Module, ModulePanel, module_panel_size};
use super::do_not_disturb::{self, DoNotDisturb};
use super::mpris::{self, Playing};
use super::now_playing::{self, NowPlaying};
use super::sound::{self, Volume};
use super::status::{Dismissed, Glyph, Opened, Opener, StatusItem, item_width, panel};
use super::status_menu::{Row, StatusMenu, menu_size};
use super::tray::{self, TrayItem, Twin};
use super::{fast_user, vpn, wifi};
use crate::haibara;
use crate::localize::tr;

const BLUETOOTH: &[u8] = include_bytes!("symbols/bar-bluetooth.svg");
const FOCUS: &[u8] = include_bytes!("symbols/bar-focus.svg");
const DISPLAY: &[u8] = include_bytes!("symbols/bar-display.svg");
const KEYBOARD_BRIGHTNESS: &[u8] = include_bytes!("symbols/bar-keyboard-brightness.svg");
const VPN: &[u8] = include_bytes!("symbols/bar-vpn.svg");
const NOW_PLAYING: &[u8] = include_bytes!("symbols/bar-now-playing.svg");
const SPOTLIGHT: &[u8] = include_bytes!("symbols/bar-spotlight.svg");
const CONTROL_CENTER: &[u8] = include_bytes!("symbols/bar-control-center.svg");

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Extras {
    pub(super) menu_bar: State<MenuBar>,
    pub(super) opened: Opened,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
    pub(super) room: f32,
}

fn menu(live_rows: impl Fn() -> Vec<Row> + 'static) -> Opener {
    let live_rows = Rc::new(live_rows);
    Callback::new(move |(area, dismissed): (Area, Dismissed)| {
        let rows = live_rows.clone();
        let size = menu_size(&rows());
        Some(panel(
            area,
            size,
            dismissed,
            AppComponent::new(StatusMenu { area, rows }),
            false,
        ))
    })
}

impl Component for Extras {
    fn render(&self) -> impl IntoElement {
        let nm = use_live::<Nm>();
        let bluetooth = use_live::<Bluetooth>();
        let supply = use_live::<Supply>();
        let profiles = use_live::<Profiles>();
        let playing = use_live::<Playing>();
        let volume = use_live::<Volume>();
        let recording = use_live::<Vec<String>>();
        let trayed = use_live::<Vec<TrayItem>>();
        let do_not_disturb = use_live::<DoNotDisturb>();
        let others_shown = use_state(|| false);
        let low_power_seen = use_state(|| None::<bool>);
        use_side_effect(move || battery::follow_low_power(supply, profiles, low_power_seen));
        use_hook(move || {
            nm.start(nm::watch);
            bluetooth.start(bluez::watch);
            battery::start(supply, profiles);
            playing.start(mpris::watch);
            volume.start(sound::watch);
            recording.start(sound::watch_recording);
            trayed.start(tray::watch);
            do_not_disturb.start(do_not_disturb::watch);
        });
        let Extras {
            menu_bar,
            opened,
            ink,
            pill,
            room,
        } = *self;
        let shows = menu_bar.read().clone();
        let bar_width = Platform::get().current_window().root_size.read().width;
        let item =
            |id: &str, glyph: Option<Glyph>, label: Option<String>, alt: &str, open: Opener| {
                StatusItem {
                    id: id.to_owned(),
                    glyph,
                    label,
                    alt: alt.to_owned(),
                    ink,
                    pill,
                    opened,
                    switches_on_hover: true,
                    open,
                }
                .into_element()
            };
        let bar = |svg: &'static [u8]| Some(Glyph::Bar(Bytes::from_static(svg)));
        let mut items = Vec::new();
        let mut widened = 0.0;
        let mut trayed_shown = 0;
        let nm_ready = match &*nm.feed.read() {
            Feed::Ready(shown) => Some(shown.clone()),
            _ => None,
        };
        let wifi_shown = shows.wifi && nm_ready.as_ref().is_some_and(|shown| shown.wifi.is_some());
        let bluetooth_shown = shows.bluetooth
            && matches!(
                &*bluetooth.feed.read(),
                Feed::Ready(shown) if shown.adapter.is_some()
            );
        if let Feed::Ready(trayed) = &*trayed.feed.read() {
            let trayed: Vec<&TrayItem> = trayed
                .iter()
                .filter(|tray_item| match tray_item.twin {
                    Some(Twin::Wifi) => !wifi_shown,
                    Some(Twin::Bluetooth) => !bluetooth_shown,
                    None => true,
                })
                .collect();
            trayed_shown = trayed.len();
            items.extend(trayed.into_iter().map(|tray_item| {
                let shown = tray_item.clone();
                let open = Callback::new(move |(area, dismissed): (Area, Dismissed)| {
                    if shown.menu.is_empty() {
                        tray::activate(&shown);
                        return None;
                    }
                    let chosen = shown.clone();
                    Some(pop_up_tracking(
                        shown.menu.clone(),
                        area,
                        Callback::new(move |id: String| tray::click(&chosen, &id)),
                        move || dismissed(),
                    ))
                });
                item(
                    &tray_item.key,
                    Some(tray_item.glyph.clone()),
                    None,
                    &tray_item.title,
                    open,
                )
            }));
        }
        if let Some(shown) = &nm_ready
            && shows.vpn
            && !shown.vpns.is_empty()
        {
            items.push(item(
                "vpn",
                bar(VPN),
                None,
                tr!("vpn"),
                menu(move || match &*nm.feed.read() {
                    Feed::Ready(shown) => vpn::rows(shown),
                    _ => Vec::new(),
                }),
            ));
        }
        let display = control_center::backlight();
        if let Some(backlight) = display.clone()
            && shows.display.shows(false)
        {
            items.push(item(
                "display",
                bar(DISPLAY),
                None,
                tr!("display"),
                module(Module::Display(backlight)),
            ));
        }
        if let Some(backlight) = control_center::keyboard_backlight()
            && shows.keyboard_brightness
        {
            items.push(item(
                "keyboard-brightness",
                bar(KEYBOARD_BRIGHTNESS),
                None,
                tr!("keyboard-brightness"),
                module(Module::Keyboard(backlight)),
            ));
        }
        if let Feed::Ready(level) = &*volume.feed.read()
            && shows.sound.shows(level.playing)
        {
            items.push(item(
                "sound",
                Some(Glyph::Bar(sound::speaker_glyph(*level).into_bytes().into())),
                None,
                tr!("sound"),
                module(Module::Sound(volume)),
            ));
        }
        if let Feed::Ready(state) = &*do_not_disturb.feed.read()
            && shows.focus.shows(state.0)
        {
            items.push(item(
                "focus",
                bar(FOCUS),
                None,
                tr!("focus"),
                menu(move || match &*do_not_disturb.feed.read() {
                    Feed::Ready(state) => do_not_disturb::rows(*state),
                    _ => Vec::new(),
                }),
            ));
        }
        if bluetooth_shown {
            items.push(item(
                "bluetooth",
                bar(BLUETOOTH),
                None,
                tr!("bluetooth"),
                menu(move || match &*bluetooth.feed.read() {
                    Feed::Ready(shown) => super::bluetooth::rows(shown),
                    _ => Vec::new(),
                }),
            ));
        }
        if let Feed::Ready(shown) = &*supply.feed.read()
            && shown.battery.is_some()
            && shows.battery
        {
            let low_power = matches!(
                &*profiles.feed.read(),
                Feed::Ready(profiles) if profiles.active == POWER_SAVER
            );
            let glyph = battery::bar_svg(shown, low_power, ink, shows.battery_percentage);
            items.push(item(
                "battery",
                glyph.map(|svg| Glyph::Battery(svg.into_bytes().into())),
                None,
                tr!("battery"),
                menu(move || match &*supply.feed.read() {
                    Feed::Ready(shown) => battery::rows(shown, &profiles.feed.read()),
                    _ => Vec::new(),
                }),
            ));
        }
        if let Some(shown) = &nm_ready
            && let Some(device) = shown.wifi.clone()
            && wifi_shown
        {
            let rows = menu(move || match &*nm.feed.read() {
                Feed::Ready(shown) => wifi::rows(shown, others_shown),
                _ => Vec::new(),
            });
            let open = Callback::new(move |opening: (Area, Dismissed)| {
                let mut others_shown = others_shown;
                others_shown.set(false);
                let device = device.to_string();
                run(move |bus| nm::scan(bus, &device), report("Wi-Fi scan"));
                rows.call(opening)
            });
            items.push(item(
                "wifi",
                Some(wifi::glyph(shown)),
                None,
                tr!("wifi"),
                open,
            ));
        }
        let player = matches!(&*playing.feed.read(), Feed::Ready(_));
        if shows.now_playing.shows(player) {
            items.push(item(
                "now-playing",
                bar(NOW_PLAYING),
                None,
                tr!("now-playing"),
                Callback::new(move |(area, dismissed): (Area, Dismissed)| {
                    let content = AppComponent::new(NowPlaying {
                        area,
                        live: playing,
                    });
                    Some(panel(
                        area,
                        now_playing::panel_size(),
                        dismissed,
                        content,
                        false,
                    ))
                }),
            ));
        }
        if shows.fast_user_switching {
            let (label, glyph) = fast_user::shown(shows.fast_user_switching_shows);
            widened += item_width(label.as_deref(), glyph.is_some()) - MENUBAR_STATUS_ITEM_WIDTH;
            items.push(item(
                "fast-user-switching",
                glyph,
                label,
                tr!("fast-user-switching"),
                menu(fast_user::rows),
            ));
        }
        if shows.spotlight {
            items.push(spotlight(opened, ink, pill).into_element());
        }
        let feeds = Feeds {
            nm,
            bluetooth,
            playing,
            volume,
            do_not_disturb,
            supply,
            profiles,
            recording,
        };
        items.push(item(
            "control-center",
            bar(CONTROL_CENTER),
            None,
            tr!("control-center"),
            Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                let area = control_center::anchored(item, bar_width);
                let size = control_center::panel_size(
                    &malaysia_config::ControlCenter::load(),
                    control_center::recording(feeds).is_some(),
                );
                let content = AppComponent::new(ControlCenter {
                    area,
                    bar_width,
                    feeds,
                    backlight: display.clone(),
                });
                Some(panel(area, size, dismissed, content, true))
            }),
        ));
        items.drain(..hidden_tray_items(room - widened, items.len(), trayed_shown));
        rect()
            .height(Size::fill())
            .direction(Direction::Horizontal)
            .children(items)
    }
}

fn module(module: Module) -> Opener {
    Callback::new(move |(area, dismissed): (Area, Dismissed)| {
        let content = AppComponent::new(ModulePanel {
            area,
            module: module.clone(),
        });
        Some(panel(area, module_panel_size(), dismissed, content, true))
    })
}

fn hidden_tray_items(room: f32, items: usize, trayed: usize) -> usize {
    let fitting = (room / MENUBAR_STATUS_ITEM_WIDTH).floor() as usize;
    items.saturating_sub(fitting).min(trayed)
}

fn spotlight(opened: Opened, ink: Rgba, pill: Rgba) -> StatusItem {
    StatusItem {
        id: "spotlight".to_owned(),
        glyph: Some(Glyph::Bar(Bytes::from_static(SPOTLIGHT))),
        label: None,
        alt: tr!("spotlight").to_owned(),
        ink,
        pill,
        opened,
        switches_on_hover: false,
        open: Callback::new(|_| {
            std::thread::spawn(|| {
                if let Err(error) = haibara::call("Toggle") {
                    eprintln!("Haibara did not open: {error}");
                }
            });
            None
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::hidden_tray_items;
    use ctdesign::MENUBAR_STATUS_ITEM_WIDTH;

    #[test]
    fn the_newest_tray_items_hide_first_and_system_items_never_hide() {
        let room = 5.5 * MENUBAR_STATUS_ITEM_WIDTH;
        assert_eq!(hidden_tray_items(f32::INFINITY, 7, 3), 0);
        assert_eq!(hidden_tray_items(room, 7, 3), 2);
        assert_eq!(hidden_tray_items(room, 9, 3), 3);
    }
}
