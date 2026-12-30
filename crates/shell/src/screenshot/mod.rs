pub mod recording;
mod replay;
mod selection;

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::{Mutex, Once};
use std::time::Duration;

use bk::canvas::{Canvas, CanvasContext};
use bk::drag::{DragPayload, use_drag_source};
use bk::extension::connection;
use bk::menu::{CheckState, MenuItem, measure_text_weight, pop_up_tracking};
use bk::platform::{PopupId, Popups, RunError};
use bk::prelude::{Animation, Button, ControlSize, Palette, use_animated, use_animated_opacity};
use bk::style::{continuous_corner, text};
use bk::styles::{ButtonStyle, CornerStyle, Shape};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use bk::theme::{color, resolved};
use config::Screenshot;
use ctdesign::{BODY, CAPTION, HAIRLINE, HEADLINE, Rgba, SUBHEADLINE, TOOLTIP};
use design::{
    NOTIFICATION_VEIL_DARK, SCREENSHOT_BAR_BOTTOM, SCREENSHOT_BAR_HEIGHT, SCREENSHOT_BAR_LEADING,
    SCREENSHOT_BAR_RADIUS, SCREENSHOT_BAR_TRAILING, SCREENSHOT_BAR_VEIL_LIGHT, SCREENSHOT_BORDER,
    SCREENSHOT_BORDER_GAP, SCREENSHOT_BORDER_WIDTH, SCREENSHOT_CHEVRON, SCREENSHOT_CLOSE,
    SCREENSHOT_CLOSE_GAP, SCREENSHOT_DASH, SCREENSHOT_DIM, SCREENSHOT_GAP, SCREENSHOT_HANDLE,
    SCREENSHOT_HANDLE_FILL, SCREENSHOT_HANDLE_REACH, SCREENSHOT_LABEL_GAP, SCREENSHOT_MODE_MS,
    SCREENSHOT_OPTIONS_GAP, SCREENSHOT_RECORD_GAP, SCREENSHOT_RULE_GAP, SCREENSHOT_RULE_HEIGHT,
    SCREENSHOT_THUMBNAIL_BORDER, SCREENSHOT_THUMBNAIL_BOTTOM, SCREENSHOT_THUMBNAIL_DRAG_SCALE,
    SCREENSHOT_THUMBNAIL_EDGE, SCREENSHOT_THUMBNAIL_FADE_MS, SCREENSHOT_THUMBNAIL_LEAVE_MS,
    SCREENSHOT_THUMBNAIL_MARGIN, SCREENSHOT_THUMBNAIL_MS, SCREENSHOT_THUMBNAIL_RADIUS,
    SCREENSHOT_THUMBNAIL_SHADOW, SCREENSHOT_THUMBNAIL_SHADOW_BLUR, SCREENSHOT_THUMBNAIL_SHADOW_Y,
    SCREENSHOT_THUMBNAIL_WIDTH, SCREENSHOT_TOOL_GLYPH, SCREENSHOT_TOOL_HEIGHT,
    SCREENSHOT_TOOL_RADIUS, SCREENSHOT_TOOL_WIDTH, SCREENSHOT_WINDOW_TINT,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use freya_engine::prelude::{
    Color4f, EncodedImageFormat, FilterMode, MipmapMode, Paint, PaintStyle, PathEffect, RRect,
    SamplingOptions, SkData, SkImage, SkRect, raster_n32_premul,
};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use torin::prelude::{Alignment, Area as Bounds, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::DynamicType;
use zbus::{MatchRule, MessageStream};

use crate::haibara::{edge, outline};
use crate::layer::{self, FOLDED, Strip, StripHandle, covered_screen};
use crate::localize::tr;
use crate::menubar::control_center::notify;
use crate::notifications::view::veil_of;
use selection::{Area, Drag, Keys, Point, contains, dragged, grabbed, handles, rounded};

pub const NAME: &str = "org.malaysia.Screenshot";
pub const PATH: &str = "/org/malaysia/Screenshot";
pub const CAPTURE: &str = "org.malaysia.Capture";
pub const CAPTURE_PATH: &str = "/org/malaysia/Capture";
pub const CAPTURE_INTERFACE: &str = "org.malaysia.Capture1";
const DOMAIN: &str = Screenshot::DOMAIN;
const OTHER_LOCATION: &str = "other-location";
pub(crate) const RECORDER: &str = "malaysia-record";
const LINE_LAYER: i16 = 1;
const HANDLE_LAYER: i16 = 2;
const BAR_LAYER: i16 = 4;
const TOOLS_LAYER: i16 = 5;
const DRAG_PICTURE_DENSITY: f32 = 2.0;
const MODE_CHANGE: Animation = Animation::Ease {
    duration_ms: SCREENSHOT_MODE_MS,
};
const THUMBNAIL_FADE: Animation = Animation::Ease {
    duration_ms: SCREENSHOT_THUMBNAIL_FADE_MS,
};
const THUMBNAIL_LEAVE: Animation = Animation::Ease {
    duration_ms: SCREENSHOT_THUMBNAIL_LEAVE_MS,
};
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
type Listing = (String, (i32, i32), Vec<Frame>);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Screen,
    Window,
    Portion,
    RecordScreen,
    RecordWindow,
    RecordPortion,
}

const TOOLS: [(Mode, &[u8], Title); 6] = [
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
        Mode::RecordWindow,
        include_bytes!("symbols/record-window.svg"),
        || tr!("screenshot-record-window"),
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
        matches!(
            self,
            Mode::RecordScreen | Mode::RecordWindow | Mode::RecordPortion
        )
    }

    fn picks_window(self) -> bool {
        matches!(self, Mode::Window | Mode::RecordWindow)
    }

    fn selects(self) -> bool {
        matches!(self, Mode::Portion | Mode::RecordPortion)
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Open {
    toolbar: String,
    display: String,
    screen: Point,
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
    Record,
    Saved(PathBuf),
    Unplugged,
}

static CALLS: Mutex<Vec<UnboundedSender<Call>>> = Mutex::new(Vec::new());

fn call(call: Call) {
    let mut calls = CALLS.lock().unwrap();
    calls.retain(|calls| !calls.is_closed());
    if let Some(calls) = calls.first() {
        let _ = calls.unbounded_send(call);
    }
}

fn calls() -> (UnboundedSender<Call>, UnboundedReceiver<Call>) {
    static SERVED: Once = Once::new();
    let (calls, called) = unbounded();
    CALLS.lock().unwrap().push(calls.clone());
    SERVED.call_once(|| {
        std::thread::spawn(|| {
            if let Err(error) = async_io::block_on(serve()) {
                eprintln!("the Screenshot toolbar cannot be opened: {error}");
            }
        });
    });
    (calls, called)
}

struct Calls;

#[zbus::interface(name = "org.malaysia.Screenshot", spawn = false)]
impl Calls {
    fn open(&self) {
        call(Call::Open);
    }

    async fn keep_replay(&self, wanted: bool) {
        replay::keep(wanted).await;
    }

    async fn save_replay(&self) {
        replay::save().await;
    }

    fn toggle_recording(&self) {
        let running = recording::list();
        for (id, ..) in &running {
            recording::stop(*id);
        }
        if running.is_empty() {
            call(Call::Record);
        }
    }

    async fn pause_recording(&self, recording: u32, paused: bool) {
        recording::pause(recording, paused).await;
    }

    fn stop_recording(&self, recording: u32) {
        recording::stop(recording);
    }

    #[zbus(property)]
    fn recordings(&self) -> Vec<recording::Told> {
        recording::list()
    }

    #[zbus(signal)]
    async fn replay_kept(emitter: &SignalEmitter<'_>, recording: bool) -> zbus::Result<()>;
}

async fn serve() -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Calls).await?;
    connection.request_name(NAME).await?;
    let told = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(CAPTURE)?
        .interface(CAPTURE_INTERFACE)?
        .build();
    let mut told = MessageStream::for_match_rule(told, &connection, None).await?;
    while let Some(message) = told.next().await {
        let message = message?;
        match message.header().member().map(|member| member.as_str()) {
            Some("Saved") => {
                if let Ok(path) = message.body().deserialize::<String>() {
                    call(Call::Saved(path.into()));
                }
            }
            Some("Stopped") => replay::keep(false).await,
            _ => {}
        }
    }
    Ok(())
}

pub fn open() -> zbus::Result<()> {
    tell("Open", &())
}

pub fn keep_replay(wanted: bool) -> zbus::Result<()> {
    tell("KeepReplay", &(wanted,))
}

pub fn save_replay() -> zbus::Result<()> {
    tell("SaveReplay", &())
}

pub fn pause_recording(recording: u32, paused: bool) -> zbus::Result<()> {
    tell("PauseRecording", &(recording, paused))
}

pub fn stop_recording(recording: u32) -> zbus::Result<()> {
    tell("StopRecording", &(recording,))
}

pub fn follow_replay(kept: impl Fn(bool) + Send + 'static) {
    std::thread::spawn(move || {
        let followed = async_io::block_on(async {
            let told = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(NAME)?
                .interface(NAME)?
                .member("ReplayKept")?
                .build();
            let mut told = MessageStream::for_match_rule(told, &connection().await?, None).await?;
            while let Some(message) = told.next().await {
                if let Ok(recording) = message?.body().deserialize::<bool>() {
                    kept(recording);
                }
            }
            zbus::Result::Ok(())
        });
        if let Err(error) = followed {
            eprintln!("the replay is not followed: {error}");
        }
    });
}

fn tell<B>(member: &str, body: &B) -> zbus::Result<()>
where
    B: serde::Serialize + DynamicType,
{
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), member, body)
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

