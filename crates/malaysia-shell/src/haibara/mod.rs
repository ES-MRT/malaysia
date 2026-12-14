mod apps_view;
mod calc;
mod hits;
mod place;
mod rank;

use std::rc::Rc;
use std::time::Duration;

use bk::extension::connection;
use bk::modifiers::ViewModifiers;
use bk::platform::RunError;
use bk::prelude::{
    Animation, Palette, ScrollPosition, ScrollView, SearchField, SearchFieldStyle, ShapeStyle,
    StateValue, use_animated,
};
use bk::style::continuous_corner;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{
    LARGE_TITLE, SPOTLIGHT_APPS_HEIGHT, SPOTLIGHT_APPS_WIDTH, SPOTLIGHT_BAR_HEIGHT as BAR,
    SPOTLIGHT_BUTTON as BUTTON, SPOTLIGHT_BUTTON_PITCH as PITCH, SPOTLIGHT_CLICK_CLOSE_MS,
    SPOTLIGHT_CLOSE_MS, SPOTLIGHT_COLLAPSE_MS, SPOTLIGHT_DIVIDER_INSET, SPOTLIGHT_GLYPH as GLYPH,
    SPOTLIGHT_GLYPH_INSET as GLYPH_INSET, SPOTLIGHT_GROW_MS, SPOTLIGHT_LIST_PADDING,
    SPOTLIGHT_OPEN_MS, SPOTLIGHT_RADIUS, SPOTLIGHT_RESULTS_HEIGHT, SPOTLIGHT_ROW_HEIGHT as ROW,
    SPOTLIGHT_TEXT_INSET as TEXT_INSET, SPOTLIGHT_WIDTH as WIDTH,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use torin::prelude::{Alignment, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::{App as DesktopApp, FUSHI};
use crate::layer::{self, Strip, StripHandle};
use crate::localize::tr;
use apps_view::AppsView;
use ctdesign::SPOTLIGHT_APPS_COLUMNS as COLUMNS;
use hits::{Highlight, Hit, Row, Target};
use rank::History;

const NAME: &str = "org.malaysia.Haibara";
const PATH: &str = "/org/malaysia/Haibara";
const DRAG_EDGE: f32 = 8.0;

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "haibara",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: None,
    };
    layer::run(strip, |_, strip| {
        strip.show(false);
        AppComponent::new(Haibara { strip })
    })
}

struct Window(UnboundedSender<()>);

#[zbus::interface(name = "org.malaysia.Haibara")]
impl Window {
    fn toggle(&self) {
        let _ = self.0.unbounded_send(());
    }
}

async fn serve(toggles: UnboundedSender<()>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Window(toggles)).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hidden,
    Shown,
    Closing(u64),
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Search,
    Apps,
}

#[derive(Clone, Copy)]
struct Session {
    phase: State<Phase>,
    query: State<String>,
    view: State<View>,
    selected: State<usize>,
    chosen: State<bool>,
    recalled: State<usize>,
    opened: State<u32>,
    command_held: State<bool>,
}

impl Session {
    fn open(mut self, strip: &StripHandle) {
        strip.show(true);
        self.phase.set(Phase::Shown);
        *self.opened.write() += 1;
    }

    fn close(mut self, strip: &StripHandle, millis: u64) {
        if *self.phase.peek() != Phase::Shown {
            return;
        }
        self.phase.set(Phase::Closing(millis));
        let strip = strip.clone();
        spawn(async move {
            async_io::Timer::after(Duration::from_millis(millis)).await;
            if *self.phase.peek() == Phase::Closing(millis) {
                strip.show(false);
                self.phase.set(Phase::Hidden);
                self.clear();
                self.view.set(View::Search);
                self.command_held.set(false);
            }
        });
    }

    fn clear(mut self) {
        self.query.set(String::new());
        self.selected.set(0);
        self.chosen.set(false);
        self.recalled.set(0);
    }

