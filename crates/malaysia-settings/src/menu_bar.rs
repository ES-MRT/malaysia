use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::sidebar::SymbolTile;
use ctdesign::{Rgba, SETTINGS};
use malaysia_config::{MenuBar, Shown, UserShown};

use crate::controls::{BLUE, GRAY, GREEN, INDIGO, ORANGE, RED, StoredSwitch, WHITE, embedded};
use crate::localize::tr;

const DOMAIN: &str = "menubar";
const ILLUSTRATION: &[u8] = include_bytes!("symbols/menu-bar-controls.svg");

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
}

const ITEMS: [Item; 12] = [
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
        }
    }

    fn tile(self) -> (Symbol, Rgba) {
        match self {
            Item::Haibara => (Symbol::MagnifyingGlass, BLUE),
            Item::Wifi => (Symbol::Wifi, BLUE),
            Item::Bluetooth => (Symbol::Bluetooth, BLUE),
            Item::Vpn => (Symbol::Vpn, BLUE),
            Item::Battery => (Symbol::Battery, GREEN),
            Item::Focus => (Symbol::Moon, INDIGO),
            Item::Display => (Symbol::SunMaxFill, BLUE),
            Item::KeyboardBrightness => (Symbol::Keyboard, GRAY),
            Item::Sound => (Symbol::SpeakerWave, RED),
            Item::NowPlaying => (Symbol::Waveform, WHITE),
            Item::FastUserSwitching => (Symbol::PersonCropCircle, GRAY),
            Item::Timer => (Symbol::Timer, ORANGE),
        }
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
        }
    }

    fn shown(self, bar: &MenuBar) -> bool {
        match self.setting(&mut bar.clone()) {
            Setting::Switch(on) => *on,
            Setting::When(shown) => *shown != Shown::Never,
        }
    }

    fn show(self, bar: &mut MenuBar, on: bool) {
        let stored = match self.setting(bar) {
            Setting::Switch(shown) => {
                *shown = on;
                malaysia_config::store(DOMAIN, self.key(), on)
            }
            Setting::When(shown) => {
                *shown = if on { Shown::WhenActive } else { Shown::Never };
                malaysia_config::store(DOMAIN, self.key(), shown.key())
            }
        };
        if let Err(error) = stored {
            eprintln!("{} was not saved: {error}", self.key());
        }
    }
}

pub fn pane(battery: bool) -> Pane {
    let bar = use_state(MenuBar::load);
    let checks = ITEMS.map(|item| use_state(|| item.shown(&bar.peek())));
    use_side_effect(move || {
        let mut bar = bar;
        for (item, check) in ITEMS.into_iter().zip(checks) {
            let on = *check.read();
            if on != item.shown(&bar.peek()) {
                item.show(&mut bar.write(), on);
            }
        }
    });
    let row = |index: usize| {
        let item = ITEMS[index];
        let (glyph, tint) = item.tile();
        let row = Row::new(item.title())
            .check(Some(checks[index]))
            .icon(tile(glyph, tint));
        match item.setting(&mut bar.peek().clone()) {
            Setting::When(_) => row.control(When { bar, item }),
            Setting::Switch(_) => row,
        }
    };
    let mut items = Section::new().row(
        Row::new(tr!("clock"))
            .check(None)
            .icon(tile(Symbol::Clock, GRAY))
            .control(ClockOptions { bar }),
    );
    for (index, item) in ITEMS.into_iter().enumerate() {
        items = match item {
            Item::Battery if !battery => items,
            Item::Battery => items.row(row(index).control(Percentage { bar })),
            Item::FastUserSwitching => items.row(row(index).control(UserShows { bar })),
            _ => items.row(row(index)),
        };
    }
    let form = Form::new()
        .section(Section::new().illustration(Intro))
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
    bar: State<MenuBar>,
    item: Item,
}

