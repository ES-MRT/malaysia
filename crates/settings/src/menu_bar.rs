use bk::app::{Shortcut, use_watched};
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use config::{MenuBar, RECENT_ITEMS, Shown, UserShown};
use ctdesign::Rgba;

use crate::controls::{
    BLUE, GRAY, GREEN, INDIGO, ORANGE, PINK, RED, StoredSwitch, TEAL, WHITE, embedded, keep,
    sheet_button, use_synced,
};
use crate::desktop_dock;
use crate::localize::tr;

const DOMAIN: &str = "menubar";

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Haibara,
    Wifi,
    Bluetooth,
    Vpn,
    Battery,
    Focus,
    Display,
    KeyboardBrightness,
    Sound,
    NowPlaying,
    FastUserSwitching,
    Timer,
    Graphics,
    Wallpaper,
    Tiling,
    StageManager,
}

const ITEMS: [Item; 16] = [
    Item::Haibara,
    Item::Wifi,
    Item::Bluetooth,
    Item::Vpn,
    Item::Battery,
    Item::Focus,
    Item::Display,
    Item::KeyboardBrightness,
    Item::Sound,
    Item::NowPlaying,
    Item::FastUserSwitching,
    Item::Timer,
    Item::Graphics,
    Item::Wallpaper,
    Item::Tiling,
    Item::StageManager,
];

enum Setting<'a> {
    Switch(&'a mut bool),
    When(&'a mut Shown),
}

impl Item {
    fn key(self) -> &'static str {
        match self {
            Item::Haibara => "haibara",
            Item::Wifi => "wifi",
            Item::Bluetooth => "bluetooth",
            Item::Vpn => "vpn",
            Item::Battery => "battery",
            Item::Focus => "focus",
            Item::Display => "display",
            Item::KeyboardBrightness => "keyboard-brightness",
            Item::Sound => "sound",
            Item::NowPlaying => "now-playing",
            Item::FastUserSwitching => "fast-user-switching",
            Item::Timer => "timer",
            Item::Graphics => "graphics",
            Item::Wallpaper => "wallpaper",
            Item::Tiling => "tiling",
            Item::StageManager => "stage-manager",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Item::Haibara => tr!("haibara"),
            Item::Wifi => tr!("wifi"),
            Item::Bluetooth => tr!("bluetooth"),
            Item::Vpn => tr!("vpn"),
            Item::Battery => tr!("battery"),
            Item::Focus => tr!("focus"),
            Item::Display => tr!("display"),
            Item::KeyboardBrightness => tr!("keyboard-brightness"),
            Item::Sound => tr!("sound"),
            Item::NowPlaying => tr!("now-playing"),
            Item::FastUserSwitching => tr!("fast-user-switching"),
            Item::Timer => tr!("timer"),
            Item::Graphics => tr!("graphics"),
            Item::Wallpaper => tr!("animated-wallpaper"),
            Item::Tiling => tr!("tiling"),
            Item::StageManager => tr!("stage-manager"),
        }
    }

    fn tile(self) -> Element {
        let (glyph, tint) = match self {
            Item::Tiling => return desktop_dock::tiling_tile(),
            Item::Haibara => (Symbol::MagnifyingGlass, BLUE),
            Item::StageManager => (Symbol::SquaresLeadingRectangle, INDIGO),
            Item::Wifi => (Symbol::Wifi, BLUE),
            Item::Bluetooth => (Symbol::Bluetooth, BLUE),
            Item::Vpn => (Symbol::Vpn, BLUE),
            Item::Battery => (Symbol::Battery, GREEN),
            Item::Focus => (Symbol::MoonFill, INDIGO),
            Item::Display => (Symbol::SunMaxFill, BLUE),
            Item::KeyboardBrightness => (Symbol::Keyboard, GRAY),
            Item::Sound => (Symbol::SpeakerWave3Fill, PINK),
            Item::NowPlaying => (Symbol::Waveform, WHITE),
            Item::FastUserSwitching => (Symbol::PersonCropCircle, GRAY),
            Item::Timer => (Symbol::Timer, ORANGE),
            Item::Graphics => (Symbol::GraphicsCard, TEAL),
            Item::Wallpaper => (Symbol::Photo, TEAL),
        };
        tile(glyph, tint).into_element()
    }

    fn setting(self, bar: &mut MenuBar) -> Setting<'_> {
        match self {
            Item::Haibara => Setting::Switch(&mut bar.haibara),
            Item::Wifi => Setting::Switch(&mut bar.wifi),
            Item::Bluetooth => Setting::Switch(&mut bar.bluetooth),
            Item::Vpn => Setting::Switch(&mut bar.vpn),
            Item::Battery => Setting::Switch(&mut bar.battery),
            Item::Focus => Setting::When(&mut bar.focus),
            Item::Display => Setting::When(&mut bar.display),
            Item::KeyboardBrightness => Setting::Switch(&mut bar.keyboard_brightness),
            Item::Sound => Setting::When(&mut bar.sound),
            Item::NowPlaying => Setting::When(&mut bar.now_playing),
            Item::FastUserSwitching => Setting::Switch(&mut bar.fast_user_switching),
            Item::Timer => Setting::When(&mut bar.timer),
            Item::Graphics => Setting::Switch(&mut bar.graphics),
            Item::Wallpaper => Setting::Switch(&mut bar.wallpaper),
            Item::Tiling => Setting::Switch(&mut bar.tiling),
            Item::StageManager => Setting::Switch(&mut bar.stage_manager),
        }
    }

    fn shown(self, bar: &MenuBar) -> bool {
        match self.setting(&mut bar.clone()) {
            Setting::Switch(on) => *on,
            Setting::When(shown) => *shown != Shown::Never,
        }
    }

    fn store(self, on: bool) -> std::io::Result<()> {
        match self.setting(&mut MenuBar::default()) {
            Setting::Switch(_) => keep(DOMAIN, self.key(), on),
            Setting::When(_) => {
                let shown = if on { Shown::WhenActive } else { Shown::Never };
                keep(DOMAIN, self.key(), shown.key())
            }
        }
    }
}

