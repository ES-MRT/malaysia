mod selection;

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use bk::canvas::Canvas;
use bk::drag::{DragPayload, use_drag_source};
use bk::extension::connection;
use bk::menu::{CheckState, MenuItem, pop_up_tracking};
use bk::platform::{PopupId, Popups, RunError};
use bk::prelude::{Button, Palette};
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use bk::theme::{color, resolved};
use ctdesign::{BODY, CAPTION, HAIRLINE, Rgba};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use malaysia_config::Screenshot;
use malaysia_design::{
    SCREENSHOT_BAR_BOTTOM, SCREENSHOT_BAR_HEIGHT, SCREENSHOT_BAR_PADDING, SCREENSHOT_BAR_RADIUS,
    SCREENSHOT_BORDER, SCREENSHOT_BORDER_WIDTH, SCREENSHOT_DIM, SCREENSHOT_GAP, SCREENSHOT_HANDLE,
    SCREENSHOT_HANDLE_REACH, SCREENSHOT_THUMBNAIL_MARGIN, SCREENSHOT_THUMBNAIL_MS,
    SCREENSHOT_THUMBNAIL_RADIUS, SCREENSHOT_THUMBNAIL_WIDTH, SCREENSHOT_TOOL_GLYPH,
    SCREENSHOT_TOOL_HEIGHT, SCREENSHOT_TOOL_RADIUS, SCREENSHOT_TOOL_WIDTH, SCREENSHOT_WINDOW_TINT,
};
use torin::prelude::{Alignment, Area as Bounds, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};
use zbus::zvariant::DynamicType;
use zbus::{MatchRule, MessageStream};

use crate::haibara::edge;
use crate::layer::{self, Strip, StripHandle};
use crate::localize::tr;
use crate::notifications::view::veil;
use selection::{Area, Drag, Keys, Point, contains, dragged, grabbed, handles, rounded};

const NAME: &str = "org.malaysia.Screenshot";
const PATH: &str = "/org/malaysia/Screenshot";
pub const CAPTURE: &str = "org.malaysia.Capture";
pub const CAPTURE_PATH: &str = "/org/malaysia/Capture";
pub const CAPTURE_INTERFACE: &str = "org.malaysia.Capture1";
const DOMAIN: &str = Screenshot::DOMAIN;
const OTHER_LOCATION: &str = "other-location";
pub(crate) const RECORDER: &str = "malaysia-record";
const LINE_LAYER: i16 = 1;
const HANDLE_LAYER: i16 = 2;
const BAR_LAYER: i16 = 4;
type Title = fn() -> &'static str;

const SWITCHES: [(&str, Title); 3] = [
    ("floating-thumbnail", || {
        tr!("screenshot-floating-thumbnail")
    }),
    ("remember-selection", || {
        tr!("screenshot-remember-selection")
    }),
    ("show-pointer", || tr!("screenshot-show-pointer")),
];

type Frame = (u32, i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Screen,
    Window,
    Portion,
    RecordScreen,
    RecordPortion,
}

const TOOLS: [(Mode, &[u8], Title); 5] = [
    (Mode::Screen, include_bytes!("symbols/screen.svg"), || {
        tr!("screenshot-screen")
    }),
    (Mode::Window, include_bytes!("symbols/window.svg"), || {
        tr!("screenshot-window")
    }),
    (Mode::Portion, include_bytes!("symbols/portion.svg"), || {
        tr!("screenshot-portion")
    }),
    (
        Mode::RecordScreen,
        include_bytes!("symbols/record-screen.svg"),
        || tr!("screenshot-record-screen"),
    ),
    (
        Mode::RecordPortion,
        include_bytes!("symbols/record-portion.svg"),
        || tr!("screenshot-record-portion"),
    ),
];

impl Mode {
    fn named(name: &str) -> Mode {
        let listed = Screenshot::MODES.iter().position(|mode| *mode == name);
        TOOLS[listed.unwrap_or(0)].0
    }

    fn records(self) -> bool {
        matches!(self, Mode::RecordScreen | Mode::RecordPortion)
    }