async fn listing(display: String) -> zbus::Result<Listing> {
    capture("Windows", &(display,)).await?.body().deserialize()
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

fn recorder() -> Command {
    let beside = std::env::current_exe().map(|shell| shell.with_file_name(RECORDER));
    Command::new(beside.unwrap_or_else(|_| RECORDER.into()))
}

fn disk_filled(recorder_exit: Option<i32>) -> bool {
    recorder_exit.is_some_and(|errno| {
        matches!(
            std::io::Error::from_raw_os_error(errno).kind(),
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded
        )
    })
}

fn tell_of_failed_recording(path: &Path, disk_filled: bool) {
    let reason = match disk_filled {
        true => tr!("screenshot-recording-full"),
        false => tr!("screenshot-recording-error"),
    };
    let (summary, body) = match std::fs::metadata(path).is_ok_and(|file| file.len() > 0) {
        true => (
            tr!("screenshot-recording-stopped"),
            tr!(
                "screenshot-recording-kept",
                reason = reason,
                file = path.file_name().unwrap_or_default().to_string_lossy()
            ),
        ),
        false => {
            let _ = std::fs::remove_file(path);
            (tr!("screenshot-recording-failed"), reason.to_owned())
        }
    };
    if let Err(error) = notify(tr!("screenshot-toolbar"), "", summary, &body) {
        eprintln!("the failed recording's notification was not posted: {error}");
    }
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
        anchor: Anchor::Top | Anchor::Left,
        size: FOLDED,
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: Some((SCREENSHOT_BAR_RADIUS as u32, 0)),
        glass: false,
    };
    let shared = OnceCell::new();
    layer::run_on_every_output(strip, move |_, strip| {
        strip.input(&[]);
        let shared = *shared.get_or_init(|| Shared {
            open: State::create_global(None),
            options: State::create_global(Screenshot::load()),
            menu: State::create_global(None),
            thumbnail: State::create_global(None),
            leaving: State::create_global(false),
            counted: State::create_global(0),
            floated: State::create_global(0),
        });
        AppComponent::new(Toolbar { shared, strip })
    })
}

