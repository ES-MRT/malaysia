mod activity;
mod agent;
mod animated;
mod app_menu;
pub(crate) mod battery;
mod bluetooth;
pub(crate) mod bus;
mod capsule;
mod capture;
pub(crate) mod clock;
pub(crate) mod control_center;
mod controllers;
mod extras;
pub(crate) mod fast_user;
mod focus;
pub(crate) mod focuses;
mod game_mode;
mod graphics;
pub(crate) mod greeting;
mod gtk;
mod help;
pub(crate) mod ink;
mod items;
mod keys;
mod mirroring;
pub(crate) mod mpris;
pub(crate) mod music;
pub(crate) mod now_playing;
mod power_source;
pub(crate) mod printing;
mod recents;
mod recording;
mod registrar;
pub(crate) mod sound;
mod sound_enhancements;
mod status;
pub(crate) mod status_menu;
pub(crate) mod system_menu;
mod timer;
mod title;
pub(crate) mod tray;
mod vpn;
pub(crate) mod waveform;
pub(crate) mod wifi;
mod window;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use bk::menu::{MenuItem, measure_text_weight};
use bk::platform::RunError;
use bk::style::text;
use bk::theme::{color, resolved};
use config::{Action, Change, Keyboard, MenuBar};
use ctappearance::desktop_entry::DesktopEntry;
use ctdesign::{BODY, Font, HEADLINE, MENUBAR_HEIGHT, Rgba};
use design::{
    DESKTOP_SHADE, MENUBAR_CLOCK_LIFT, MENUBAR_CLOCK_TRACKING, MENUBAR_INSET_X,
    MENUBAR_ITEM_PADDING_X, MENUBAR_LARGE_TEXT, MENUBAR_TITLE_OPEN_OVER_DARK, shell_palette,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::{App as DesktopApp, SETTINGS};
use crate::layer::{self, Followed, Strip, StripHandle};
use crate::toplevels::{Toplevel, app_windows, hide_app, hide_others};
use app_menu::{
    ABOUT_APP, HIDE_APP, HIDE_OTHERS, QUIT_APP, SHOW_ALL, active_id, app_named, keyed_items,
    standard_items, titled,
};
use bus::{Request, use_app_menus};
use clock::use_clock;
use extras::Extras;
pub use focus::{GtkAddress, MenuAddress};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use greeting::{Greeting, Minimal};
use gtk::GTK_ACTION;
use ink::ink_over_wallpaper;
use limitless::client::arrange::limitless_arrange_v1::limitless_arrange_v1::LimitlessArrangeV1;
use limitless::client::expansion::limitless_expansion_v1::limitless_expansion_v1::LimitlessExpansionV1;
use services::bus::{Feed, use_live};
use system_menu::{
    choose_system, open_shell, system_items, take_shortcuts, use_allowed, use_recent_apps,
};
use title::{Heading, Title, kept_titles, lit_pill};
use wayland_client::protocol::wl_seat::WlSeat;
use window::{BRING_ALL_TO_FRONT, CLOSE_WINDOW, WINDOW};

const ITEM_PADDING: Gaps = Gaps::new_symmetric(0.0, MENUBAR_ITEM_PADDING_X);

struct Requests<T>(Mutex<Vec<UnboundedSender<T>>>);

impl<T> Requests<T> {
    const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    fn receiver(&self) -> UnboundedReceiver<T> {
        let (sender, receiver) = unbounded();
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.push(sender);
        receiver
    }

    fn send(&self, request: T) {
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.retain(|sender| !sender.is_closed());
        if let Some(newest) = senders.last() {
            let _ = newest.unbounded_send(request);
        }
    }

    fn send_all(&self, request: T)
    where
        T: Clone,
    {
        let mut senders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        senders.retain(|sender| sender.unbounded_send(request.clone()).is_ok());
    }
}

pub fn run() -> Result<(), RunError> {
    crate::print::portal::start();
    let strip = Strip {
        namespace: "menubar",
        layer: Layer::Top,
        anchor: Anchor::Top | Anchor::Left | Anchor::Right,
        size: (0, MENUBAR_HEIGHT as u32),
        exclusive_zone: MENUBAR_HEIGHT,
        keyboard: KeyboardInteractivity::OnDemand,
        plate: None,
        glass: false,
    };
    layer::run_on_every_output(strip, |followed, strip| {
        let _ = control_center::EXPANSION.set(strip.expansion.clone());
        AppComponent::new(Bar {
            followed,
            strip: strip.clone(),
            over_full_screen: strip.over_full_screen,
            over_windows: strip.over_windows,
            arrange: strip.arrange,
            expansion: strip.expansion,
            seat: strip.seat,
        })
    })
}

struct Bar {
    followed: Followed,
    strip: StripHandle,
    over_full_screen: State<bool>,
    over_windows: State<bool>,
    arrange: Option<LimitlessArrangeV1>,
    expansion: Option<LimitlessExpansionV1>,
    seat: WlSeat,
}

impl App for Bar {
    fn render(&self) -> impl IntoElement {
        let greeting = use_live::<Greeting>();
        use_hook(move || greeting.start(greeting::watch));
        let toplevels = self.followed.toplevels;
        let (shown, requests) = use_app_menus(
            self.followed.menu,
            self.followed.gtk,
            self.followed.pid,
            toplevels,
        );
        let names = use_hook(|| Rc::new(RefCell::new(HashMap::new())));
        let query = use_state(String::new);
        let current_menus = Callback::new(move |_| {
            let shown = shown.read().clone();
            let app_id = match shown.app_id.is_empty() {
                true => active_id(&toplevels.read()),
                false => shown.app_id.clone(),
            };
            let app = app_named(&app_id, &names);
            let windows = app.as_ref().map_or_else(Vec::new, |app| {
                window::window_items(&toplevels.read(), &app.id, &app.name)
            });
            let menus = match app {
                Some(app) if !shown.own => titled(app, Vec::new()),
                Some(app) => titled(app, shown.menus),
                _ => shown.menus,
            };
            help::with_help_menu(window::with_window_menu(menus, windows), &query.read())
        });
        let menus = current_menus.call(());
        let searching = use_hook(|| Rc::new(Cell::new(false)));
        {
            let requests = requests.clone();
            use_side_effect(move || {
                let typed = !query.read().trim().is_empty();
                let was_typed = searching.replace(typed);
                if typed && !was_typed {
                    let address = shown.peek().address.clone();
                    let _ = requests.unbounded_send(Request::PrepareAll(address));
                }
            });
        }
        let shown = shown.read().clone();
        let arrange = self.arrange.clone();
        let expansion = self.expansion.clone();
        let seat = self.seat.clone();
        use_hook(take_shortcuts);
        use_shortcuts();
        use_recent_apps(toplevels);
        game_mode::use_front(toplevels, self.followed.pid);
        let clock = use_clock();
        let menu_bar = use_menu_bar();
        let bar_luma = use_bar_luma();
        let (body, headline) = faces(menu_bar.read().large_text);
        let palette = shell_palette(&resolved());
        let solid_pill = resolved().menu.bar_title_open_bg;
        let (fill, ink, pill, luma) = if *self.over_full_screen.read() {
            let (fill, ink) = (palette.full_screen_bar, palette.full_screen_text);
            (fill, ink, MENUBAR_TITLE_OPEN_OVER_DARK, Some(fill.luma()))
        } else if palette.bar.a == 0.0 {
            let luma = (*bar_luma.read()).map(|luma| match *self.over_windows.read() {
                true => luma * (1.0 - DESKTOP_SHADE.a),
                false => luma,
            });
            let (ink, pill) = ink_over_wallpaper(luma).unwrap_or((palette.text, solid_pill));
            (palette.bar, ink, pill, luma)
        } else {
            let fill = palette.bar_fill(&resolved());
            let luma = Some(fill.luma());
            let (ink, _) = ink_over_wallpaper(luma).unwrap_or((palette.text, solid_pill));
            (fill, ink, solid_pill, luma)
        };
        let will_open = {
            let (requests, address) = (requests.clone(), shown.address.clone());
            Callback::new(move |id: String| {
                if let Ok(id) = id.parse() {
                    let _ = requests.unbounded_send(Request::Open(address.clone(), id));
                }
            })
        };
        let gtk = self.followed.gtk;
        let choose = Callback::new(move |id: String| {
            if let Ok(id) = id.parse() {
                let _ = requests.unbounded_send(Request::Click(shown.address.clone(), id));
            } else if let Some(index) = id.strip_prefix(GTK_ACTION).and_then(|i| i.parse().ok()) {
                let token = Box::pin(bk::portal::activation_token(&gtk.peek().bus_name));
                let _ =
                    requests.unbounded_send(Request::Activate(shown.address.clone(), index, token));
            } else if let Some(app) = id.strip_prefix(ABOUT_APP) {
                open_shell(&["about-app", app]);
            } else if let Some((arrange, layout)) = arrange.as_ref().zip(window::arrangement(&id)) {
                arrange.arrange(layout);
            } else {
                choose_for_app(&id, &toplevels.peek(), expansion.as_ref(), &seat);
            }
        });
        let keyed = use_hook(|| Rc::new(RefCell::new((HashMap::new(), choose.clone()))));
        keyed.replace((standard_items(&menus), choose.clone()));
        use_hook(move || {
            spawn(async move {
                let mut wanted = keyed_items();
                while let Some(item) = wanted.next().await {
                    let (items, choose) = keyed.borrow().clone();
                    if let Some(id) = items.get(item) {
                        choose.call(id.clone());
                    }
                }
            })
        });
        let mut title_widths = use_state(HashMap::<String, f32>::new);
        let mut room = use_state(|| (f32::INFINITY, Vec::<String>::new(), 0));
        let names: Vec<String> = menus.iter().map(|menu| menu.title.clone()).collect();
        let kept = kept_titles(&names, &title_widths.read(), &room.read());
        let opened = use_state(|| None);
        status::use_close_requests(opened);
        let summoned = use_state(|| None);
        let pointer = use_state(Default::default);
        {
            let current_menus = current_menus.clone();
            use_hook(move || {
                spawn(async move {
                    let mut requests = help::help_requests();
                    while requests.next().await.is_some() {
                        let help = current_menus.call(()).iter().position(help::is_help);
                        let mut summoned = summoned;
                        summoned.set(help.map(|index| index + 1));
                    }
                })
            });
        }
        let count = kept + 1;
        keys::use_forgotten_focus();
        let title_ids = use_hook(|| Rc::new(RefCell::new(Vec::new())));
        while title_ids.borrow().len() < count {
            title_ids.borrow_mut().push(AccessibilityId::new_unique());
        }
        let title_ids = title_ids.borrow().clone();
        let walk = keys::walk(
            self.strip.clone(),
            std::iter::once(String::new())
                .chain(names.iter().take(kept).cloned())
                .collect(),
            title_ids.clone(),
        );
        let titles = menus
            .into_iter()
            .take(kept)
            .enumerate()
            .map(|(index, menu)| {
                let face = if index == 0 { headline } else { body };
                let name = menu.title.clone();
                let current_menus = current_menus.clone();
                let focus = title_ids[index + 1];
                rect()
                    .height(Size::fill())
                    .on_sized(move |event: Event<SizedEventData>| {
                        let width = event.area.width();
                        if title_widths.peek().get(&name) != Some(&width) {
                            title_widths.write().insert(name.clone(), width);
                        }
                    })
                    .child(Title {
                        focus,
                        heading: Heading::Text(menu.title, face),
                        index: index + 1,
                        count,
                        menu_id: menu.id,
                        items: Callback::new(move |_| {
                            current_menus
                                .call(())
                                .into_iter()
                                .nth(index)
                                .map(|menu| menu.items)
                                .unwrap_or_default()
                        }),
                        on_choose: choose.clone(),
                        on_will_open: will_open.clone(),
                        opened,
                        summoned,
                        query,
                        pointer,
                        ink,
                        pill,
                    })
                    .into_element()
            });
        let time = clock::label(*clock.read(), &menu_bar.read());
        let allowed = use_allowed();
        let system_menu = use_hook(|| Rc::new(RefCell::new(None)));
        let greets = matches!(&*greeting.feed.read(), Feed::Ready(Greeting(true)));
        let greeted = use_hook(|| Rc::new(Cell::new(false)));
        let width = Platform::get().current_window().root_size.read().width;
        let resized = use_hook(|| Rc::new(Cell::new(width))).replace(width) != width;
        let left_open = opened
            .peek()
            .clone()
            .filter(|_| resized || greets && !greeted.get());
        greeted.set(greets);
        if let Some((_, popup)) = left_open {
            status::close(opened, popup);
        }
        if greets {
            let (ink, pill) =
                ink_over_wallpaper(*bar_luma.read()).unwrap_or((palette.text, solid_pill));
            let shows = MenuBar {
                clock_day_of_week: false,
                clock_date: false,
                ..menu_bar.read().clone()
            };
            return rect()
                .a11y_role(AccessibilityRole::MenuBar)
                .width(Size::fill())
                .height(Size::px(MENUBAR_HEIGHT as f32))
                .padding(Gaps::new_symmetric(0.0, MENUBAR_INSET_X))
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .child(Title {
                    focus: title_ids[0],
                    heading: Heading::System,
                    index: 0,
                    count: 1,
                    menu_id: None,
                    items: Callback::new(|_| Vec::new()),
                    on_choose: Callback::new(|_: String| {}),
                    on_will_open: Callback::new(|_| {}),
                    opened,
                    summoned,
                    query,
                    pointer,
                    ink,
                    pill,
                })
                .child(rect().width(Size::flex(1.0)))
                .child(Minimal {
                    opened,
                    ink,
                    pill,
                    input_source: 0,
                })
                .child(rect().padding(ITEM_PADDING).child(clock_face(
                    clock::label(*clock.read(), &shows),
                    ink,
                    body,
                )))
                .into_element();
        }
        rect()
            .a11y_role(AccessibilityRole::MenuBar)
            .width(Size::fill())
            .height(Size::px(MENUBAR_HEIGHT as f32))
            .background(color(fill))
            .padding(Gaps::new_symmetric(0.0, MENUBAR_INSET_X))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .on_global_key_down(walk)
            .child(Title {
                focus: title_ids[0],
                heading: Heading::System,
                index: 0,
                count,
                menu_id: None,
                items: Callback::new(move |_| {
                    let open = (
                        opened.peek().as_ref().map(|(_, popup)| *popup),
                        *allowed.read(),
                    );
                    let mut built = system_menu.borrow_mut();
                    if !matches!(&*built, Some((key, _)) if *key == open) {
                        *built = Some((open, system_items(open.1)));
                    }
                    built
                        .as_ref()
                        .map(|(_, items)| items.clone())
                        .unwrap_or_default()
                }),
                on_choose: Callback::new(|id: String| choose_system(&id)),
                on_will_open: Callback::new(|_| {}),
                opened,
                summoned,
                query,
                pointer,
                ink,
                pill,
            })
            .child(
                rect()
                    .height(Size::fill())
                    .direction(Direction::Horizontal)
                    .children(titles),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .direction(Direction::Horizontal)
                    .main_align(Alignment::End)
                    .a11y_role(AccessibilityRole::Group)
                    .on_sized(move |event: Event<SizedEventData>| {
                        room.set_if_modified((event.area.size.width, names.clone(), kept))
                    })
                    .child(Extras {
                        menu_bar,
                        opened,
                        ink,
                        pill,
                        bar_luma: luma,
                        room: room.read().0,
                    }),
            )
            .child(ClockItem {
                strip: self.strip.clone(),
                time,
                ink,
                pill,
                face: body,
            })
            .into_element()
    }
}

fn choose_for_app(
    id: &str,
    toplevels: &[Toplevel],
    expansion: Option<&LimitlessExpansionV1>,
    seat: &WlSeat,
) {
    let active = toplevels.iter().find(|toplevel| toplevel.active);
    let app = active.map_or("", |toplevel| toplevel.app_id.as_str());
    match id {
        "minimize" => active.into_iter().for_each(Toplevel::minimize),
        CLOSE_WINDOW
            if app_windows(toplevels, app).count() == 1 && DesktopApp::find(app).is_some() =>
        {
            hide_app(toplevels, expansion, app)
        }
        CLOSE_WINDOW => active.into_iter().for_each(Toplevel::close),
        HIDE_APP => hide_app(toplevels, expansion, app),
        HIDE_OTHERS => hide_others(toplevels, expansion, app),
        QUIT_APP => app_windows(toplevels, app).for_each(Toplevel::close),
        SHOW_ALL => show_all(toplevels, active, seat),
        BRING_ALL_TO_FRONT => {
            let mut windows: Vec<&Toplevel> = app_windows(toplevels, app).collect();
            windows.sort_by_key(|toplevel| toplevel.active);
            windows
                .into_iter()
                .for_each(|toplevel| toplevel.activate(seat));
        }
        window => {
            let key = window.strip_prefix(WINDOW);
            if let Some(toplevel) = toplevels
                .iter()
                .find(|toplevel| Some(toplevel.key().as_str()) == key)
            {
                toplevel.activate(seat);
            }
        }
    }
}

fn show_all(toplevels: &[Toplevel], active: Option<&Toplevel>, seat: &WlSeat) {
    let mut latest: HashMap<&str, &Toplevel> = HashMap::new();
    for toplevel in toplevels.iter().filter(|toplevel| !toplevel.minimized) {
        let kept = latest.entry(toplevel.app_id.as_str()).or_insert(toplevel);
        if toplevel.last_active > kept.last_active {
            *kept = toplevel;
        }
    }
    latest
        .into_values()
        .chain(active)
        .for_each(|toplevel| toplevel.activate(seat));
}

fn faces(large_text: bool) -> (Font, Font) {
    match large_text {
        true => (
            Font {
                size: MENUBAR_LARGE_TEXT,
                ..BODY
            },
            Font {
                size: MENUBAR_LARGE_TEXT,
                ..HEADLINE
            },
        ),
        false => (BODY, HEADLINE),
    }
}

#[derive(PartialEq)]
struct ClockItem {
    strip: StripHandle,
    time: String,
    ink: Rgba,
    pill: Rgba,
    face: Font,
}

impl Component for ClockItem {
    fn render(&self) -> impl IntoElement {
        let mut area = use_state(Area::default);
        let focus = use_a11y();
        let pill = keys::use_lit(focus).then(|| lit_pill(area.read().width(), self.pill));
        let strip = self.strip.clone();
        let press = move || {
            strip.give_back_keys();
            std::thread::spawn(toggle_notification_center);
        };
        rect()
            .a11y_role(AccessibilityRole::MenuItem)
            .a11y_alt(self.time.clone())
            .a11y_id(focus)
            .a11y_focusable(true)
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| area.set_if_modified(event.area))
            .on_press({
                let press = press.clone();
                move |_| press()
            })
            .on_key_down(keys::opened_by_keys(press))
            .maybe_child(pill)
            .child(
                rect()
                    .height(Size::fill())
                    .padding(ITEM_PADDING)
                    .center()
                    .child(clock_face(self.time.clone(), self.ink, self.face)),
            )
    }
}