    fn selects(self) -> bool {
        matches!(self, Mode::Portion | Mode::RecordPortion)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Open {
    mode: Mode,
    area: Area,
    drag: Option<Drag>,
    keys: Keys,
    windows: Vec<Frame>,
    hovered: Option<Frame>,
    seconds_left: Option<u8>,
}

enum Call {
    Open,
    Saved(PathBuf),
}

struct Calls(UnboundedSender<Call>);

#[zbus::interface(name = "org.malaysia.Screenshot", spawn = false)]
impl Calls {
    fn open(&self) {
        let _ = self.0.unbounded_send(Call::Open);
    }
}

async fn serve(calls: UnboundedSender<Call>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection
        .object_server()
        .at(PATH, Calls(calls.clone()))
        .await?;
    connection.request_name(NAME).await?;
    let saved = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(CAPTURE)?
        .interface(CAPTURE_INTERFACE)?
        .member("Saved")?
        .build();
    let mut saved = MessageStream::for_match_rule(saved, &connection, None).await?;
    while let Some(message) = saved.next().await {
        if let Ok(path) = message?.body().deserialize::<String>() {
            let _ = calls.unbounded_send(Call::Saved(path.into()));
        }
    }
    Ok(())
}

pub fn open() -> zbus::Result<()> {
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), "Open", &())
            .await
            .map(drop)
    })
}

async fn capture<B>(member: &str, body: &B) -> zbus::Result<zbus::Message>
where
    B: serde::Serialize + DynamicType,
{
    connection()
        .await?
        .call_method(
            Some(CAPTURE),
            CAPTURE_PATH,
            Some(CAPTURE_INTERFACE),
            member,
            body,
        )
        .await
}

fn ask<B>(member: &'static str, body: B)
where
    B: serde::Serialize + DynamicType + 'static,
{
    spawn_in_window(async move {
        if let Err(error) = capture(member, &body).await {
            eprintln!("the compositor did not answer {member}: {error}");
        }
    });
}

fn stored(result: std::io::Result<()>) {
    if let Err(error) = result {
        eprintln!("the Screenshot options were not saved: {error}");
    }
}

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "screenshot",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: Some((SCREENSHOT_BAR_RADIUS as u32, 0)),
        glass: false,
    };
    layer::run(strip, |_, strip| {
        strip.input(&[]);
        AppComponent::new(Toolbar { strip })
    })
}

#[derive(Clone)]
struct Session {
    open: State<Option<Open>>,
    options: State<Screenshot>,
    screen: State<Point>,
    menu: State<Option<PopupId>>,
    thumbnail: State<Option<PathBuf>>,
    counted: State<u32>,
    floated: State<u32>,
    display: String,
    calls: UnboundedSender<Call>,
}

impl Session {
    fn show(&self) {
        let (mut open, mut options) = (self.open, self.options);
        if open.peek().is_some() {
            return;
        }
        let loaded = Screenshot::load();
        let (width, height) = *self.screen.peek();
        let area = loaded
            .selection
            .filter(|_| loaded.remember_selection)
            .map(|area| area.map(|edge| edge as f32))
            .filter(|[x, y, wide, tall]| x + wide <= width && y + tall <= height)
            .unwrap_or([width / 4.0, height / 4.0, width / 2.0, height / 2.0]);
        open.set(Some(Open {
            mode: Mode::named(&loaded.mode),
            area,
            drag: None,
            keys: Keys::default(),
            windows: Vec::new(),
            hovered: None,
            seconds_left: None,
        }));
        options.set(loaded);
        self.list_windows();
    }

    fn list_windows(&self) {
        let (mut open, display) = (self.open, self.display.clone());
        spawn_in_window(async move {
            let listed = capture("Windows", &(display,))
                .await
                .and_then(|reply| reply.body().deserialize::<Vec<Frame>>());
            match listed {
                Ok(windows) => {
                    if let Some(open) = open.write().as_mut() {
                        open.windows = windows;
                    }
                }
                Err(error) => eprintln!("the windows to capture are not known: {error}"),
            }
        });
    }

    fn close(&self) {
        let mut open = self.open;
        if open.write().take().is_some() {
            ask("Cancel", ());
        }
    }

