use std::rc::Rc;

use bk::menu::pop_up_tracking;
use ctdesign::{MENUBAR_STATUS_ITEM_WIDTH, Rgba};
use cursetools::bluez::{self, Bluetooth};
use cursetools::bus::{Feed, report, run, use_live};
use cursetools::nm::{self, Nm};
use cursetools::power::{Profiles, Supply};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Area, Direction, Size};

use super::battery::{self, battery_glyph};
use super::control_center::{self, ControlCenter, Feeds};
use super::mpris::{self, Playing};
use super::now_playing::{self, NowPlaying};
use super::sound::{self, Volume};
use super::status::{Dismissed, Glyph, Opened, Opener, StatusItem, panel};
use super::status_menu::{Row, StatusMenu, menu_size};
use super::tray::{self, TrayItem, Twin};
use super::wifi;
use crate::haibara;
use crate::localize::tr;

const BLUETOOTH: &[u8] = include_bytes!("symbols/bar-bluetooth.svg");
const NOW_PLAYING: &[u8] = include_bytes!("symbols/bar-now-playing.svg");
const SPOTLIGHT: &[u8] = include_bytes!("symbols/bar-spotlight.svg");
const CONTROL_CENTER: &[u8] = include_bytes!("symbols/bar-control-center.svg");

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Extras {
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
        let trayed = use_live::<Vec<TrayItem>>();
        let others_shown = use_state(|| false);
        use_hook(move || {
            nm.start(nm::watch);
            bluetooth.start(bluez::watch);
            battery::start(supply, profiles);
            playing.start(mpris::watch);
            volume.start(sound::watch);
            trayed.start(tray::watch);
        });
        let Extras {
            opened,
            ink,
            pill,
            room,
        } = *self;
        let item = |id: &str, glyph: Glyph, alt: &str, open: Opener| {
            StatusItem {
                id: id.to_owned(),
                glyph,
                alt: alt.to_owned(),
                ink,
                pill,
                opened,
                switches_on_hover: true,
                open,
            }
            .into_element()
        };
        let mut items = Vec::new();
        let mut trayed_shown = 0;
        let wifi_shown = matches!(&*nm.feed.read(), Feed::Ready(shown) if shown.wifi.is_some());
        let bluetooth_shown = matches!(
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
                    tray_item.glyph.clone(),
                    &tray_item.title,
                    open,
                )
            }));
        }
        if let Feed::Ready(shown) = &*bluetooth.feed.read()
            && shown.adapter.is_some()
        {
            items.push(item(
                "bluetooth",
                Glyph::Bar(BLUETOOTH),
                tr!("bluetooth"),
                menu(move || match &*bluetooth.feed.read() {
                    Feed::Ready(shown) => super::bluetooth::rows(shown),
                    _ => Vec::new(),
                }),
            ));
        }
        if let Feed::Ready(shown) = &*supply.feed.read()
            && let Some(level) = &shown.battery
        {
            let glyph = battery_glyph(level.percentage, !shown.on_battery);
            items.push(item(
                "battery",
                Glyph::Owned(
                    glyph.into_bytes().into(),
                    bk::symbol::TemplateRenderingMode::Template,
                ),
                tr!("battery"),
                menu(move || match &*supply.feed.read() {
                    Feed::Ready(shown) => battery::rows(shown, &profiles.feed.read()),
                    _ => Vec::new(),
                }),
            ));
        }
        if let Feed::Ready(shown) = &*nm.feed.read()
            && let Some(device) = shown.wifi.clone()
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
            items.push(item("wifi", wifi::glyph(shown), tr!("wifi"), open));
        }
        if matches!(&*playing.feed.read(), Feed::Ready(_)) {
            items.push(item(
                "now-playing",
                Glyph::Bar(NOW_PLAYING),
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
        items.push(spotlight(opened, ink, pill).into_element());
        let feeds = Feeds {
            nm,
            bluetooth,
            playing,
            volume,
        };
        items.push(item(
            "control-center",
            Glyph::Bar(CONTROL_CENTER),
            tr!("control-center"),
            Callback::new(move |(area, dismissed): (Area, Dismissed)| {
                let backlight = control_center::backlight();
                let size = control_center::panel_size(feeds, backlight.is_some());
                let content = AppComponent::new(ControlCenter {
                    area,
                    feeds,
                    backlight,
                });
                Some(panel(area, size, dismissed, content, true))
            }),
        ));
        items.drain(..hidden_tray_items(room, items.len(), trayed_shown));
        rect()
            .height(Size::fill())
            .direction(Direction::Horizontal)
            .children(items)
    }
}

fn hidden_tray_items(room: f32, items: usize, trayed: usize) -> usize {
    let fitting = (room / MENUBAR_STATUS_ITEM_WIDTH).floor() as usize;
    items.saturating_sub(fitting).min(trayed)
}

fn spotlight(opened: Opened, ink: Rgba, pill: Rgba) -> StatusItem {
    StatusItem {
        id: "spotlight".to_owned(),
        glyph: Glyph::Bar(SPOTLIGHT),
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