fn clock_face(time: String, ink: Rgba, face: Font) -> impl IntoElement {
    let weight = FontWeight::from(i32::from(face.weight));
    let tracked = MENUBAR_CLOCK_TRACKING * time.chars().count() as f32;
    let width = measure_text_weight(&time, face.size as f32, weight) + tracked;
    rect()
        .width(Size::px(width.ceil()))
        .margin(Gaps::new(-MENUBAR_CLOCK_LIFT, 0.0, MENUBAR_CLOCK_LIFT, 0.0))
        .child(text(time, face, ink).letter_spacing(MENUBAR_CLOCK_TRACKING))
}

thread_local! {
    static KEYBOARD: RefCell<Keyboard> = RefCell::new(Keyboard::load());
}

fn with_keys(item: MenuItem, action: Action) -> MenuItem {
    KEYBOARD.with_borrow(|keyboard| match keyboard.keys_of(action) {
        Some(keys) => item.with_shortcut(keys.to_owned()),
        None => item,
    })
}

fn use_shortcuts() {
    let mut changed = use_state(|| ());
    use_hook(|| {
        spawn(async move {
            let mut changes = crate::domain_changes("keyboard");
            while changes.next().await.is_some() {
                KEYBOARD.set(Keyboard::load());
                changed.set(());
            }
        })
    });
    changed.read();
}