    fn escape(mut self, strip: &StripHandle) {
        if *self.view.peek() != View::Search {
            self.view.set(View::Search);
        } else if !self.query.peek().is_empty() {
            self.clear();
        } else {
            self.close(strip, SPOTLIGHT_CLOSE_MS);
        }
    }
}

fn launch(hit: &Hit, history: &mut State<History>, typed: &str) {
    if let Some(key) = hit.key() {
        let mut history = history.write();
        history.remember(&key, typed, rank::now());
        history.save();
    }
    match &hit.target {
        Target::App(app) => app.open(&[]),
        Target::File { path, folder: true } => {
            if let Some(fushi) = DesktopApp::find(FUSHI) {
                fushi.open(std::slice::from_ref(path));
            }
        }
        Target::File { path, .. } => {
            spawn(bk::portal::open_file(path.clone(), false));
        }
        Target::Answer(answer) => {
            copy(answer);
        }
        Target::Fushi(text) => search_in_fushi(text),
    }
}

fn copy(answer: &str) -> bool {
    bk::pasteboard::Pasteboard::general().copy(&answer.to_owned())
}

fn hairline(ink: ctdesign::Rgba) -> Border {
    Border::new()
        .width(ctdesign::HAIRLINE)
        .alignment(BorderAlignment::Inner)
        .fill(color(ink))
}

fn reveal(hit: &Hit) {
    if let (Some(path), Some(fushi)) = (hit.path(), DesktopApp::find(FUSHI)) {
        fushi.open(&[path.to_path_buf()]);
    }
}

fn search_in_fushi(text: &str) {
    let (Some(fushi), Some(home), Some(runtime)) = (
        DesktopApp::find(FUSHI),
        std::env::var_os("HOME"),
        std::env::var_os("XDG_RUNTIME_DIR"),
    ) else {
        return;
    };
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let file = std::path::Path::new(&runtime)
        .join(format!("haibara/{}.savedSearch", text.replace('/', " ")));
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>FushiQuery</key>\n\t<string>{}</string>\n\t<key>FushiScope</key>\n\t<string>{}</string>\n</dict>\n</plist>\n",
        escape(text),
        escape(&home.to_string_lossy()),
    );
    match ctappearance::replace_file(&file, plist.as_bytes(), 0o600) {
        Ok(()) => fushi.open(&[file]),
        Err(error) => eprintln!("the search did not reach Fushi: {error}"),
    }
}

fn results_height(rows: usize) -> f32 {
    match rows {
        0 => BAR,
        rows => (BAR + SPOTLIGHT_LIST_PADDING + rows as f32 * ROW).min(SPOTLIGHT_RESULTS_HEIGHT),
    }
}

struct Haibara {
    strip: StripHandle,
}