    fn cancel(&self) {
        let mut open = self.open;
        let counting = open
            .peek()
            .as_ref()
            .is_some_and(|open| open.seconds_left.is_some());
        match counting {
            true => {
                if let Some(open) = open.write().as_mut() {
                    open.seconds_left = None;
                }
            }
            false => self.close(),
        }
    }

    fn choose(&self, mode: Mode) {
        let mut open = self.open;
        if let Some(open) = open.write().as_mut() {
            open.mode = mode;
            open.hovered = None;
            open.drag = None;
        }
        if mode == Mode::Window {
            self.list_windows();
        }
    }

    fn close_menu(&self) -> bool {
        let menu = *self.menu.peek();
        if let Some(menu) = menu {
            Popups::get().close(menu);
        }
        menu.is_some()
    }

    fn press(&self, at: Point) {
        let mut open = self.open;
        if self.close_menu() {
            return;
        }
        let (mode, counting) = match open.peek().as_ref() {
            Some(open) => (open.mode, open.seconds_left.is_some()),
            None => return,
        };
        if counting {
            return;
        }
        if !mode.selects() {
            self.point(at);
            return self.begin();
        }
        if let Some(open) = open.write().as_mut() {
            open.drag = Some(grabbed(Some(open.area), at, SCREENSHOT_HANDLE_REACH));
        }
    }

    fn point(&self, at: Point) {
        let mut open = self.open;
        let screen = *self.screen.peek();
        let moved = open.peek().as_ref().and_then(|open| {
            let mut moved = open.clone();
            if let Some(drag) = open.drag {
                moved.area = dragged(drag, at, open.keys, screen);
            }
            if open.mode == Mode::Window && open.seconds_left.is_none() {
                let under = |(_, x, y, wide, tall): &&Frame| {
                    contains([*x as f32, *y as f32, *wide as f32, *tall as f32], at)
                };
                moved.hovered = open.windows.iter().find(under).copied();
            }
            (moved != *open).then_some(moved)
        });
        if moved.is_some() {
            open.set(moved);
        }
    }

    fn release(&self) {
        let mut open = self.open;
        if open.peek().as_ref().is_some_and(|open| open.drag.is_some())
            && let Some(open) = open.write().as_mut()
        {
            open.drag = None;
            open.area = rounded(open.area);
        }
    }

    fn key(&self, key: &Key, held: bool) {
        let mut open = self.open;
        let changed = |keys: &mut Keys| match key {
            Key::Named(NamedKey::Shift) => keys.shift = held,
            Key::Named(NamedKey::Alt) => keys.option = held,
            Key::Character(typed) if typed == " " => keys.space = held,
            _ => {}
        };
        let mut keys = match open.peek().as_ref() {
            Some(open) => open.keys,
            None => return,
        };
        changed(&mut keys);
        if let Some(open) = open.write().as_mut().filter(|open| open.keys != keys) {
            open.keys = keys;
        }
    }

    fn begin(&self) {
        let (mut open, mut counted) = (self.open, self.counted);
        let timer = self.options.peek().timer;
        let ready = open.peek().as_ref().is_some_and(|open| {
            let [.., wide, tall] = rounded(open.area);
            open.seconds_left.is_none()
                && (open.mode != Mode::Window || open.hovered.is_some())
                && (!open.mode.selects() || wide >= 1.0 && tall >= 1.0)
        });
        if !ready {
            return;
        }
        if timer == 0 {
            return self.shoot();
        }
        if let Some(open) = open.write().as_mut() {
            open.seconds_left = Some(timer);
        }
        *counted.write() += 1;
        let counting = *counted.peek();
        let session = self.clone();
        spawn_in_window(async move {
            loop {
                async_io::Timer::after(Duration::from_secs(1)).await;
                let left = open.peek().as_ref().and_then(|open| open.seconds_left);
                match left.filter(|_| *counted.peek() == counting) {
                    Some(left) if left > 1 => {
                        if let Some(open) = open.write().as_mut() {
                            open.seconds_left = Some(left - 1);
                        }
                    }
                    Some(_) => return session.shoot(),
                    None => return,
                }
            }
        });
    }