fn first_area(options: &Screenshot, (width, height): Point) -> [f32; 4] {
    options
        .selection
        .filter(|_| options.remember_selection)
        .map(|area| area.map(|edge| edge as f32))
        .filter(|[x, y, wide, tall]| x + wide <= width && y + tall <= height)
        .unwrap_or([width / 4.0, height / 4.0, width / 2.0, height / 2.0])
}

#[derive(Clone, Copy, PartialEq)]
struct Shared {
    open: State<Option<Open>>,
    options: State<Screenshot>,
    menu: State<Option<PopupId>>,
    thumbnail: State<Option<(String, PathBuf)>>,
    leaving: State<bool>,
    counted: State<u32>,
    floated: State<u32>,
}

#[derive(Clone)]
struct Session {
    shared: Shared,
    screen: State<Point>,
    display: String,
}

impl Deref for Session {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.shared
    }
}

impl Open {
    fn move_to(&mut self, display: &str, screen: Point, options: &Screenshot) {
        self.display = display.to_owned();
        self.screen = screen;
        self.area = first_area(options, screen);
        self.windows.clear();
        self.hovered = None;
    }
}

impl Session {
    fn show(&self) {
        let (mut open, mut options) = (self.open, self.options);
        if open.peek().is_some() {
            return;
        }
        spawn_in_window(async move {
            let (display, (width, height), windows) = match listing(String::new()).await {
                Ok(listed) => listed,
                Err(error) => return eprintln!("the display to capture is not known: {error}"),
            };
            if open.peek().is_some() {
                return;
            }
            let loaded = Screenshot::load();
            let screen = (width as f32, height as f32);
            open.set(Some(Open {
                toolbar: display.clone(),
                display,
                screen,
                mode: Mode::named(&loaded.mode),
                area: first_area(&loaded, screen),
                drag: None,
                keys: Keys::default(),
                windows,
                hovered: None,
                seconds_left: None,
            }));
            options.set(loaded);
        });
    }

    fn record_screen(&self) {
        let session = self.clone();
        spawn_in_window(async move {
            let (display, (width, height), windows) = match listing(String::new()).await {
                Ok(listed) => listed,
                Err(error) => return eprintln!("the display to record is not known: {error}"),
            };
            let shot = Open {
                toolbar: display.clone(),
                display,
                screen: (width as f32, height as f32),
                mode: Mode::RecordScreen,
                area: [0.0; 4],
                drag: None,
                keys: Keys::default(),
                windows,
                hovered: None,
                seconds_left: None,
            };
            session.record(&shot, None, None, &Screenshot::load());
        });
    }