impl App for Haibara {
    fn render(&self) -> impl IntoElement {
        let session = Session {
            phase: use_state(|| Phase::Hidden),
            query: use_state(String::new),
            view: use_state(|| View::Search),
            selected: use_state(|| 0),
            chosen: use_state(|| false),
            recalled: use_state(|| 0),
            opened: use_state(|| 0),
            command_held: use_state(|| false),
        };
        let mut history = use_state(History::load);
        let apps = use_hook(|| Rc::new(DesktopApp::installed()));
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let mut spot = use_state(place::load);
        let mut drag = use_state(|| None::<((f64, f64), (f32, f32))>);
        let mut hovered = use_state(|| false);
        let mut scroll = use_state(ScrollPosition::default);
        let category = use_state(|| None::<usize>);
        let present = use_hook(|| Rc::new(apps_view::present(&apps)));
        let strip = self.strip.clone();
        use_hook({
            let strip = strip.clone();
            move || {
                let (toggles, mut toggled) = unbounded();
                std::thread::spawn(move || {
                    if let Err(error) = async_io::block_on(serve(toggles)) {
                        eprintln!("⌘Space does not reach Haibara: {error}");
                    }
                });
                spawn(async move {
                    while toggled.next().await.is_some() {
                        let phase = *session.phase.peek();
                        match phase {
                            Phase::Shown => session.close(&strip, SPOTLIGHT_CLOSE_MS),
                            _ => session.open(&strip),
                        }
                    }
                });
            }
        });
        let last_query = use_hook(|| Rc::new(std::cell::RefCell::new(String::new())));
        let typed = session.query.read().clone();
        let view = *session.view.read();
        let asked = format!("{}{typed}", view as u8);
        if *last_query.borrow() != asked {
            *last_query.borrow_mut() = asked;
            let (mut selected, mut chosen) = (session.selected, session.chosen);
            selected.set(0);
            chosen.set(false);
            scroll.set(ScrollPosition::default());
        }
        let files = bk::search::use_metadata_query(
            hits::file_query(&typed).filter(|_| view == View::Search),
        );
        let found = match view {
            View::Search => hits::gather(&apps, &files.read(), &typed, &history.read()),
            View::Apps => Vec::new(),
        };
        let (grid, recents) = match view {
            View::Apps => {
                let (recents, all) =
                    apps_view::arranged(&apps, &typed, *category.read(), &history.read());
                let count = recents.len();
                (recents.into_iter().chain(all).collect(), count)
            }
            View::Search => (Vec::new(), 0),
        };
        let phase = *session.phase.read();
        let selected =
            (*session.selected.read()).min(found.len().max(grid.len()).saturating_sub(1));
        let chosen = *session.chosen.read();
        let command_held = *session.command_held.read();
        let showing_hits = view == View::Search && !found.is_empty();
        let browsing = view == View::Search && typed.is_empty() && *hovered.read();
        let (width, height) = match view {
            View::Search if browsing => (WIDTH - 4.0 * PITCH, BAR),
            View::Search => (WIDTH, results_height(found.len())),
            View::Apps => (SPOTLIGHT_APPS_WIDTH, SPOTLIGHT_APPS_HEIGHT),
        };
        let last_height = use_hook(|| Rc::new(std::cell::Cell::new(BAR)));
        let resize = match height >= last_height.get() {
            true => SPOTLIGHT_GROW_MS,
            false => SPOTLIGHT_COLLAPSE_MS,
        };
        last_height.set(height);
        let shown_height = use_animated(
            height,
            Animation::Ease {
                duration_ms: resize,
            },
        );
        let shown_width = use_animated(
            width,
            Animation::Ease {
                duration_ms: resize,
            },
        );
        let fade = match phase {
            Phase::Shown => SPOTLIGHT_OPEN_MS,
            Phase::Closing(millis) => millis,
            Phase::Hidden => 0,
        };
        let opacity = use_animated(
            f32::from(u8::from(phase == Phase::Shown)),
            Animation::Ease { duration_ms: fade },
        );
        let rows_opacity = f32::from(u8::from((shown_height - height).abs() < 0.5));
        let corner = match height <= BAR {
            true => shown_height / 2.0,
            false => SPOTLIGHT_RADIUS,
        };
        let screen_size = *screen.read();
        let wide = view == View::Apps;
        let group_width = WIDTH.max(width);
        let spot_now = spot
            .read()
            .unwrap_or_else(|| place::default_spot(screen_size, WIDTH));
        let (x, y) = place::clamp(
            (spot_now.0 - (group_width - WIDTH) / 2.0, spot_now.1),
            (group_width, height),
            screen_size,
        );
        let palette = Palette::current();
        let shell = resolved().shell;
        let top_hit = found.get(selected).cloned();

        let on_key_down = {
            let strip = strip.clone();
            let found = found.clone();
            move |event: Event<KeyboardEventData>| {
                if *session.phase.peek() != Phase::Shown {
                    return;
                }
                let command = event.modifiers.contains(Modifiers::META);
                match &event.key {
                    Key::Named(NamedKey::Escape) => session.escape(&strip),
                    Key::Named(NamedKey::Meta) => {
                        let mut held = session.command_held;
                        held.set(true);
                    }
                    Key::Character(c) if command && c.eq_ignore_ascii_case("r") => {
                        if let Some(hit) = found.get(selected) {
                            reveal(hit);
                            session.close(&strip, SPOTLIGHT_CLOSE_MS);
                        }
                    }
                    Key::Character(c) if command && c == "1" => {
                        let mut view = session.view;
                        view.set(View::Apps);
                    }
                    Key::Character(c) if command && c.eq_ignore_ascii_case("c") => {
                        if let Some(Target::Answer(answer)) =
                            found.get(selected).map(|hit| &hit.target)
                        {
                            copy(answer);
                        }
                    }
                    _ => {}
                }
            }
        };
        let on_key_up = move |event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Meta) {
                let mut held = session.command_held;
                held.set(false);
            }
        };
        let on_navigate = {
            let strip = strip.clone();
            let found = found.clone();
            let grid = grid.clone();
            let typed = typed.clone();
            move |key: NamedKey| {
                let (mut selected_state, mut chosen_state) = (session.selected, session.chosen);
                let count = found.len();
                if view == View::Apps {
                    let last = grid.len().saturating_sub(1);
                    let next = match (key, chosen) {
                        (NamedKey::Enter, _) => {
                            if let Some(app) = grid.get(if chosen { selected } else { 0 }) {
                                let hit = Hit {
                                    title: app.name.clone(),
                                    subtitle: String::new(),
                                    target: Target::App(Box::new(app.clone())),
                                };
                                launch(&hit, &mut history, "");
                                session.close(&strip, SPOTLIGHT_CLOSE_MS);
                            }
                            return;
                        }
                        (_, false) => 0,
                        (NamedKey::ArrowDown, true) => (selected + COLUMNS).min(last),
                        (NamedKey::ArrowUp, true) => selected.saturating_sub(COLUMNS),
                        (NamedKey::Tab, true) => (selected + 1).min(last),
                        _ => selected,
                    };
                    selected_state.set(next);
                    chosen_state.set(true);
                    return;
                }
                match key {
                    NamedKey::ArrowUp if typed.is_empty() => {
                        let back = *session.recalled.peek();
                        if let Some(query) = history.peek().query(back).map(str::to_owned) {
                            let mut recalled = session.recalled;
                            let mut query_state = session.query;
                            query_state.set(query);
                            recalled.set(back + 1);
                        }
                    }
                    NamedKey::ArrowDown | NamedKey::ArrowUp if count > 0 => {
                        let next = match (key, chosen) {
                            (NamedKey::ArrowDown, false) => selected,
                            (NamedKey::ArrowDown, true) => (selected + 1).min(count - 1),
                            _ => selected.saturating_sub(1),
                        };
                        selected_state.set(next);
                        chosen_state.set(true);
                        let visible = SPOTLIGHT_RESULTS_HEIGHT - BAR - SPOTLIGHT_LIST_PADDING;
                        let bottom = (next + 1) as f32 * ROW;
                        scroll.set(ScrollPosition::at(0.0, (bottom - visible).max(0.0)));
                    }
                    NamedKey::Enter => {
                        if let Some(hit) = found.get(selected) {
                            launch(hit, &mut history, &typed);
                            session.close(&strip, SPOTLIGHT_CLOSE_MS);
                        }
                    }
                    _ => {}
                }
            }
        };

        let field_style = move |style: SearchFieldStyle| SearchFieldStyle {
            height: BAR,
            padding_x: GLYPH_INSET,
            icon_size: GLYPH,
            icon_gap: TEXT_INSET - GLYPH_INSET - GLYPH,
            glyph: (0.0, 0.0),
            background: StateValue::new(ShapeStyle::Clear),
            border: StateValue::new(ShapeStyle::Clear),
            clear_size: (0.0, 0.0, 0.0),
            font: LARGE_TITLE,
            ..style
        };
        let (glyph, placeholder) = match view {
            View::Search => (Symbol::MagnifyingGlass, tr!("placeholder")),
            View::Apps => (Symbol::AppStore, tr!("apps")),
        };
        let field = SearchField::new(session.query, placeholder)
            .style(field_style)
            .auto_focus(true)
            .on_navigate(on_navigate)
            .key(*session.opened.read());
        let completion = top_hit
            .as_ref()
            .filter(|_| showing_hits && !typed.is_empty())
            .map(|hit| {
                rect()
                    .position(Position::new_absolute().left(TEXT_INSET).top(0.0))
                    .height(Size::px(BAR))
                    .direction(Direction::Horizontal)
                    .cross_align(Alignment::Center)
                    .child(bk::style::text(
                        typed.clone(),
                        LARGE_TITLE,
                        ctdesign::Rgba::TRANSPARENT,
                    ))
                    .child(
                        rect()
                            .corner_radius(ctdesign::SPOTLIGHT_ROW_RADIUS / 2.0)
                            .background(color(palette.system_fill))
                            .child(bk::style::text(
                                hits::completion(hit, &typed),
                                LARGE_TITLE,
                                palette.secondary_label,
                            )),
                    )
            });
        let field_icon = top_hit.as_ref().filter(|_| showing_hits).map(|hit| {
            let path = hits::icon_path(&hit.target);
            rect()
                .position(
                    Position::new_absolute()
                        .right(GLYPH_INSET)
                        .top((BAR - ctdesign::SPOTLIGHT_FILE_ICON) / 2.0),
                )
                .child(hits::icon(
                    &hit.target,
                    path.as_ref(),
                    ctdesign::SPOTLIGHT_FILE_ICON,
                ))
        });
        let grab_from = (x + (group_width - WIDTH) / 2.0, y);
        let grab = move |event: Event<MouseEventData>| {
            let at = event.global_location;
            let (left, top) = (at.x as f32 - x, at.y as f32 - y);
            let on_grip = left < TEXT_INSET && top < BAR;
            let on_edge = left < DRAG_EDGE
                || left > shown_width - DRAG_EDGE
                || top < DRAG_EDGE
                || top > shown_height - DRAG_EDGE;
            if on_grip || on_edge {
                let mut dragging = drag;
                dragging.set(Some(((at.x, at.y), grab_from)));
            }
        };
        let press = {
            let strip = strip.clone();
            move |event: Event<PointerEventData>| {
                let at = event.global_location();
                let (left, top) = (at.x as f32 - x, at.y as f32 - y);
                let inside =
                    (0.0..group_width).contains(&left) && (0.0..shown_height).contains(&top);
                if !inside {
                    session.close(&strip, SPOTLIGHT_CLICK_CLOSE_MS);
                }
            }
        };
        let header = rect()
            .width(Size::fill())
            .height(Size::px(BAR))
            .child(field)
            .child(
                rect()
                    .position(
                        Position::new_absolute()
                            .left(GLYPH_INSET)
                            .top((BAR - GLYPH) / 2.0),
                    )
                    .child(
                        Image::system(glyph)
                            .size(GLYPH)
                            .color(palette.secondary_label),
                    ),
            )
            .maybe_child(completion)
            .maybe_child(field_icon);
        let divider = rect()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(0.0, SPOTLIGHT_DIVIDER_INSET))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(1.0))
                    .background(color(palette.separator)),
            );
        let body: Element = match view {
            View::Apps => AppsView {
                apps: grid.clone(),
                recents,
                selected: chosen.then_some(selected),
                category,
                present: present.to_vec(),
                on_open: Callback::new({
                    let strip = strip.clone();
                    move |app: DesktopApp| {
                        let hit = Hit {
                            title: app.name.clone(),
                            subtitle: String::new(),
                            target: Target::App(Box::new(app)),
                        };
                        launch(&hit, &mut history, "");
                        session.close(&strip, SPOTLIGHT_CLOSE_MS);
                    }
                }),
            }
            .into(),
            View::Search => {
                let rows = found.iter().enumerate().map(|(index, hit)| {
                    let highlight = match (index == selected, chosen) {
                        (false, _) => Highlight::None,
                        (true, false) => Highlight::TopHit,
                        (true, true) => Highlight::Chosen,
                    };
                    let (hit_now, typed, strip) = (hit.clone(), typed.clone(), strip.clone());
                    Row {
                        hit: hit.clone(),
                        highlight,
                        command_held,
                        on_press: Callback::new(move |_| {
                            launch(&hit_now, &mut history, &typed);
                            session.close(&strip, SPOTLIGHT_CLOSE_MS);
                        }),
                    }
                    .into_element()
                });
                rect()
                    .a11y_role(AccessibilityRole::List)
                    .width(Size::fill())
                    .height(Size::fill())
                    .padding(Gaps::new(SPOTLIGHT_LIST_PADDING / 2.0, 0.0, 0.0, 0.0))
                    .opacity(rows_opacity)
                    .child(ScrollView::new().scroll_position(scroll).children(rows))
                    .into()
            }
        };
        let glass = rect()
            .a11y_role(AccessibilityRole::Dialog)
            .a11y_alt(tr!("haibara"))
            .width(Size::px(shown_width))
            .height(Size::px(shown_height))
            .corner_radius(continuous_corner(corner))
            .background(color(shell.dock))
            .border(hairline(palette.separator))
            .overflow(Overflow::Clip)
            .on_mouse_down(grab)
            .child(header)
            .maybe_child((showing_hits || wide).then_some(divider))
            .child(body);
        let buttons = [(Symbol::AppStore, View::Apps, tr!("apps"))]
            .into_iter()
            .filter(|_| browsing)
            .map(|(symbol, target, name)| {
                let mut view_state = session.view;
                rect()
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(name)
                    .margin(Gaps::new(0.0, 0.0, 0.0, PITCH - BUTTON))
                    .width(Size::px(BUTTON))
                    .height(Size::px(BUTTON))
                    .corner_radius(BUTTON / 2.0)
                    .background(color(shell.dock))
                    .border(hairline(palette.separator))
                    .center()
                    .on_press(move |_| view_state.set(target))
                    .child(
                        Image::system(symbol)
                            .size(GLYPH)
                            .color(palette.secondary_label),
                    )
                    .help(name)
                    .into_element()
            });
        let group = rect()
            .position(Position::new_absolute().left(x).top(y))
            .width(Size::px(group_width))
            .direction(Direction::Horizontal)
            .on_pointer_enter(move |_| hovered.set(true))
            .on_pointer_leave(move |_| hovered.set(false))
            .child(glass)
            .children(buttons);
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .opacity(opacity)
            .on_sized(move |event: Event<SizedEventData>| {
                let area = event.area;
                screen.set_if_modified((area.width(), area.height()));
            })
            .on_global_key_down(on_key_down)
            .on_global_key_up(on_key_up)
            .on_global_pointer_down(press)
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                if let Some((start, from)) = *drag.peek() {
                    let at = event.global_location();
                    let moved = (
                        from.0 + (at.x - start.0) as f32,
                        from.1 + (at.y - start.1) as f32,
                    );
                    spot.set(Some(place::clamp(moved, (WIDTH, BAR), screen_size)));
                }
            })
            .on_global_pointer_up(move |_| {
                if drag.peek().is_some() {
                    drag.set(None);
                    if let Some(at) = *spot.peek() {
                        place::save(at);
                    }
                }
            })
            .maybe_child((phase != Phase::Hidden).then_some(group))
    }
}