    fn shoot(&self) {
        let mut open = self.open;
        let Some(shot) = open.write().take() else {
            return;
        };
        let options = self.options.peek().clone();
        let area = rounded(shot.area);
        stored(malaysia_config::store(
            DOMAIN,
            "mode",
            Screenshot::MODES[shot.mode as usize],
        ));
        if shot.mode.selects() && options.remember_selection {
            stored(malaysia_config::store(
                DOMAIN,
                "selection",
                area.map(|edge| edge as i64).to_vec(),
            ));
        }
        let [x, y, wide, tall] = area.map(f64::from);
        match (shot.mode, shot.hovered) {
            (Mode::Screen, _) => ask("TakeScreen", (false,)),
            (Mode::Window, Some((window, ..))) => {
                ask("TakeWindow", (window, !shot.keys.option, false))
            }
            (Mode::Window, None) => ask("Cancel", ()),
            (Mode::Portion, _) => ask(
                "TakeArea",
                (self.display.clone(), (x, y, wide, tall), false),
            ),
            (Mode::RecordScreen, _) => self.record(None, &options),
            (Mode::RecordPortion, _) => self.record(Some(area), &options),
        }
    }

    fn record(&self, area: Option<Area>, options: &Screenshot) {
        let (width, height) = *self.screen.peek();
        let beside = std::env::current_exe().map(|shell| shell.with_file_name(RECORDER));
        let mut recorder = Command::new(beside.unwrap_or_else(|_| RECORDER.into()));
        if !self.display.is_empty() {
            recorder.args(["--display", self.display.as_str()]);
        }
        if let Some([x, y, wide, tall]) = area {
            let part = [x / width, y / height, wide / width, tall / height];
            recorder.args(["--area", &part.map(|edge| edge.to_string()).join(",")]);
        }
        if options.microphone {
            recorder.arg("--microphone");
        }
        if options.show_pointer {
            recorder.arg("--pointer");
        }
        let calls = self.calls.clone();
        ask("Cancel", ());
        spawn_in_window(async move {
            let named = capture("NewRecording", &())
                .await
                .and_then(|reply| reply.body().deserialize::<String>());
            let path = match named {
                Ok(path) => path,
                Err(error) => return eprintln!("the recording has no file: {error}"),
            };
            std::thread::spawn(move || match recorder.arg(&path).status() {
                Ok(ended) if ended.success() => {
                    let _ = calls.unbounded_send(Call::Saved(path.into()));
                }
                ended => {
                    eprintln!("the screen was not recorded: {ended:?}");
                    let _ = std::fs::remove_file(&path);
                }
            });
        });
    }

    fn set(&self, id: &str) {
        let mut kept = self.options;
        let options = kept.peek().clone();
        let switched = match id {
            "floating-thumbnail" => !options.floating_thumbnail,
            "remember-selection" => !options.remember_selection,
            _ => !options.show_pointer,
        };
        stored(match id.split_once(' ') {
            Some(("location", place)) => malaysia_config::store(DOMAIN, "location", place),
            Some(("timer", seconds)) => {
                malaysia_config::store(DOMAIN, "timer", seconds.parse::<i64>().unwrap_or(0))
            }
            Some(("microphone", recorded)) => {
                malaysia_config::store(DOMAIN, "microphone", recorded == "on")
            }
            _ if id == OTHER_LOCATION => return self.choose_folder(),
            _ => malaysia_config::store(DOMAIN, id, switched),
        });
        kept.set(Screenshot::load());
    }

    fn choose_folder(&self) {
        self.close();
        spawn_in_window(async move {
            let chosen = bk::portal::open_files(tr!("screenshot-save-to"), false, true).await;
            if let Some(folder) = chosen.and_then(|folders| folders.into_iter().next()) {
                stored(malaysia_config::store(
                    DOMAIN,
                    "location",
                    folder.to_string_lossy().into_owned(),
                ));
            }
        });
    }

    fn float(&self, path: PathBuf) {
        let (mut thumbnail, mut floated) = (self.thumbnail, self.floated);
        if !Screenshot::load().floating_thumbnail {
            return;
        }
        *floated.write() += 1;
        let floating = *floated.peek();
        thumbnail.set(Some(path));
        spawn_in_window(async move {
            async_io::Timer::after(Duration::from_millis(SCREENSHOT_THUMBNAIL_MS)).await;
            if *floated.peek() == floating {
                thumbnail.set(None);
            }
        });
    }
}