    fn list_windows(&self) {
        let (mut open, display) = (self.open, self.display.clone());
        spawn_in_window(async move {
            match listing(display).await {
                Ok((display, _, windows)) => {
                    if let Some(open) = open.write().as_mut().filter(|open| open.display == display)
                    {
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
            if !mode.selects() && open.display != self.display {
                open.move_to(&self.display, *self.screen.peek(), &self.options.peek());
            }
        }
        if mode.picks_window() {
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
            let area = (open.display == self.display).then_some(open.area);
            if area.is_none() {
                open.move_to(&self.display, *self.screen.peek(), &self.options.peek());
            }
            open.drag = Some(grabbed(area, at, SCREENSHOT_HANDLE_REACH));
        }
    }

    fn point(&self, at: Point) {
        let mut open = self.open;
        let screen = *self.screen.peek();
        let entered = open.peek().as_ref().is_some_and(|open| {
            !open.mode.selects() && open.seconds_left.is_none() && open.display != self.display
        });
        let moved = open.peek().as_ref().and_then(|open| {
            let mut moved = open.clone();
            if entered {
                moved.move_to(&self.display, screen, &self.options.peek());
            }
            if let Some(drag) = open.drag {
                moved.area = dragged(drag, at, open.keys, screen);
            }
            if open.mode.picks_window() && open.seconds_left.is_none() {
                let under = |(_, x, y, wide, tall): &&Frame| {
                    contains([*x as f32, *y as f32, *wide as f32, *tall as f32], at)
                };
                moved.hovered = moved.windows.iter().find(under).copied();
            }
            (moved != *open).then_some(moved)
        });
        if moved.is_some() {
            open.set(moved);
        }
        if entered {
            self.list_windows();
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
                && (!open.mode.picks_window() || open.hovered.is_some())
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
        stored(config::store(
            DOMAIN,
            "mode",
            Screenshot::MODES[shot.mode as usize],
        ));
        if shot.mode.selects() && options.remember_selection {
            stored(config::store(
                DOMAIN,
                "selection",
                area.map(|edge| edge as i64).to_vec(),
            ));
        }
        let [x, y, wide, tall] = area.map(f64::from);
        match (shot.mode, shot.hovered) {
            (Mode::Screen, _) => ask("TakeScreen", (shot.display, false)),
            (Mode::Window, Some((window, ..))) => {
                ask("TakeWindow", (window, !shot.keys.option, false))
            }
            (Mode::Window | Mode::RecordWindow, None) => ask("Cancel", ()),
            (Mode::Portion, _) => ask("TakeArea", (shot.display, (x, y, wide, tall), false)),
            (Mode::RecordScreen, _) => self.record(&shot, None, None, &options),
            (Mode::RecordWindow, Some((window, ..))) => {
                self.record(&shot, None, Some(window), &options)
            }
            (Mode::RecordPortion, _) => self.record(&shot, Some(area), None, &options),
        }
    }

    fn record(&self, shot: &Open, area: Option<Area>, window: Option<u32>, options: &Screenshot) {
        let (width, height) = shot.screen;
        let mut recorder = recorder();
        if window.is_none() {
            recorder.args(["--display", shot.display.as_str()]);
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
        ask("Cancel", ());
        spawn_in_window(async move {
            if let Some(window) = window {
                let offered = capture("OfferWindow", &(window,))
                    .await
                    .and_then(|reply| reply.body().deserialize::<String>());
                match offered {
                    Ok(window) => recorder.args(["--window", &window]),
                    Err(error) => return eprintln!("the window cannot be recorded: {error}"),
                };
            }
            let named = capture("NewRecording", &())
                .await
                .and_then(|reply| reply.body().deserialize::<String>());
            let path = match named {
                Ok(path) => path,
                Err(error) => return eprintln!("the recording has no file: {error}"),
            };
            std::thread::spawn(move || recording::tend(recorder, path.into()));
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
            Some(("location", place)) => config::store(DOMAIN, "location", place),
            Some(("timer", seconds)) => {
                config::store(DOMAIN, "timer", seconds.parse::<i64>().unwrap_or(0))
            }
            Some(("microphone", recorded)) => config::store(DOMAIN, "microphone", recorded == "on"),
            _ if id == OTHER_LOCATION => return self.choose_folder(),
            _ => config::store(DOMAIN, id, switched),
        });
        kept.set(Screenshot::load());
    }

    fn choose_folder(&self) {
        self.close();
        spawn_in_window(async move {
            let chosen = bk::portal::open_files(tr!("screenshot-save-to"), false, true).await;
            if let Some(folder) = chosen.and_then(|folders| folders.into_iter().next()) {
                stored(config::store(
                    DOMAIN,
                    "location",
                    folder.to_string_lossy().into_owned(),
                ));
            }
        });
    }

    fn float(&self, path: PathBuf) {
        let (mut thumbnail, mut leaving, mut floated) =
            (self.thumbnail, self.leaving, self.floated);
        if !Screenshot::load().floating_thumbnail {
            return;
        }
        let session = self.clone();
        spawn_in_window(async move {
            let display = match listing(String::new()).await {
                Ok((display, ..)) => display,
                Err(error) => return eprintln!("the thumbnail has no display: {error}"),
            };
            *floated.write() += 1;
            let floating = *floated.peek();
            leaving.set(false);
            thumbnail.set(Some((display, path)));
            async_io::Timer::after(Duration::from_millis(SCREENSHOT_THUMBNAIL_MS)).await;
            if *floated.peek() == floating {
                session.leave();
            }
        });
    }

    fn leave(&self) {
        let (mut thumbnail, mut leaving, floated) = (self.thumbnail, self.leaving, self.floated);
        if *leaving.peek() {
            return;
        }
        let floating = *floated.peek();
        leaving.set(true);
        spawn_in_window(async move {
            async_io::Timer::after(Duration::from_millis(SCREENSHOT_THUMBNAIL_LEAVE_MS)).await;
            if *floated.peek() == floating {
                thumbnail.set(None);
            }
        });
    }
}

fn radio(id: String, label: impl Into<Cow<'static, str>>, chosen: bool) -> MenuItem {
    MenuItem::action(id, label).with_check(CheckState::Checkbox(chosen))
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
    let mut switches = SWITCHES.iter().zip(switched).map(|((id, label), on)| {
        MenuItem::action(*id, label()).with_check(CheckState::Checkbox(on))
    });
    items.extend(switches.by_ref().take(2));
    items.push(MenuItem::Separator);
    items.push(MenuItem::header(match records {
        true => tr!("screenshot-record"),
        false => tr!("screenshot-capture"),
    }));
    items.extend(switches);
    items
}

fn glyph(svg: &'static [u8], ink: Rgba) -> Image {
    Image::data(svg)
        .rendering_mode(TemplateRenderingMode::Template)
        .color(ink)
        .size(SCREENSHOT_TOOL_GLYPH)
}

fn tool_label(title: &'static str) -> Rect {
    let resolved = resolved();
    let (fill, ink) = match (resolved.scheme.is_dark(), resolved.contrast) {
        (false, false) => (TOOLTIP.bg_light, TOOLTIP.ink_light),
        (true, false) => (TOOLTIP.bg_dark, TOOLTIP.ink_dark),
        (false, true) => (TOOLTIP.bg_contrast_light, TOOLTIP.ink_contrast_light),
        (true, true) => (TOOLTIP.bg_contrast_dark, TOOLTIP.ink_contrast_dark),
    };
    let weight = FontWeight::from(SUBHEADLINE.weight as i32);
    let written = measure_text_weight(title, SUBHEADLINE.size as f32, weight).ceil();
    let width = written + 2.0 * TOOLTIP.padding_x;
    let height = SUBHEADLINE.line_height as f32 + 2.0 * TOOLTIP.padding_y;
    let above_tool = (SCREENSHOT_BAR_HEIGHT - SCREENSHOT_TOOL_HEIGHT) / 2.0 + SCREENSHOT_LABEL_GAP;
    rect()
        .interactive(false)
        .position(
            Position::new_absolute()
                .left(((SCREENSHOT_TOOL_WIDTH - width) / 2.0).round())
                .top(-above_tool - height),
        )
        .width(Size::px(width))
        .height(Size::px(height))
        .center()
        .corner_radius(TOOLTIP.radius)
        .background(color(fill))
        .child(text(title, SUBHEADLINE, ink))
}

#[derive(PartialEq)]
struct Tool {
    title: &'static str,
    chosen: bool,
    svg: &'static [u8],
    on_press: Callback<(), ()>,
}

impl Component for Tool {
    fn render(&self) -> impl IntoElement {
        let lit = use_animated_opacity(f32::from(u8::from(self.chosen)), MODE_CHANGE);
        let palette = Palette::current();
        let on_press = self.on_press.clone();
        let mut labelled = use_state(|| false);
        let mut hovers = use_state(|| 0u32);
        let mut unlabel = move || {
            *hovers.write() += 1;
            labelled.set_if_modified(false);
        };
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.title)
            .on_pointer_enter(move |_| {
                unlabel();
                let hover = *hovers.peek();
                spawn(async move {
                    async_io::Timer::after(Duration::from_millis(TOOLTIP.delay_ms)).await;
                    if *hovers.peek() == hover {
                        labelled.set(true);
                    }
                });
            })
            .on_pointer_leave(move |_| unlabel())
            .on_pointer_down(move |_| unlabel())
            .width(Size::px(SCREENSHOT_TOOL_WIDTH))
            .height(Size::px(SCREENSHOT_TOOL_HEIGHT))
            .center()
            .corner_radius(continuous_corner(SCREENSHOT_TOOL_RADIUS))
            .background(color(Rgba {
                a: palette.system_fill.a * lit,
                ..palette.system_fill
            }))
            .on_press(move |_| on_press.call(()))
            .child(glyph(self.svg, palette.label))
            .maybe_child(labelled.read().then(|| tool_label(self.title)))
    }
}

fn rule() -> Rect {
    rect()
        .width(Size::px(HAIRLINE))
        .height(Size::px(SCREENSHOT_RULE_HEIGHT))
        .background(color(Palette::current().separator))
}

fn gap(width: f32) -> Rect {
    rect().width(Size::px(width))
}

fn dashes(context: &mut CanvasContext) {
    let width = SCREENSHOT_BORDER_WIDTH as f32;
    let bounds = SkRect::from_xywh(
        width / 2.0,
        width / 2.0,
        context.width - width,
        context.height - width,
    );
    let ink = |Rgba { r, g, b, a }| Color4f::new(r, g, b, a);
    let mut line = Paint::new(ink(SCREENSHOT_BORDER_GAP), None);
    line.set_style(PaintStyle::Stroke).set_stroke_width(width);
    context.canvas.draw_rect(bounds, &line);
    line.set_color4f(ink(SCREENSHOT_BORDER), None)
        .set_path_effect(PathEffect::dash(
            &[SCREENSHOT_DASH, SCREENSHOT_DASH],
            SCREENSHOT_DASH,
        ));
    context.canvas.draw_rect(bounds, &line);
}

fn placed([x, y, wide, tall]: Area) -> Rect {
    rect()
        .position(Position::new_absolute().left(x).top(y))
        .width(Size::px(wide))
        .height(Size::px(tall))
        .interactive(false)
}

fn marks(shown: &Open, chosen: bool, (width, height): Point) -> Vec<Rect> {
    if !chosen {
        let dim = placed([0.0, 0.0, width, height]).background(color(SCREENSHOT_DIM));
        return Vec::from_iter((!shown.mode.picks_window()).then_some(dim));
    }
    if shown.mode.picks_window() {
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
    let line = SCREENSHOT_BORDER_WIDTH as f32;
    let outline = Canvas::new(
        u64::from(wide.to_bits()) << 32 | u64::from(tall.to_bits()),
        dashes,
    );
    marks.push(
        placed([x - line, y - line, wide + 2.0 * line, tall + 2.0 * line])
            .layer(LINE_LAYER)
            .child(outline),
    );
    let half = SCREENSHOT_HANDLE / 2.0;
    let ring = Rgba {
        a: 1.0,
        ..SCREENSHOT_BORDER
    };
    marks.extend(handles(shown.area).map(|(x, y)| {
        placed([x - half, y - half, SCREENSHOT_HANDLE, SCREENSHOT_HANDLE])
            .layer(HANDLE_LAYER)
            .corner_radius(half)
            .background(color(SCREENSHOT_HANDLE_FILL))
            .border(
                Border::new()
                    .width(line)
                    .alignment(BorderAlignment::Inner)
                    .fill(color(ring)),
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

fn drag_picture(path: &Path, wide: f32, tall: f32, fill: Rgba) -> Option<Bytes> {
    let picture = picture_shape(path)
        .and_then(|_| SkImage::from_encoded(SkData::new_copy(&std::fs::read(path).ok()?)));
    let side = wide.max(tall);
    let pixels = (side * DRAG_PICTURE_DENSITY).ceil() as i32;
    let mut surface = raster_n32_premul((pixels, pixels))?;
    let canvas = surface.canvas();
    canvas.scale((DRAG_PICTURE_DENSITY, DRAG_PICTURE_DENSITY));
    let card = SkRect::from_xywh((side - wide) / 2.0, (side - tall) / 2.0, wide, tall);
    let Rgba { r, g, b, a } = fill;
    let mut edge = Paint::new(Color4f::new(r, g, b, a), None);
    edge.set_anti_alias(true);
    let corner = SCREENSHOT_THUMBNAIL_RADIUS;
    canvas.draw_rrect(RRect::new_rect_xy(card, corner, corner), &edge);
    let inset = SCREENSHOT_THUMBNAIL_BORDER;
    if let Some(picture) = picture {
        canvas.draw_image_rect_with_sampling_options(
            &picture,
            None,
            card.with_inset((inset, inset)),
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
            &Paint::default(),
        );
    }
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)?;
    Some(Bytes::copy_from_slice(&png))
}

#[derive(PartialEq)]
struct Thumbnail {
    path: PathBuf,
    area: Area,
    leaving: bool,
    on_open: Callback<(), ()>,
    on_leave: Callback<(), ()>,
    on_taken: Callback<(), ()>,
}

impl Component for Thumbnail {
    fn render(&self) -> impl IntoElement {
        let drag = use_drag_source();
        let mut appeared = use_state(|| false);
        let shown = use_animated_opacity(f32::from(u8::from(*appeared.read())), THUMBNAIL_FADE);
        use_side_effect(move || appeared.set(true));
        let left = use_animated(f32::from(u8::from(self.leaving)), THUMBNAIL_LEAVE);
        let [x, y, wide, tall] = self.area;
        let inset = 2.0 * SCREENSHOT_THUMBNAIL_BORDER;
        let (picture, fill) = match picture_shape(&self.path) {
            Some(_) => (
                Image::contents_of_file(&self.path).frame(wide - inset, tall - inset),
                SCREENSHOT_THUMBNAIL_EDGE,
            ),
            None => (
                Image::system(Symbol::Film).size(SCREENSHOT_TOOL_GLYPH),
                Palette::current().content_background,
            ),
        };
        let (path, pictured) = (self.path.clone(), self.path.clone());
        let (on_open, on_leave) = (self.on_open.clone(), self.on_leave.clone());
        let on_taken = self.on_taken.clone();
        let off_screen = wide + SCREENSHOT_THUMBNAIL_MARGIN + SCREENSHOT_THUMBNAIL_SHADOW_BLUR;
        let card = rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("screenshot-thumbnail"))
            .position(Position::new_absolute().left(x + left * off_screen).top(y))
            .layer(BAR_LAYER)
            .opacity(shown)
            .width(Size::px(wide))
            .height(Size::px(tall))
            .center()
            .corner_radius(SCREENSHOT_THUMBNAIL_RADIUS)
            .background(color(fill))
            .shadow(
                Shadow::new()
                    .y(SCREENSHOT_THUMBNAIL_SHADOW_Y)
                    .blur(SCREENSHOT_THUMBNAIL_SHADOW_BLUR)
                    .color(color(SCREENSHOT_THUMBNAIL_SHADOW)),
            )
            .on_press(move |_| on_open.call(()))
            .on_wheel(move |event: Event<WheelEventData>| {
                if event.delta_x.abs() > event.delta_y.abs() {
                    on_leave.call(());
                }
            })
            .child(picture);
        drag.attach_with_image(
            card,
            move || {
                on_taken.call(());
                DragPayload::Files(vec![path.clone()])
            },
            move || drag_picture(&pictured, wide, tall, fill),
            wide.max(tall) * SCREENSHOT_THUMBNAIL_DRAG_SCALE,
        )
    }
}

fn thumbnail_area(path: &Path, (width, height): Point) -> Area {
    let (wide, tall) = picture_shape(path).unwrap_or((width, height));
    let fit = SCREENSHOT_THUMBNAIL_WIDTH / wide.max(tall).max(1.0);
    let edges = 2.0 * SCREENSHOT_THUMBNAIL_BORDER;
    let (wide, tall) = ((wide * fit).round() + edges, (tall * fit).round() + edges);
    [
        width - SCREENSHOT_THUMBNAIL_MARGIN - wide,
        height - SCREENSHOT_THUMBNAIL_BOTTOM - tall,
        wide,
        tall,
    ]
}

struct Toolbar {
    shared: Shared,
    strip: StripHandle,
}

impl App for Toolbar {
    fn render(&self) -> impl IntoElement {
        let Shared {
            open,
            options,
            mut menu,
            mut thumbnail,
            leaving,
            ..
        } = self.shared;
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let mut bar_size = use_state(|| (0.0f32, 0.0f32));
        let bar_left = use_hook(|| Rc::new(Cell::new(None::<f32>)));
        let width_before = use_hook(|| Rc::new(Cell::new(0.0f32)));
        let mut options_at = use_state(Bounds::default);
        let (session, calls) = use_hook(|| {
            let (calls, mut called) = calls();
            let session = Session {
                shared: self.shared,
                screen,
                display: self.strip.display.clone(),
            };
            let serving = session.clone();
            spawn_in_window(async move {
                while let Some(call) = called.next().await {
                    match call {
                        Call::Open => serving.show(),
                        Call::Record => serving.record_screen(),
                        Call::Saved(path) => serving.float(path),
                        Call::Unplugged => {
                            serving.close();
                            thumbnail.set(None);
                        }
                    }
                }
            });
            (session, calls)
        });
        use_drop(move || {
            calls.close_channel();
            call(Call::Unplugged);
        });
        let palette = Palette::current();
        let (width, height) = *screen.read();
        let selecting = open.read().clone();
        let shown = selecting
            .clone()
            .filter(|open| open.toolbar == self.strip.display);
        let floating = thumbnail
            .read()
            .clone()
            .filter(|(display, _)| *display == self.strip.display)
            .map(|(_, path)| (thumbnail_area(&path, (width, height)), path));
        let natural = shown.as_ref().map_or(0.0, |_| bar_size.read().0);
        let centered = ((width - natural) / 2.0).round();
        match &shown {
            None => bar_left.set(None),
            Some(_) if natural > 0.0 && width > 0.0 && bar_left.get().is_none() => {
                bar_left.set(Some(centered));
            }
            Some(_) => {}
        }
        let resize = match width_before.replace(natural) > 0.0 {
            true => MODE_CHANGE,
            false => Animation::None,
        };
        let bar_width = use_animated(natural, resize);
        let bar_at = [
            bar_left.get().unwrap_or(centered),
            height - SCREENSHOT_BAR_BOTTOM - SCREENSHOT_BAR_HEIGHT,
            bar_width,
            SCREENSHOT_BAR_HEIGHT,
        ];
        let plate = shown
            .as_ref()
            .filter(|_| natural > 0.0 && width > 0.0)
            .map(|_| bar_at.map(|edge| edge as i32));
        let input = match (&selecting, &floating) {
            (Some(_), _) => Some([0, 0, width as i32, height as i32]),
            (None, Some((area, _))) => Some(area.map(|edge| edge as i32)),
            (None, None) => None,
        };
        use_side_effect_with_deps(&(input, shown.is_some()), {
            let strip = self.strip.clone();
            move |(input, taking_keys)| {
                strip.cover_screen(input.is_some());
                strip.take_keys(*taking_keys);
                strip.input(input.as_slice());
            }
        });
        let revision = plate.map_or(0, |[left, _, wide, _]| (wide as u64) << 32 | left as u64);
        let glass = Canvas::new(revision, {
            let strip = self.strip.clone();
            move |_| strip.plate(SCREENSHOT_BAR_RADIUS as u32, plate.as_slice(), 1.0)
        });
        let surface = selecting.as_ref().map(|open| {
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
                    marks(open, open.display == self.strip.display, (width, height))
                        .into_iter()
                        .map(IntoElement::into_element),
                )
        });
        let backing = plate.map(|_| {
            let backing = match resolved().scheme.is_dark() {
                true => edge(rect(), true),
                false => outline(rect(), false),
            };
            backing
                .position(Position::new_absolute().left(bar_at[0]).top(bar_at[1]))
                .layer(BAR_LAYER)
                .width(Size::px(bar_width))
                .height(Size::px(SCREENSHOT_BAR_HEIGHT))
                .corner_radius(continuous_corner(SCREENSHOT_BAR_RADIUS))
                .background(color(veil_of(
                    SCREENSHOT_BAR_VEIL_LIGHT,
                    NOTIFICATION_VEIL_DARK,
                )))
        });
        let bar = shown.as_ref().map(|shown| {
            let records = shown.mode.records();
            let group = |tools: &[(Mode, &'static [u8], Title)], between: f32| {
                rect()
                    .direction(Direction::Horizontal)
                    .spacing(between)
                    .children(tools.iter().map(|(mode, svg, title)| {
                        let (session, mode) = (session.clone(), *mode);
                        Tool {
                            title: title(),
                            chosen: shown.mode == mode,
                            svg,
                            on_press: Callback::new(move |_| session.choose(mode)),
                        }
                        .into_element()
                    }))
            };
            let close = {
                let session = session.clone();
                rect()
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(tr!("screenshot-close"))
                    .height(Size::px(SCREENSHOT_TOOL_HEIGHT))
                    .center()
                    .on_press(move |_| session.close())
                    .child(
                        Image::system(Symbol::XMarkCircleFill)
                            .color(palette.secondary_label)
                            .size(SCREENSHOT_CLOSE),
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
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(SCREENSHOT_CHEVRON)
                .on_sized(move |event: Event<SizedEventData>| {
                    options_at.set_if_modified(event.area);
                })
                .on_press(opens_options)
                .child(text(tr!("screenshot-options"), BODY, palette.label))
                .child(
                    Image::system(Symbol::ChevronDown)
                        .color(palette.label)
                        .size(SCREENSHOT_CHEVRON),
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
            let action = (!shown.mode.picks_window() || counting).then(|| {
                let covered = (natural - bar_width) / SCREENSHOT_TOOL_WIDTH;
                rect()
                    .direction(Direction::Horizontal)
                    .opacity(1.0 - covered.clamp(0.0, 1.0))
                    .child(
                        Button::new(label)
                            .size(ControlSize::ExtraLarge)
                            .style(|style| ButtonStyle {
                                shape: Shape::RoundedRectangle {
                                    radius: SCREENSHOT_TOOL_RADIUS,
                                    style: CornerStyle::Continuous,
                                },
                                font: HEADLINE,
                                ..style.bordered_prominent()
                            })
                            .on_press(begins),
                    )
                    .child(gap(SCREENSHOT_BAR_TRAILING))
            });
            rect()
                .a11y_role(AccessibilityRole::Toolbar)
                .a11y_alt(tr!("screenshot-toolbar"))
                .opacity(if natural > 0.0 { 1.0 } else { 0.0 })
                .position(Position::new_absolute().left(bar_at[0]).top(bar_at[1]))
                .layer(TOOLS_LAYER)
                .height(Size::px(SCREENSHOT_BAR_HEIGHT))
                .padding(Gaps::new(0.0, 0.0, 0.0, SCREENSHOT_BAR_LEADING))
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .on_sized(move |event: Event<SizedEventData>| {
                    bar_size.set_if_modified((event.area.width(), event.area.height()));
                })
                .child(close)
                .child(gap(SCREENSHOT_CLOSE_GAP))
                .child(group(&TOOLS[..3], SCREENSHOT_GAP))
                .child(gap(SCREENSHOT_RULE_GAP))
                .child(rule())
                .child(gap(SCREENSHOT_RECORD_GAP))
                .child(group(&TOOLS[3..], SCREENSHOT_RECORD_GAP))
                .child(gap(SCREENSHOT_RECORD_GAP))
                .child(rule())
                .child(gap(SCREENSHOT_OPTIONS_GAP))
                .child(options_button)
                .child(gap(SCREENSHOT_OPTIONS_GAP))
                .maybe_child(action)
        });
        let floating = floating.map(|(area, path)| {
            let (opened, leaves) = (path.clone(), session.clone());
            Thumbnail {
                path,
                area,
                leaving: *leaving.read(),
                on_open: Callback::new(move |_| {
                    let mut thumbnail = thumbnail;
                    thumbnail.set(None);
                    spawn_in_window(bk::portal::open_file(opened.clone(), false));
                }),
                on_leave: Callback::new(move |_| leaves.leave()),
                on_taken: Callback::new(move |_| {
                    let mut thumbnail = thumbnail;
                    thumbnail.set(None);
                }),
            }
        });
        let (pointing, releasing) = (session.clone(), session.clone());
        let (pressing, lifting) = (session.clone(), session);
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| {
                if let Some(size) = covered_screen(event.area) {
                    screen.set_if_modified(size);
                }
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
            .maybe_child(backing)
            .maybe_child(bar)
            .maybe_child(floating)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_read_from_the_errno_the_recorder_exits_with() {
        assert!(disk_filled(Some(28)));
        assert!(!disk_filled(Some(1)));
        assert!(!disk_filled(None));
    }

    #[test]
    fn a_selection_that_moves_to_a_smaller_display_fits_it_and_forgets_the_other_ones_windows() {
        let options = Screenshot {
            selection: Some([1000, 700, 300, 150]),
            ..Screenshot::default()
        };
        let window = (7, 10, 20, 300, 200);
        let screen = (1600.0, 900.0);
        let mut open = Open {
            toolbar: "large".to_owned(),
            display: "large".to_owned(),
            screen,
            mode: Mode::Portion,
            area: first_area(&options, screen),
            drag: None,
            keys: Keys::default(),
            windows: vec![window],
            hovered: Some(window),
            seconds_left: None,
        };
        assert_eq!(open.area, [1000.0, 700.0, 300.0, 150.0]);
        open.move_to("small", (800.0, 600.0), &options);
        assert_eq!(
            (open.toolbar.as_str(), open.display.as_str()),
            ("large", "small")
        );
        assert_eq!(open.area, [200.0, 150.0, 400.0, 300.0]);
        assert_eq!((open.windows, open.hovered), (Vec::new(), None));
    }
}
