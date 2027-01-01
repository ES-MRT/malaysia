use std::rc::Rc;
use std::time::Duration;

use bk::menu::pop_up_tracking;
use bk::prelude::{Animation, with_animation};
use bk::style::text;
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use config::{Enhancements, MenuBar, StageManager};
use ctdesign::{HEADLINE, Rgba};
use design::{
    INDICATOR_STAY_MS, MENUBAR_CAPSULE_ARTWORK_RADIUS, MENUBAR_CAPSULE_CONTENT,
    MENUBAR_CAPSULE_COUNT_GAP, MENUBAR_CAPSULE_GAP, MENUBAR_CAPSULE_INK, MENUBAR_CAPSULE_PADDING_X,
    MENUBAR_CAPSULE_RIM_ACTIVITY, MENUBAR_CAPSULE_RIM_STRONG, MENUBAR_STATUS_ITEM_WIDTH,
    NOTIFICATION_SLIDE_OUT_MS,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use services::bluez::{self, Bluetooth};
use services::bus::{Feed, report, run, use_live};
use services::ferricast::{self, Mirroring};
use services::nm::{self, Nm};
use services::poll::changes_in;
use services::power::{Profiles, Supply};
use services::sound::{self, Volume};
use services::{backlight, ddc};
use torin::prelude::{Alignment, Area, Direction, Size};

use super::activity::{self, Activity, Agent};
use super::agent::{self, AgentControl};
use super::animated::{self, Animated};
use super::controllers::{self, Charged};
use super::game_mode::{self, GameState};
use super::graphics::{self, Graphics};
use super::printing::{self, Printing, Printouts};
use super::recording::{self, Recording, Recordings};
use super::spaces::Spaces;
use super::stage_manager;
use super::timer::{self, TimerPanel};
use super::tray::{self, TrayItem, Twin};
use super::{power_source, vpn};
use crate::control_center;
use crate::control_center::{
    ControlCenter, Feeds, Module, ModulePanel, SoundPanel, module_panel_size, sound_panel_size,
};
use crate::localize::tr;
use crate::shared::feeds::mpris::{self, Playing};
use crate::shared::feeds::timer::{start_timer, timer_changes};
use crate::shared::look::glyph::Glyph;
use crate::shared::orders;
use crate::shared::player::now_playing::{self, NowPlaying};
use crate::shared::player::waveform::{WAVEFORM_WIDTH, Waveform};
use crate::shared::status::capture::Capturing;
use crate::shared::status::focuses::FocusOn;
use crate::shared::status::item::{
    Dismissed, Opened, Opener, StatusItem, capsule_item_width, item_width, label_width, panel,
};
use crate::shared::status::menu::{Row, StatusMenu, menu_size};
use crate::shared::status::sound::{speaker_glyph, volume_keys};
use crate::shared::status::{battery, capsule, capture, focuses, sound_enhancements, users, wifi};

const ACTIVITY: &[u8] = include_bytes!("symbols/bar-activity.svg");
const GAME_MODE: &[u8] = include_bytes!("symbols/bar-game-mode.svg");
const VPN: &[u8] = include_bytes!("symbols/bar-vpn.svg");
const NOW_PLAYING: &[u8] = include_bytes!("symbols/bar-now-playing.svg");
const HAIBARA: &[u8] = include_bytes!("symbols/bar-haibara.svg");
const TIMER: &[u8] = include_bytes!("symbols/bar-timer.svg");
const ADD_PAGE: &[u8] = include_bytes!("symbols/bar-add-page.svg");
const RECORDING: &[u8] = include_bytes!("symbols/bar-recording.svg");
const TICK: Duration = Duration::from_secs(1);
const INDICATOR_STAY: Duration = Duration::from_millis(INDICATOR_STAY_MS);
const INDICATOR_FADE: Animation = Animation::Ease {
    duration_ms: NOTIFICATION_SLIDE_OUT_MS,
};

#[derive(PartialEq)]
pub(super) struct Extras {
    pub(super) menu_bar: State<MenuBar>,
    pub(super) opened: Opened,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
    pub(super) bar_luma: Option<f32>,
    pub(super) room: f32,
    pub(super) display: String,
}

pub(super) fn menu(live_rows: impl Fn() -> Vec<Row> + 'static) -> Opener {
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

#[derive(Clone, Default, PartialEq)]
struct Lit {
    display: bool,
    keyboard: bool,
}

fn lit() -> Lit {
    Lit {
        display: backlight::display().is_some(),
        keyboard: backlight::keyboard().is_some(),
    }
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
        let focus = use_live::<FocusOn>();
        let agent_control = use_live::<AgentControl>();
        let agents = use_live::<Vec<Agent>>();
        let capturing = use_live::<Capturing>();
        let game_mode = use_live::<GameState>();
        let enhancements = use_live::<Enhancements>();
        let mirroring = use_live::<Mirroring>();
        let printing = use_live::<Printing>();
        let filmed = use_live::<Vec<Recording>>();
        let charged = use_live::<Vec<Charged>>();
        let backlit = use_live::<Lit>();
        let animated = use_live::<Option<Animated>>();
        let spaces = use_live::<Spaces>();
        let stage = use_live::<StageManager>();
        let others_shown = use_state(|| false);
        let summoned = use_state(|| None::<String>);
        let summoned_to_edit = use_state(|| true);
        let edited = use_state(|| None::<usize>);
        let layout = control_center::use_layout();
        let timer_left = use_state(crate::shared::feeds::timer::timer_left);
        use_hook(move || {
            spawn(async move {
                let mut requests = control_center::edit_requests();
                while let Some(editing) = requests.next().await {
                    let (mut summoned, mut summoned_to_edit) = (summoned, summoned_to_edit);
                    summoned_to_edit.set(editing);
                    summoned.set(Some(page_id(0)));
                }
            })
        });
        use_hook(move || {
            spawn(async move {
                let mut changes = timer_changes();
                let mut timer_left = timer_left;
                loop {
                    let left = crate::shared::feeds::timer::timer_left();
                    let tick = match left {
                        Some(1..) => async_io::Timer::after(TICK),
                        _ => async_io::Timer::never(),
                    };
                    timer_left.set_if_modified(left);
                    select(changes.next(), tick).await;
                }
            })
        });
        let mut volume_shown = use_state(|| None);
        use_hook(move || {
            spawn(async move {
                let mut pressed = volume_keys();
                while let Some(volume) = pressed.next().await {
                    with_animation(INDICATOR_FADE, || volume_shown.set(Some(volume)));
                    while let Either::Left((Some(volume), _)) =
                        select(pressed.next(), async_io::Timer::after(INDICATOR_STAY)).await
                    {
                        volume_shown.set(Some(volume));
                    }
                    with_animation(INDICATOR_FADE, || volume_shown.set(None));
                }
            })
        });
        use_hook(move || {
            nm.start(nm::watch);
            bluetooth.start(bluez::watch);
            power_source::start(supply, profiles);
            playing.start(mpris::watch);
            if let Some(recordings) = recording.listen() {
                volume.start(move |volumes| sound::watch(volumes, recordings));
            }
            trayed.start(tray::watch);
            focus.start(focuses::watch);
            stage.start(stage_manager::watch);
            agent_control.start(agent::watch);
            agents.start(activity::watch);
            capturing.start(capture::watch);
            game_mode.start(game_mode::watch);
            enhancements.start(sound_enhancements::watch);
            if ferricast::receives_from_login() {
                mirroring.start(ferricast::watch);
            }
            printing.start(printing::watch);
            filmed.start(recording::watch);
            charged.start_awaited(controllers::follow, controllers::charged);
            backlit.start_awaited(
                || changes_in(config::runtime_path("").into_iter().collect()),
                {
                    let mut find_monitors = ddc::finder();
                    move || {
                        find_monitors();
                        lit()
                    }
                },
            );
            animated.start_awaited(|| changes_in(animated::folders()), animated::in_use);
        });
        let feeds = Feeds {
            nm,
            bluetooth,
            playing,
            volume,
            focus,
            supply,
            profiles,
            recording,
            capturing,
            enhancements,
            mirroring,
            stage,
        };
        let Extras {
            menu_bar,
            opened,
            ink,
            pill,
            bar_luma,
            room,
            ..
        } = *self;
        let backlit = ready(&backlit.feed.read());
        let animated_part = use_state(|| None);
        let user_shown = use_memo(move || users::shown(menu_bar.read().fast_user_switching_shows));
        let other_captures = use_memo(move || {
            let capturing = ready(&capturing.feed.read()).0;
            recording::others(&capturing, ready(&filmed.feed.read()).len())
        });
        let uses = use_memo(move || {
            let controlled = matches!(&*agent_control.feed.read(), Feed::Ready(AgentControl(true)));
            activity::uses(
                &ready(&recording.feed.read()),
                &other_captures.read(),
                controlled,
                &ready(&agents.feed.read()),
            )
        });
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
                    summoned: None,
                    capsule: None,
                    open,
                }
                .into_element()
            };
        let capsule_item =
            |id: &str, alt: &str, content: Rect, width: f32, rim: Rgba, open: Opener| {
                let content = content
                    .direction(Direction::Horizontal)
                    .cross_align(Alignment::Center)
                    .into_element();
                StatusItem {
                    id: id.to_owned(),
                    glyph: None,
                    label: None,
                    alt: alt.to_owned(),
                    ink,
                    pill,
                    opened,
                    switches_on_hover: true,
                    summoned: None,
                    capsule: Some((
                        content,
                        width + 2.0 * MENUBAR_CAPSULE_PADDING_X,
                        capsule::rim(bar_luma, rim),
                    )),
                    open,
                }
                .into_element()
            };
        let mut capsules = Vec::new();
        let mut capsules_width = 0.0;
        if let Feed::Ready(shown) = &*filmed.feed.read()
            && let Some((width, content)) = recording::compact(shown)
        {
            capsules_width += capsule_item_width(width + 2.0 * MENUBAR_CAPSULE_PADDING_X);
            capsules.push(capsule_item(
                "recording",
                tr!("cc-screen-recording"),
                content,
                width,
                MENUBAR_CAPSULE_RIM_STRONG,
                Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                    let size = activity::panel_size(ready(&filmed.feed.peek()).len());
                    let area = capsule::under(item, size.0);
                    let content = AppComponent::new(Recordings { area, live: filmed });
                    Some(panel(area, size, dismissed, content, false))
                }),
            ));
        }
        let used = uses.read().len();
        if used > 0 {
            let count = used.to_string();
            let width =
                MENUBAR_CAPSULE_CONTENT + MENUBAR_CAPSULE_COUNT_GAP + label_width(&count, HEADLINE);
            capsules_width += capsule_item_width(width + 2.0 * MENUBAR_CAPSULE_PADDING_X);
            capsules.push(capsule_item(
                "activity",
                tr!("activity"),
                rect()
                    .spacing(MENUBAR_CAPSULE_COUNT_GAP)
                    .child(
                        Image::data(ACTIVITY)
                            .rendering_mode(TemplateRenderingMode::Template)
                            .size(MENUBAR_CAPSULE_CONTENT)
                            .color(Rgba {
                                a: 1.0,
                                ..MENUBAR_CAPSULE_RIM_ACTIVITY
                            }),
                    )
                    .child(text(count, HEADLINE, MENUBAR_CAPSULE_INK)),
                width,
                MENUBAR_CAPSULE_RIM_ACTIVITY,
                Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                    let size = activity::panel_size(uses.peek().len());
                    let area = capsule::under(item, size.0);
                    let content = AppComponent::new(Activity { area, uses });
                    Some(panel(area, size, dismissed, content, false))
                }),
            ));
        }
        if let Feed::Ready(shown) = &*printing.feed.read()
            && let Some((alt, content)) = printing::compact(shown)
        {
            let width = printing::COMPACT_WIDTH;
            capsules_width += capsule_item_width(width + 2.0 * MENUBAR_CAPSULE_PADDING_X);
            capsules.push(capsule_item(
                "printing",
                alt,
                content,
                width,
                MENUBAR_CAPSULE_RIM_STRONG,
                Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                    let rows = ready(&printing.feed.peek()).jobs.len();
                    let size = activity::panel_size(rows);
                    let area = capsule::under(item, size.0);
                    let content = AppComponent::new(Printouts {
                        area,
                        live: printing,
                    });
                    Some(panel(area, size, dismissed, content, false))
                }),
            ));
        }
        let left = *timer_left.read();
        if let Some(left) = left
            && shows.timer.shows(true)
        {
            let (width, content) = timer::compact(left);
            capsules_width += capsule_item_width(width + 2.0 * MENUBAR_CAPSULE_PADDING_X);
            capsules.push(capsule_item(
                "timer",
                tr!("cc-timer"),
                content,
                width,
                MENUBAR_CAPSULE_RIM_STRONG,
                Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                    let area = capsule::under(item, timer::PANEL_SIZE.0);
                    let content = AppComponent::new(TimerPanel { left: timer_left });
                    Some(panel(area, timer::PANEL_SIZE, dismissed, content, false))
                }),
            ));
        }
        let now_playing = Callback::new(move |(item, dismissed): (Area, Dismissed)| {
            let size = now_playing::panel_size();
            let area = capsule::under(item, size.0);
            let content = AppComponent::new(NowPlaying {
                area,
                live: playing,
            });
            Some(panel(area, size, dismissed, content, false))
        });
        let player = match &*playing.feed.read() {
            Feed::Ready(playing) => Some(playing.clone()),
            _ => None,
        };
        if let Some(playing) = &player
            && shows.now_playing.shows(true)
        {
            let width = MENUBAR_CAPSULE_CONTENT + MENUBAR_CAPSULE_GAP + WAVEFORM_WIDTH;
            capsules_width += capsule_item_width(width + 2.0 * MENUBAR_CAPSULE_PADDING_X);
            capsules.push(capsule_item(
                "now-playing",
                tr!("now-playing"),
                rect()
                    .spacing(MENUBAR_CAPSULE_GAP)
                    .child(match now_playing::picture(playing) {
                        Some(_) => now_playing::artwork(
                            playing,
                            MENUBAR_CAPSULE_CONTENT,
                            MENUBAR_CAPSULE_ARTWORK_RADIUS,
                        ),
                        None => Image::system(Symbol::MusicNote)
                            .size(MENUBAR_CAPSULE_CONTENT)
                            .color(MENUBAR_CAPSULE_INK)
                            .into_element(),
                    })
                    .child(Waveform {
                        playing: playing.playing,
                        artwork: playing.artwork.clone(),
                        ink: MENUBAR_CAPSULE_INK,
                    }),
                width,
                MENUBAR_CAPSULE_RIM_STRONG,
                now_playing.clone(),
            ));
        }
        let bar = |svg: &'static [u8]| Some(Glyph::Bar(Bytes::from_static(svg)));
        let mut items = Vec::new();
        let mut widened = 0.0;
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
        if backlit.display && shows.display.shows(false) {
            items.push(item(
                "display",
                Some(Glyph::Symbol(Symbol::Display)),
                None,
                tr!("display"),
                module(feeds, || backlight::display().map(Module::Display)),
            ));
        }
        if shows.keyboard_brightness && backlit.keyboard {
            items.push(item(
                "keyboard-brightness",
                Some(Glyph::Symbol(Symbol::LightMax)),
                None,
                tr!("keyboard-brightness"),
                module(feeds, || backlight::keyboard().map(Module::Keyboard)),
            ));
        }
        if let Feed::Ready(level) = &*volume.feed.read()
            && shows.sound.shows(level.playing)
        {
            items.push(item(
                "sound",
                Some(Glyph::Bar(speaker_glyph(*level).into_bytes().into())),
                None,
                tr!("sound"),
                Callback::new(move |(area, dismissed): (Area, Dismissed)| {
                    let outputs = sound::outputs();
                    let size = sound_panel_size(feeds, &outputs);
                    let content = AppComponent::new(SoundPanel {
                        area,
                        feeds,
                        outputs,
                    });
                    Some(panel(area, size, dismissed, content, false))
                }),
            ));
        }
        if let Feed::Ready(FocusOn(on)) = *focus.feed.read()
            && shows.focus.shows(on.is_some())
        {
            items.push(item(
                "focus",
                on.map(focuses::glyph)
                    .or(Some(Glyph::Idle(Symbol::MoonFill))),
                None,
                tr!("focus"),
                menu(move || match &*focus.feed.read() {
                    Feed::Ready(on) => focuses::rows(*on),
                    _ => Vec::new(),
                }),
            ));
        }
        if matches!(&*game_mode.feed.read(), Feed::Ready(state) if state.shown()) {
            items.push(item(
                "game-mode",
                bar(GAME_MODE),
                None,
                tr!("game-mode"),
                menu(move || match &*game_mode.feed.read() {
                    Feed::Ready(state) => game_mode::rows(state),
                    _ => Vec::new(),
                }),
            ));
        }
        if shows.wallpaper && matches!(&*animated.feed.read(), Feed::Ready(Some(_))) {
            let live_menu = menu(move || match &*animated.feed.read() {
                Feed::Ready(Some(shown)) => animated::rows(shown, animated_part),
                _ => Vec::new(),
            });
            items.push(item(
                "wallpaper",
                Some(Glyph::Symbol(Symbol::Photo)),
                None,
                tr!("animated-wallpaper"),
                Callback::new(move |at| {
                    let mut unfolded = animated_part;
                    unfolded.set(None);
                    live_menu.call(at)
                }),
            ));
        }
        if bluetooth_shown {
            items.push(item(
                "bluetooth",
                Some(Glyph::Symbol(Symbol::Bluetooth)),
                None,
                tr!("bluetooth"),
                menu(move || match &*bluetooth.feed.read() {
                    Feed::Ready(shown) => crate::shared::status::bluetooth::rows(shown),
                    _ => Vec::new(),
                }),
            ));
        }
        if let Some(glyph) = controllers::glyph(&ready(&charged.feed.read())) {
            items.push(item(
                "game-controllers",
                Some(glyph),
                None,
                tr!("pane-game-controllers"),
                menu(move || controllers::rows(&ready(&charged.feed.read()))),
            ));
        }
        if let Feed::Ready(shown) = &*supply.feed.read()
            && shown.battery.is_some()
            && shows.battery
        {
            items.push(item(
                "battery",
                battery::in_bar(shown, &profiles.feed.read(), ink, shows.battery_percentage),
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
        if player.is_none() && shows.now_playing.shows(false) {
            items.push(item(
                "now-playing",
                bar(NOW_PLAYING),
                None,
                tr!("now-playing"),
                now_playing,
            ));
        }
        if left.is_none() && shows.timer.shows(false) {
            items.push(item(
                "timer",
                bar(TIMER),
                None,
                tr!("cc-timer"),
                Callback::new(|_| {
                    start_timer();
                    None
                }),
            ));
        }
        if shows.graphics {
            widened += item_width(Some(graphics::WIDEST), true) - MENUBAR_STATUS_ITEM_WIDTH;
            items.push(Graphics { opened, ink, pill }.into_element());
        }
        if shows.fast_user_switching {
            let (label, glyph) = user_shown.read().clone();
            widened += item_width(label.as_deref(), glyph.is_some()) - MENUBAR_STATUS_ITEM_WIDTH;
            items.push(item(
                "fast-user-switching",
                glyph,
                label,
                tr!("fast-user-switching"),
                menu(users::rows),
            ));
        }
        if shows.haibara {
            items.push(haibara(opened, ink, pill).into_element());
        }
        if shows.tiling
            && let Feed::Ready(shown) = &*spaces.feed.read()
            && let Some((glyph, alt)) = shown.symbol(&self.display)
        {
            let display = self.display.clone();
            items.push(item(
                "tiling",
                Some(glyph),
                None,
                &alt,
                menu(move || match &*spaces.feed.read() {
                    Feed::Ready(shown) => shown.rows(&display),
                    _ => Vec::new(),
                }),
            ));
        }
        if shows.stage_manager {
            items.push(item(
                "stage-manager",
                Some(Glyph::Layered(Symbol::SquaresLeadingRectangle)),
                None,
                tr!("cc-stage-manager"),
                menu(move || stage_manager::rows(ready(&stage.feed.read()))),
            ));
        }
        let volume_over_controls = volume_shown
            .read()
            .filter(|volume| !shows.sound.shows(volume.playing))
            .map(|volume| Glyph::Bar(speaker_glyph(volume).into_bytes().into()));
        let page_item = |page: usize| {
            let id = page_id(page);
            let summoned_here = id.clone();
            StatusItem {
                id,
                glyph: volume_over_controls
                    .clone()
                    .filter(|_| page == 0)
                    .or(Some(Glyph::Symbol(Symbol::Switch2))),
                label: None,
                alt: match page {
                    0 => tr!("control-center").to_owned(),
                    page => tr!("cc-page", page = (page + 1).to_string()),
                },
                ink,
                pill,
                opened,
                switches_on_hover: true,
                summoned: Some(summoned),
                capsule: None,
                open: Callback::new(move |(item, dismissed): (Area, Dismissed)| {
                    mirroring.start(ferricast::watch);
                    let editing = summoned.peek().as_ref() == Some(&summoned_here)
                        && *summoned_to_edit.peek();
                    let mut summoned_to_edit = summoned_to_edit;
                    summoned_to_edit.set(true);
                    let area = control_center::anchored(item, bar_width);
                    let size = control_center::panel_size(
                        layout.peek().page(page),
                        control_center::recorded(feeds),
                    );
                    let content = AppComponent::new(ControlCenter {
                        area,
                        bar_width,
                        feeds,
                        backlight: backlight::display(),
                        editing,
                        page,
                        layout,
                        edited,
                    });
                    Some(panel(area, size, dismissed, content, true))
                }),
            }
            .into_element()
        };
        let pages = layout.read().pages.len();
        items.extend((1..=pages).filter_map(|page| {
            let shown = !layout.read().page(page).is_empty()
                || *edited.read() == Some(page)
                || summoned.read().as_ref() == Some(&page_id(page));
            shown.then(|| page_item(page))
        }));
        if edited.read().is_some() {
            items.push(add_page(opened, ink, pill, layout, summoned).into_element());
        }
        if !other_captures.read().is_empty() {
            items.push(
                StatusItem {
                    id: "screen-recording".to_owned(),
                    glyph: bar(RECORDING),
                    label: None,
                    alt: tr!("stop-recording").to_owned(),
                    ink,
                    pill,
                    opened,
                    switches_on_hover: false,
                    summoned: None,
                    capsule: None,
                    open: Callback::new(|_| {
                        capture::stop();
                        None
                    }),
                }
                .into_element(),
            );
        }
        items.push(page_item(0));
        items.drain(..hidden_items(room - widened - capsules_width, items.len()));
        rect()
            .height(Size::fill())
            .direction(Direction::Horizontal)
            .children(capsules)
            .children(items)
    }
}

fn ready<T: Clone + Default>(feed: &Feed<T>) -> T {
    match feed {
        Feed::Ready(shown) => shown.clone(),
        _ => T::default(),
    }
}

fn module(feeds: Feeds, read: impl Fn() -> Option<Module> + 'static) -> Opener {
    Callback::new(move |(area, dismissed): (Area, Dismissed)| {
        let module = read()?;
        let size = module_panel_size(&module);
        let content = AppComponent::new(ModulePanel {
            area,
            feeds,
            module,
        });
        Some(panel(area, size, dismissed, content, false))
    })
}

fn page_id(page: usize) -> String {
    match page {
        0 => "control-center".to_owned(),
        page => format!("control-center-{page}"),
    }
}

fn add_page(
    opened: Opened,
    ink: Rgba,
    pill: Rgba,
    mut layout: State<config::ControlCenter>,
    mut summoned: State<Option<String>>,
) -> StatusItem {
    StatusItem {
        id: "cc-add-page".to_owned(),
        glyph: Some(Glyph::Wide(ADD_PAGE)),
        label: None,
        alt: tr!("cc-add-page").to_owned(),
        ink,
        pill,
        opened,
        switches_on_hover: false,
        summoned: None,
        capsule: None,
        open: Callback::new(move |_| {
            let mut added = config::ControlCenter::load();
            match added.add_page() {
                Ok(page) => {
                    summoned.set(Some(page_id(page)));
                    layout.set(added);
                }
                Err(error) => eprintln!("the Control Center page was not added: {error}"),
            }
            None
        }),
    }
}

fn hidden_items(room: f32, items: usize) -> usize {
    let fitting = (room / MENUBAR_STATUS_ITEM_WIDTH).floor() as usize;
    items.saturating_sub(fitting).min(items.saturating_sub(1))
}

fn haibara(opened: Opened, ink: Rgba, pill: Rgba) -> StatusItem {
    StatusItem {
        id: "haibara".to_owned(),
        glyph: Some(Glyph::Bar(Bytes::from_static(HAIBARA))),
        label: None,
        alt: tr!("haibara").to_owned(),
        ink,
        pill,
        opened,
        switches_on_hover: false,
        summoned: None,
        capsule: None,
        open: Callback::new(|_| {
            std::thread::spawn(|| {
                if let Err(error) = orders::HAIBARA.call("Toggle", &()) {
                    eprintln!("Haibara did not open: {error}");
                }
            });
            None
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::hidden_items;
    use design::MENUBAR_STATUS_ITEM_WIDTH;

    #[test]
    fn items_hide_from_the_left_and_control_center_never_hides() {
        let room = 5.5 * MENUBAR_STATUS_ITEM_WIDTH;
        assert_eq!(hidden_items(f32::INFINITY, 7), 0);
        assert_eq!(hidden_items(room, 7), 2);
        assert_eq!(hidden_items(room, 9), 4);
        assert_eq!(hidden_items(0.0, 9), 8);
    }
}