fn radio(id: String, label: impl Into<Cow<'static, str>>, chosen: bool) -> MenuItem {
    MenuItem::action(id, label).with_check(CheckState::Radio(chosen))
}

fn options_menu(options: &Screenshot, records: bool) -> Vec<MenuItem> {
    let places = [
        (Screenshot::DESKTOP, tr!("screenshot-desktop")),
        (Screenshot::DOCUMENTS, tr!("screenshot-documents")),
        (Screenshot::CLIPBOARD, tr!("screenshot-clipboard")),
    ];
    let mut items = vec![MenuItem::header(tr!("screenshot-save-to"))];
    items.extend(places.into_iter().map(|(place, label)| {
        radio(
            format!("location {place}"),
            label,
            options.location == place,
        )
        .with_enabled(!records || place != Screenshot::CLIPBOARD)
    }));
    let folder = Path::new(&options.location);
    if let Some(name) = folder.file_name().filter(|_| folder.is_absolute()) {
        let id = format!("location {}", options.location);
        items.push(radio(id, name.to_string_lossy().into_owned(), true));
    }
    items.push(MenuItem::action(
        OTHER_LOCATION,
        tr!("screenshot-other-location"),
    ));
    items.push(MenuItem::Separator);
    items.push(MenuItem::header(tr!("screenshot-timer")));
    items.extend(Screenshot::TIMERS.map(|seconds| {
        let label = match seconds {
            0 => tr!("screenshot-none").into(),
            seconds => tr!("screenshot-seconds", seconds = seconds),
        };
        radio(format!("timer {seconds}"), label, options.timer == seconds)
    }));
    if records {
        items.push(MenuItem::Separator);
        items.push(MenuItem::header(tr!("screenshot-microphone")));
        items.push(radio(
            "microphone off".to_owned(),
            tr!("screenshot-none"),
            !options.microphone,
        ));
        items.push(radio(
            "microphone on".to_owned(),
            tr!("screenshot-sound-input"),
            options.microphone,
        ));
    }
    items.push(MenuItem::Separator);
    items.push(MenuItem::header(tr!("screenshot-options")));
    let switched = [
        options.floating_thumbnail,
        options.remember_selection,
        options.show_pointer,
    ];
    items.extend(SWITCHES.iter().zip(switched).map(|((id, label), on)| {
        MenuItem::action(*id, label()).with_check(CheckState::Checkbox(on))
    }));
    items
}

fn glyph(svg: &'static [u8], ink: Rgba) -> Image {
    Image::data(svg)
        .rendering_mode(TemplateRenderingMode::Template)
        .color(ink)
        .size(SCREENSHOT_TOOL_GLYPH)
}

fn tool(title: &'static str, chosen: bool, picture: Image, on_press: impl Fn() + 'static) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(title)
        .width(Size::px(SCREENSHOT_TOOL_WIDTH))
        .height(Size::px(SCREENSHOT_TOOL_HEIGHT))
        .center()
        .corner_radius(continuous_corner(SCREENSHOT_TOOL_RADIUS))
        .background(color(match chosen {
            true => Palette::current().system_fill,
            false => Rgba::TRANSPARENT,
        }))
        .on_press(move |_| on_press())
        .child(picture)
}

fn rule() -> Rect {
    rect()
        .width(Size::px(HAIRLINE))
        .height(Size::px(SCREENSHOT_TOOL_HEIGHT - 2.0 * SCREENSHOT_GAP))
        .margin(Gaps::new(0.0, SCREENSHOT_GAP, 0.0, SCREENSHOT_GAP))
        .background(color(Palette::current().separator))
}

fn placed([x, y, wide, tall]: Area) -> Rect {
    rect()
        .position(Position::new_absolute().left(x).top(y))
        .width(Size::px(wide))
        .height(Size::px(tall))
        .interactive(false)
}