fn use_menu_bar() -> State<MenuBar> {
    let menu_bar = use_state(MenuBar::load);
    use_hook(|| {
        spawn(async move {
            follow_menu_bar(menu_bar).await;
        })
    });
    menu_bar
}

async fn follow_menu_bar(mut menu_bar: State<MenuBar>) {
    let mut changes = crate::domain_changes("menubar");
    while changes.next().await.is_some() {
        menu_bar.set_if_modified(MenuBar::load());
    }
}

pub(crate) fn use_bar_luma() -> State<Option<f32>> {
    let bar_luma = use_state(ctappearance::load_bar_luma);
    use_hook(|| {
        spawn(async move {
            follow_bar_luma(bar_luma).await;
        })
    });
    bar_luma
}

async fn follow_bar_luma(mut bar_luma: State<Option<f32>>) {
    let (changed, mut changes) = unbounded();
    config::subscribe(move |change| {
        if let Change::Appearance(appearance) = change {
            let _ = changed.unbounded_send(appearance.bar_luma);
        }
    });
    bar_luma.set_if_modified(ctappearance::load_bar_luma());
    while let Some(luma) = changes.next().await {
        bar_luma.set_if_modified(luma);
    }
}

fn toggle_notification_center() {
    if let Err(error) = crate::notifications::call("Toggle") {
        eprintln!("Notification Center did not open: {error}");
    }
}

pub(crate) fn settings_pane(pane: &'static str) {
    match settings_app(pane) {
        Some(settings) => settings.open(&[]),
        None => eprintln!("System Settings is not installed"),
    }
}

pub(crate) fn settings_app(pane: &'static str) -> Option<DesktopApp> {
    let settings = DesktopApp::find(SETTINGS)?;
    let entry = DesktopEntry {
        exec: format!("{} x-malaysia-settings:{pane}", settings.entry.exec),
        ..settings.entry.clone()
    };
    Some(DesktopApp { entry, ..settings })
}