pub fn pane(battery: bool) -> Pane {
    let bar = use_watched(|| vec![config::domain_path(DOMAIN)], MenuBar::load);
    let bar = bar.read().clone();
    let checks = ITEMS.map(|item| use_synced(item.shown(&bar), move |on| item.store(on)));
    let row = |index: usize| {
        let item = ITEMS[index];
        let row = Row::new(item.title())
            .check(Some(checks[index]))
            .icon(item.tile());
        match item.setting(&mut bar.clone()) {
            Setting::When(shown) => row.control(When {
                item,
                current: *shown,
            }),
            Setting::Switch(_) => row,
        }
    };
    let mut items = Section::titled(tr!("menu-bar-options")).row(
        Row::new(tr!("clock"))
            .check(None)
            .icon(tile(Symbol::Clock, GRAY))
            .control(ClockOptions { bar: bar.clone() }),
    );
    for (index, item) in ITEMS.into_iter().enumerate() {
        items = match item {
            Item::Battery if !battery => items,
            Item::Battery => items.row(row(index).control(Percentage {
                on: bar.battery_percentage,
                enabled: bar.battery,
            })),
            Item::FastUserSwitching => items.row(row(index).control(UserShows {
                shown: bar.fast_user_switching_shows,
                enabled: bar.fast_user_switching,
            })),
            _ => items.row(row(index)),
        };
    }
    let form = Form::new()
        .section(
            Section::new().row(Row::new(tr!("recent-items")).control(RecentItems {
                count: bar.recent_items,
            })),
        )
        .section(items)
        .section(
            Section::new().header(
                VStack::new()
                    .cross_align(Alignment::Start)
                    .spacing(SPACE_1)
                    .child(
                        Text::new(tr!("allow-in-menu-bar")).font(FormStyle::tengen().header_font),
                    )
                    .child(
                        Text::new(tr!("allow-in-menu-bar-description"))
                            .font(FOOTNOTE)
                            .width(Size::fill()),
                    ),
            ),
        );
    Pane::new("menubar", tr!("menu-bar"), Symbol::Switch2, GRAY, form).topic(tr!("clock-options"))
}