fn marks(shown: &Open, (width, height): Point) -> Vec<Rect> {
    if shown.mode == Mode::Window {
        let tint = Rgba {
            a: SCREENSHOT_WINDOW_TINT,
            ..Palette::current().accent
        };
        let hovered = shown.hovered.map(|(_, x, y, wide, tall)| {
            placed([x as f32, y as f32, wide as f32, tall as f32]).background(color(tint))
        });
        return hovered.into_iter().collect();
    }
    if !shown.mode.selects() {
        return Vec::new();
    }
    let [x, y, wide, tall] = shown.area;
    let around = [
        [0.0, 0.0, width, y],
        [0.0, y + tall, width, height - y - tall],
        [0.0, y, x, tall],
        [x + wide, y, width - x - wide, tall],
    ];
    let mut marks: Vec<Rect> = around
        .into_iter()
        .map(|dim| placed(dim).background(color(SCREENSHOT_DIM)))
        .collect();
    let line = Border::new()
        .width(SCREENSHOT_BORDER_WIDTH as f32)
        .alignment(BorderAlignment::Outer)
        .fill(color(SCREENSHOT_BORDER));
    marks.push(placed(shown.area).layer(LINE_LAYER).border(line));
    let half = SCREENSHOT_HANDLE / 2.0;
    let solid = Rgba {
        a: 1.0,
        ..SCREENSHOT_BORDER
    };
    marks.extend(handles(shown.area).map(|(x, y)| {
        placed([x - half, y - half, SCREENSHOT_HANDLE, SCREENSHOT_HANDLE])
            .layer(HANDLE_LAYER)
            .corner_radius(half)
            .background(color(solid))
            .border(
                Border::new()
                    .width(HAIRLINE)
                    .alignment(BorderAlignment::Inner)
                    .fill(color(SCREENSHOT_DIM)),
            )
    }));
    if shown.drag.is_some() {
        let [_, _, wide, tall] = rounded(shown.area);
        let measure = text(format!("{wide} × {tall}"), CAPTION, SCREENSHOT_BORDER);
        marks.push(
            rect()
                .position(
                    Position::new_absolute()
                        .left(x + wide + SCREENSHOT_GAP)
                        .top(y + tall + SCREENSHOT_GAP),
                )
                .layer(LINE_LAYER)
                .interactive(false)
                .padding(Gaps::new_all(SCREENSHOT_GAP))
                .corner_radius(SCREENSHOT_GAP)
                .background(color(SCREENSHOT_DIM))
                .child(measure),
        );
    }
    marks
}

fn picture_shape(path: &Path) -> Option<(f32, f32)> {
    use std::io::Read;
    let mut header = [0u8; 24];
    std::fs::File::open(path)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    let side = |at: usize| {
        u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]])
    };
    (header.starts_with(b"\x89PNG") && side(20) > 0).then(|| (side(16) as f32, side(20) as f32))
}

#[derive(PartialEq)]
struct Thumbnail {
    path: PathBuf,
    area: Area,
    on_open: Callback<(), ()>,
}

impl Component for Thumbnail {
    fn render(&self) -> impl IntoElement {
        let drag = use_drag_source();
        let [x, y, wide, tall] = self.area;
        let picture = match picture_shape(&self.path) {
            Some(_) => Image::contents_of_file(&self.path).frame(wide, tall),
            None => Image::system(Symbol::Film).size(SCREENSHOT_TOOL_GLYPH),
        };
        let (path, on_open) = (self.path.clone(), self.on_open.clone());
        let card = rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("screenshot-thumbnail"))
            .position(Position::new_absolute().left(x).top(y))
            .layer(BAR_LAYER)
            .width(Size::px(wide))
            .height(Size::px(tall))
            .center()
            .overflow(Overflow::Clip)
            .corner_radius(SCREENSHOT_THUMBNAIL_RADIUS)
            .background(color(Palette::current().content_background))
            .border(
                Border::new()
                    .width(SCREENSHOT_BORDER_WIDTH as f32)
                    .alignment(BorderAlignment::Outer)
                    .fill(color(SCREENSHOT_BORDER)),
            )
            .on_press(move |_| on_open.call(()))
            .child(picture);
        drag.attach(card, move || DragPayload::Files(vec![path.clone()]))
    }
}