impl Component for When {
    fn render(&self) -> impl IntoElement {
        let (bar, item) = (self.bar, self.item);
        let current = match item.setting(&mut bar.read().clone()) {
            Setting::When(shown) => *shown,
            Setting::Switch(_) => Shown::WhenActive,
        };
        let chosen = usize::from(current == Shown::Always);
        let selection = use_state(|| chosen);
        let mut last = use_state(|| current);
        if *last.peek() != current {
            last.set(current);
            if current != Shown::Never {
                let mut selection = selection;
                selection.set(chosen);
            }
        }
        use_side_effect(move || {
            let wanted = match *selection.read() {
                1 => Shown::Always,
                _ => Shown::WhenActive,
            };
            let mut bar = bar;
            let mut stored = bar.peek().clone();
            if let Setting::When(shown) = item.setting(&mut stored)
                && *shown != Shown::Never
                && *shown != wanted
            {
                *shown = wanted;
                bar.set(stored);
                if let Err(error) = malaysia_config::store(DOMAIN, item.key(), wanted.key()) {
                    eprintln!("{} was not saved: {error}", item.key());
                }
            }
        });
        PopUpButton::new(item.title(), selection)
            .item(tr!("show-when-active"))
            .item(tr!("always-show"))
            .disabled(current == Shown::Never)
    }
}

#[derive(PartialEq)]
struct UserShows {
    bar: State<MenuBar>,
}

impl Component for UserShows {
    fn render(&self) -> impl IntoElement {
        let bar = self.bar;
        let selection = use_state(|| {
            UserShown::ALL
                .iter()
                .position(|shown| *shown == bar.peek().fast_user_switching_shows)
                .unwrap_or_default()
        });
        use_side_effect(move || {
            let wanted = UserShown::ALL[*selection.read()];
            let mut bar = bar;
            if bar.peek().fast_user_switching_shows != wanted {
                bar.write().fast_user_switching_shows = wanted;
                if let Err(error) =
                    malaysia_config::store(DOMAIN, "fast-user-switching-shows", wanted.key())
                {
                    eprintln!("fast-user-switching-shows was not saved: {error}");
                }
            }
        });
        PopUpButton::new(tr!("show-fast-user-switching-as"), selection)
            .item(tr!("full-name"))
            .item(tr!("account-name"))
            .item(tr!("icon"))
            .disabled(!bar.read().fast_user_switching)
    }
}

#[derive(PartialEq)]
struct Percentage {
    bar: State<MenuBar>,
}

impl Component for Percentage {
    fn render(&self) -> impl IntoElement {
        let bar = self.bar;
        let shown = use_state(|| bar.peek().battery_percentage);
        use_side_effect(move || {
            let wanted = *shown.read();
            let mut bar = bar;
            if bar.peek().battery_percentage != wanted {
                bar.write().battery_percentage = wanted;
                if let Err(error) = malaysia_config::store(DOMAIN, "battery-percentage", wanted) {
                    eprintln!("battery-percentage was not saved: {error}");
                }
            }
        });
        rect().child(Checkbox::new(tr!("show-percentage"), shown).disabled(!bar.read().battery))
    }
}

#[derive(PartialEq)]
struct ClockOptions {
    bar: State<MenuBar>,
}

impl Component for ClockOptions {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let clock = self.bar.peek().clone();
        rect()
            .child(Button::new(tr!("clock-options-button")).on_press(move |_| open.set(true)))
            .sheet(open, move || {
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
                    .row(switch("clock-am-pm", tr!("show-am-pm"), clock.clock_am_pm));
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
                                    .style(ButtonStyle::bordered_prominent)
                                    .on_press(move |_| open.set(false)),
                            ),
                    )
                    .into_element()
            })
    }
}

#[derive(PartialEq)]
struct Intro;

impl Component for Intro {
    fn render(&self) -> impl IntoElement {
        HStack::new()
            .width(Size::fill())
            .spacing(SPACE_3)
            .cross_align(Alignment::Center)
            .child(
                VStack::new()
                    .width(Size::flex(1.0))
                    .cross_align(Alignment::Start)
                    .spacing(SPACE_2)
                    .child(
                        Text::new(tr!("menu-bar-description"))
                            .font(SUBHEADLINE)
                            .width(Size::fill()),
                    )
                    .child(Button::new(tr!("add-controls")).on_press(|_| {
                        std::thread::spawn(edit_controls);
                    })),
            )
            .child(
                Image::data(ILLUSTRATION)
                    .rendering_mode(TemplateRenderingMode::Template)
                    .frame(SETTINGS.form_illustration[0], SETTINGS.form_illustration[1]),
            )
            .padding(SPACE_3)
    }
}

fn edit_controls() {
    let called = zbus::blocking::Connection::session().and_then(|bus| {
        bus.call_method(
            Some("org.malaysia.SystemMenu"),
            "/org/malaysia/SystemMenu",
            Some("org.malaysia.SystemMenu"),
            "EditControls",
            &(),
        )
        .map(drop)
    });
    if let Err(error) = called {
        eprintln!("Control Center did not open to edit its controls: {error}");
    }
}