fn tile(glyph: Symbol, tint: Rgba) -> SymbolTile {
    let tile = SymbolTile::new(glyph, tint);
    match tint == WHITE {
        true => tile.style(|style| SymbolTileStyle {
            symbol: StateValue::new(ShapeStyle::Color(RED)),
            ..style
        }),
        false => tile,
    }
}

#[derive(PartialEq)]
struct When {
    item: Item,
    current: Shown,
}

impl Component for When {
    fn render(&self) -> impl IntoElement {
        let (item, current) = (self.item, self.current);
        let selection = use_synced(usize::from(current == Shown::Always), move |index| {
            let wanted = [Shown::WhenActive, Shown::Always][index];
            keep(DOMAIN, item.key(), wanted.key())
        });
        PopUpButton::new(item.title(), selection)
            .item(tr!("show-when-active"))
            .item(tr!("always-show"))
            .disabled(current == Shown::Never)
    }
}

#[derive(PartialEq)]
struct UserShows {
    shown: UserShown,
    enabled: bool,
}

impl Component for UserShows {
    fn render(&self) -> impl IntoElement {
        let chosen = UserShown::ALL
            .iter()
            .position(|shown| *shown == self.shown)
            .unwrap_or_default();
        let selection = use_synced(chosen, |index| {
            keep(
                DOMAIN,
                "fast-user-switching-shows",
                UserShown::ALL[index].key(),
            )
        });
        PopUpButton::new(tr!("show-fast-user-switching-as"), selection)
            .item(tr!("full-name"))
            .item(tr!("account-name"))
            .item(tr!("icon"))
            .disabled(!self.enabled)
    }
}

#[derive(PartialEq)]
struct RecentItems {
    count: u8,
}

impl Component for RecentItems {
    fn render(&self) -> impl IntoElement {
        let chosen = RECENT_ITEMS
            .iter()
            .position(|count| *count == self.count)
            .unwrap_or(2);
        let selection = use_synced(chosen, |index| {
            keep(DOMAIN, "recent-items", i64::from(RECENT_ITEMS[index]))
        });
        RECENT_ITEMS.iter().fold(
            PopUpButton::new(tr!("recent-items"), selection),
            |popup, count| match count {
                0 => popup.item(tr!("recent-items-none")),
                _ => popup.item(count.to_string()),
            },
        )
    }
}

#[derive(PartialEq)]
struct Percentage {
    on: bool,
    enabled: bool,
}

impl Component for Percentage {
    fn render(&self) -> impl IntoElement {
        let shown = use_synced(self.on, |on| keep(DOMAIN, "battery-percentage", on));
        rect().child(Checkbox::new(tr!("show-percentage"), shown).disabled(!self.enabled))
    }
}

#[derive(PartialEq)]
struct ClockOptions {
    bar: MenuBar,
}

impl Component for ClockOptions {
    fn render(&self) -> impl IntoElement {
        let clock = self.bar.clone();
        sheet_button(tr!("clock-options-button"), move |mut open| {
            let switch = |key: &'static str, label: &'static str, on: bool| {
                Row::new(label).control(StoredSwitch {
                    domain: DOMAIN,
                    key,
                    label,
                    on,
                })
            };
            let options = Section::new()
                .row(switch(
                    "clock-day-of-week",
                    tr!("show-day-of-week"),
                    clock.clock_day_of_week,
                ))
                .row(switch("clock-date", tr!("show-date"), clock.clock_date))
                .row(switch(
                    "clock-24-hour",
                    tr!("use-24-hour-clock"),
                    clock.clock_24_hour,
                ))
                .row(
                    Row::new(tr!("show-am-pm")).control(
                        StoredSwitch {
                            domain: DOMAIN,
                            key: "clock-am-pm",
                            label: tr!("show-am-pm"),
                            on: clock.clock_am_pm,
                        }
                        .disabled(clock.clock_24_hour),
                    ),
                );
            VStack::new()
                .spacing(SPACE_3)
                .child(Text::new(tr!("clock-options")).font(HEADLINE))
                .child(embedded(Form::new().section(options)))
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .child(Spacer::new())
                        .child(
                            Button::new(tr!("ok"))
                                .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                                .style(ButtonStyle::bordered_prominent)
                                .on_press(move |_| open.set(false)),
                        ),
                )
                .into_element()
        })
    }
}