fn thumbnail_area(path: &Path, (width, height): Point) -> Area {
    let (wide, tall) = picture_shape(path).unwrap_or((width, height));
    let tall = (SCREENSHOT_THUMBNAIL_WIDTH * tall / wide.max(1.0)).round();
    [
        width - SCREENSHOT_THUMBNAIL_MARGIN - SCREENSHOT_THUMBNAIL_WIDTH,
        height - SCREENSHOT_THUMBNAIL_MARGIN - tall,
        SCREENSHOT_THUMBNAIL_WIDTH,
        tall,
    ]
}

struct Toolbar {
    strip: StripHandle,
}

impl App for Toolbar {
    fn render(&self) -> impl IntoElement {
        let open = use_state(|| None::<Open>);
        let options = use_state(Screenshot::load);
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let mut menu = use_state(|| None::<PopupId>);
        let thumbnail = use_state(|| None::<PathBuf>);
        let counted = use_state(|| 0u32);
        let floated = use_state(|| 0u32);
        let mut bar_size = use_state(|| (0.0f32, 0.0f32));
        let mut options_at = use_state(Bounds::default);
        let session = use_hook(|| {
            let (calls, mut called) = unbounded();
            let session = Session {
                open,
                options,
                screen,
                menu,
                thumbnail,
                counted,
                floated,
                display: self.strip.display.clone(),
                calls: calls.clone(),
            };
            std::thread::spawn(move || {
                if let Err(error) = async_io::block_on(serve(calls)) {
                    eprintln!("the Screenshot toolbar cannot be opened: {error}");
                }
            });
            let serving = session.clone();
            spawn_in_window(async move {
                while let Some(call) = called.next().await {
                    match call {
                        Call::Open => serving.show(),
                        Call::Saved(path) => serving.float(path),
                    }
                }
            });
            session
        });
        let palette = Palette::current();
        let (width, height) = *screen.read();
        let shown = open.read().clone();
        let floating = thumbnail
            .read()
            .clone()
            .map(|path| (thumbnail_area(&path, (width, height)), path));
        let (bar_width, bar_height) = *bar_size.read();
        let bar_at = [
            ((width - bar_width) / 2.0).round(),
            height - SCREENSHOT_BAR_BOTTOM - SCREENSHOT_BAR_HEIGHT,
            bar_width,
            bar_height,
        ];
        let plate = shown
            .as_ref()
            .filter(|_| bar_width > 0.0)
            .map(|_| bar_at.map(|edge| edge as i32));
        let input = match (&shown, &floating) {
            (Some(_), _) => Some([0, 0, width as i32, height as i32]),
            (None, Some((area, _))) => Some(area.map(|edge| edge as i32)),
            (None, None) => None,
        };
        use_side_effect_with_deps(&(input, shown.is_some()), {
            let strip = self.strip.clone();
            move |(input, taking_keys)| {
                strip.take_keys(*taking_keys);
                strip.input(input.as_slice());
            }
        });
        let revision = plate.map_or(0, |[left, _, wide, _]| (wide as u64) << 32 | left as u64);
        let glass = Canvas::new(revision, {
            let strip = self.strip.clone();
            move |_| strip.plate(SCREENSHOT_BAR_RADIUS as u32, plate.as_slice(), 1.0)
        });
        let surface = shown.as_ref().map(|shown| {
            let session = session.clone();
            rect()
                .position(Position::new_absolute().left(0.0).top(0.0))
                .width(Size::px(width))
                .height(Size::px(height))
                .on_pointer_down(move |event: Event<PointerEventData>| {
                    let at = event.global_location();
                    session.press((at.x as f32, at.y as f32));
                })
                .children(
                    marks(shown, (width, height))
                        .into_iter()
                        .map(IntoElement::into_element),
                )
        });
        let bar = shown.as_ref().map(|shown| {
            let records = shown.mode.records();
            let tools = TOOLS.iter().map(|(mode, svg, title)| {
                let (session, mode) = (session.clone(), *mode);
                tool(
                    title(),
                    shown.mode == mode,
                    glyph(svg, palette.label),
                    move || session.choose(mode),
                )
            });
            let mut tools: Vec<Element> = tools.map(IntoElement::into_element).collect();
            tools.insert(3, rule().into_element());
            let close = {
                let session = session.clone();
                tool(
                    tr!("screenshot-close"),
                    false,
                    Image::system(Symbol::XMark).size(SCREENSHOT_TOOL_GLYPH),
                    move || session.close(),
                )
            };
            let opens_options = {
                let (session, items) = (session.clone(), options_menu(&options.read(), records));
                move |_| {
                    if session.close_menu() {
                        return;
                    }
                    let choosing = session.clone();
                    let opened = pop_up_tracking(
                        items.clone(),
                        *options_at.peek(),
                        Callback::new(move |id: String| choosing.set(&id)),
                        move || {
                            let mut menu = menu;
                            if let Some(mut open) = menu.try_write() {
                                *open = None;
                            }
                        },
                    );
                    menu.set(Some(opened));
                }
            };
            let options_button = rect()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("screenshot-options"))
                .height(Size::px(SCREENSHOT_TOOL_HEIGHT))
                .padding(Gaps::new(
                    0.0,
                    SCREENSHOT_BAR_PADDING,
                    0.0,
                    SCREENSHOT_BAR_PADDING,
                ))
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(SCREENSHOT_GAP)
                .corner_radius(continuous_corner(SCREENSHOT_TOOL_RADIUS))
                .on_sized(move |event: Event<SizedEventData>| {
                    options_at.set_if_modified(event.area);
                })
                .on_press(opens_options)
                .child(text(tr!("screenshot-options"), BODY, palette.label))
                .child(
                    Image::system(Symbol::ChevronDown)
                        .color(palette.secondary_label)
                        .size(SCREENSHOT_TOOL_GLYPH / 2.0),
                );
            let label = match (shown.seconds_left, records) {
                (Some(seconds), _) => seconds.to_string(),
                (None, true) => tr!("screenshot-record").into(),
                (None, false) => tr!("screenshot-capture").into(),
            };
            let counting = shown.seconds_left.is_some();
            let begins = {
                let session = session.clone();
                move |_| match counting {
                    true => session.cancel(),
                    false => session.begin(),
                }
            };
            edge(rect(), resolved().scheme.is_dark())
                .a11y_role(AccessibilityRole::Toolbar)
                .a11y_alt(tr!("screenshot-toolbar"))
                .opacity(if bar_width > 0.0 { 1.0 } else { 0.0 })
                .position(Position::new_absolute().left(bar_at[0]).top(bar_at[1]))
                .layer(BAR_LAYER)
                .height(Size::px(SCREENSHOT_BAR_HEIGHT))
                .padding(Gaps::new(
                    0.0,
                    SCREENSHOT_BAR_PADDING,
                    0.0,
                    SCREENSHOT_BAR_PADDING,
                ))
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(SCREENSHOT_GAP)
                .corner_radius(continuous_corner(SCREENSHOT_BAR_RADIUS))
                .background(color(veil()))
                .on_sized(move |event: Event<SizedEventData>| {
                    bar_size.set_if_modified((event.area.width(), event.area.height()));
                })
                .child(close)
                .child(rule())
                .children(tools)
                .child(rule())
                .child(options_button)
                .child(
                    Button::new(label)
                        .disabled(shown.mode == Mode::Window)
                        .on_press(begins),
                )
        });
        let floating = floating.map(|(area, path)| {
            let opened = path.clone();
            Thumbnail {
                path,
                area,
                on_open: Callback::new(move |_| {
                    let mut thumbnail = thumbnail;
                    thumbnail.set(None);
                    spawn_in_window(bk::portal::open_file(opened.clone(), false));
                }),
            }
        });
        let (pointing, releasing) = (session.clone(), session.clone());
        let (pressing, lifting) = (session.clone(), session);
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| {
                screen.set_if_modified((event.area.width(), event.area.height()));
            })
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                let at = event.global_location();
                pointing.point((at.x as f32, at.y as f32));
            })
            .on_global_pointer_up(move |_| releasing.release())
            .on_global_key_down(move |event: Event<KeyboardEventData>| match &event.key {
                Key::Named(NamedKey::Escape) => pressing.cancel(),
                Key::Named(NamedKey::Enter) => pressing.begin(),
                key => pressing.key(key, true),
            })
            .on_global_key_up(move |event: Event<KeyboardEventData>| lifting.key(&event.key, false))
            .child(glass)
            .maybe_child(surface)
            .maybe_child(bar)
            .maybe_child(floating)
    }
}
