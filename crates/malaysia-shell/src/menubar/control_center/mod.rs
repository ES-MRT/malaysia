mod catalog;
mod controls;
mod expanded;
mod grid;
mod tiles;

use std::os::fd::AsFd;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use bk::animation::use_animated;
use bk::level::LevelSlider;
use bk::style::text;
use bk::styles::Animation;
use bk::styles::{LevelSliderStyle, ShapeStyle, StateValue};
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use ctdesign::{
    ACCENT_SWATCHES, CAPTION, CONTROL_CENTER_EDIT_BOTTOM, CONTROL_CENTER_EDIT_GAP,
    CONTROL_CENTER_GAP, CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_MODULE,
    CONTROL_CENTER_MODULE_DARK, CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_PADDING,
    CONTROL_CENTER_PILL_HEIGHT, CONTROL_CENTER_PRIVACY_BAND, CONTROL_CENTER_REFLOW_MS,
    CONTROL_CENTER_SCREEN_MARGIN, CONTROL_CENTER_SLIDER_RADIUS, CONTROL_CENTER_TINT_DARK,
    CONTROL_CENTER_TINT_LIGHT, CONTROL_CENTER_TOP_GAP, CORNER_CONTROL_CENTER, HEADLINE,
    MENUBAR_MENU_GAP, MENUBAR_TITLE_OPEN_OUTSET_X, Rgba, SLIDER, TITLE_3,
};
use cursetools::bluez::Bluetooth;
use cursetools::bus::{Feed, Live, system};
use cursetools::nm::Nm;
use cursetools::power::{Profiles, Supply};
use freya_core::prelude::*;
use malaysia_config::{Change, ControlCenter as ControlCenterLayout, ModuleSize, Watch};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size};

use super::do_not_disturb::DoNotDisturb;
use super::mpris::Playing;
use super::sound::{self, Volume};
use super::status::{Glyph, closes_on_escape, use_fitted};
use super::status_menu::use_mirror;
use crate::localize::tr;
use catalog::Control;
use grid::{COLUMNS, Cell};
use tiles::{Tile, WAVEFORM};

const BACKLIGHT: &str = "/sys/class/backlight";
const LEDS: &str = "/sys/class/leds";
const KEYBOARD_LED: &str = "kbd_backlight";
const SUN: &[u8] = include_bytes!("../symbols/sun.svg");

#[derive(Clone, PartialEq)]
pub(super) struct Backlight {
    subsystem: &'static str,
    name: String,
    max: u32,
    level: u32,
}

pub(super) fn backlight() -> Option<Backlight> {
    device(BACKLIGHT, "backlight", "")
}

pub(super) fn keyboard_backlight() -> Option<Backlight> {
    device(LEDS, "leds", KEYBOARD_LED)
}

fn device(class: &str, subsystem: &'static str, named: &str) -> Option<Backlight> {
    let device = std::fs::read_dir(class)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().contains(named))
        })?;
    let read = |file: &str| -> Option<u32> {
        std::fs::read_to_string(device.join(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    };
    Some(Backlight {
        subsystem,
        name: device.file_name()?.to_string_lossy().into_owned(),
        max: read("max_brightness").filter(|max| *max > 0)?,
        level: read("brightness")?,
    })
}

fn set_brightness(subsystem: &'static str, name: String, level: u32) {
    type Wanted = (&'static str, String, u32);
    static LEVELS: OnceLock<Sender<Wanted>> = OnceLock::new();
    let levels = LEVELS.get_or_init(|| {
        let (levels, wanted) = channel::<Wanted>();
        std::thread::spawn(move || {
            while let Ok(first) = wanted.recv() {
                let mut latest = vec![first];
                while let Ok(newer) = wanted.try_recv() {
                    latest.retain(|(subsystem, name, _)| (*subsystem, name) != (newer.0, &newer.1));
                    latest.push(newer);
                }
                for (subsystem, name, level) in latest {
                    let set = system().and_then(|bus| {
                        bus.call_method(
                            Some("org.freedesktop.login1"),
                            "/org/freedesktop/login1/session/auto",
                            Some("org.freedesktop.login1.Session"),
                            "SetBrightness",
                            &(subsystem, name.as_str(), level),
                        )
                        .map(drop)
                    });
                    if let Err(error) = set {
                        eprintln!("the brightness was not changed: {error}");
                    }
                }
            }
        });
        levels
    });
    let _ = levels.send((subsystem, name, level));
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Feeds {
    pub(super) nm: Live<Nm>,
    pub(super) bluetooth: Live<Bluetooth>,
    pub(super) playing: Live<Playing>,
    pub(super) volume: Live<Volume>,
    pub(super) do_not_disturb: Live<DoNotDisturb>,
    pub(super) supply: Live<Supply>,
    pub(super) profiles: Live<Profiles>,
    pub(super) recording: Live<Vec<String>>,
}

pub(super) fn recording(feeds: Feeds) -> Option<String> {
    match &*feeds.recording.feed.read() {
        Feed::Ready(apps) if !apps.is_empty() => Some(apps.join(", ")),
        _ => None,
    }
}

fn span(cells: f32) -> f32 {
    cells * CONTROL_CENTER_MODULE + (cells - 1.0) * CONTROL_CENTER_GAP
}

fn pitch(cells: usize) -> f32 {
    cells as f32 * (CONTROL_CENTER_MODULE + CONTROL_CENTER_GAP)
}

fn panel_width() -> f32 {
    span(COLUMNS as f32) + 2.0 * CONTROL_CENTER_PADDING
}

fn grid_height(rows: usize) -> f32 {
    span(rows.max(1) as f32)
}

pub(super) fn panel_size(layout: &ControlCenterLayout, recording: bool) -> (f32, f32) {
    let placed = Placed::of(layout);
    let privacy_band = match recording {
        true => CONTROL_CENTER_PRIVACY_BAND,
        false => 0.0,
    };
    (
        panel_width(),
        2.0 * CONTROL_CENTER_PADDING + privacy_band + grid_height(placed.rows) + edit_band(),
    )
}

fn edit_band() -> f32 {
    CONTROL_CENTER_EDIT_GAP + CONTROL_CENTER_PILL_HEIGHT + CONTROL_CENTER_EDIT_BOTTOM
        - CONTROL_CENTER_PADDING
}

pub(super) fn anchored(item: Area, bar_width: f32) -> Area {
    let mut area = item;
    area.origin.x =
        bar_width - CONTROL_CENTER_SCREEN_MARGIN - panel_width() + MENUBAR_TITLE_OPEN_OUTSET_X;
    area.size.height += CONTROL_CENTER_TOP_GAP - MENUBAR_MENU_GAP;
    area
}

fn scheme(light: Rgba, dark: Rgba) -> Rgba {
    resolved().scheme.pick([light, dark, dark])
}

struct Placed {
    modules: Vec<(Control, ModuleSize)>,
    cells: Vec<Cell>,
    rows: usize,
}

impl Placed {
    fn of(layout: &ControlCenterLayout) -> Placed {
        let modules: Vec<(Control, ModuleSize)> = layout
            .modules
            .iter()
            .filter_map(|module| Some((Control::from_id(&module.control)?, module.size)))
            .collect();
        let spans: Vec<Cell> = modules.iter().map(|(_, size)| size.cells()).collect();
        let cells = grid::pack(&spans);
        let rows = grid::rows(&spans, &cells);
        Placed {
            modules,
            cells,
            rows,
        }
    }
}

pub(super) fn use_layout() -> State<ControlCenterLayout> {
    let layout = use_state(ControlCenterLayout::load);
    use_hook(|| {
        spawn(async move {
            if let Err(error) = follow_layout(layout).await {
                eprintln!("Control Center stopped following its layout: {error}");
            }
        })
    });
    layout
}

async fn follow_layout(mut layout: State<ControlCenterLayout>) -> std::io::Result<()> {
    let mut watch = Watch::new()?;
    let changes = async_io::Async::new(watch.as_fd().try_clone_to_owned()?)?;
    loop {
        changes.readable().await?;
        if watch
            .drain()?
            .iter()
            .any(|event| matches!(event, Change::Defaults(_)))
        {
            layout.set_if_modified(ControlCenterLayout::load());
        }
    }
}

pub(super) struct ControlCenter {
    pub(super) area: Area,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
}

impl App for ControlCenter {
    fn render(&self) -> impl IntoElement {
        let layout = use_layout();
        let layout = layout.read();
        let expanded = expanded::use_expanded(self.feeds);
        let recording = recording(self.feeds);
        let recorded = recording.is_some();
        let placed = Placed::of(&layout);
        let menu = over_glass(resolved().menu);
        let modules =
            placed
                .modules
                .iter()
                .zip(&placed.cells)
                .map(|(&(control, size), &(column, row))| {
                    let (columns, rows) = size.cells();
                    PlacedModule {
                        left: pitch(column),
                        top: pitch(row),
                        width: span(columns as f32),
                        height: span(rows as f32),
                        tile: Tile {
                            control,
                            size,
                            feeds: self.feeds,
                            backlight: self.backlight.clone(),
                            expand: expanded.opener(control, size),
                        },
                    }
                    .into_element()
                });
        let edit = rect()
            .height(Size::px(CONTROL_CENTER_PILL_HEIGHT))
            .padding(Gaps::new_symmetric(0.0, CONTROL_CENTER_LABEL_GAP * 2.0))
            .corner_radius(CONTROL_CENTER_PILL_HEIGHT / 2.0)
            .background(color(scheme(
                CONTROL_CENTER_MODULE_LIGHT,
                CONTROL_CENTER_MODULE_DARK,
            )))
            .center()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("cc-edit-controls"))
            .child(text(tr!("cc-edit-controls"), CAPTION, menu.fg));
        let grid = rect()
            .width(Size::fill())
            .maybe_child(recording.map(privacy_band))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(grid_height(placed.rows)))
                    .children(modules),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(CONTROL_CENTER_EDIT_GAP, 0.0, 0.0, 0.0))
                    .main_align(Alignment::Center)
                    .direction(Direction::Horizontal)
                    .child(edit),
            )
            .into_element();
        let (size, content) = expanded.around(
            grid,
            panel_size(&layout, recorded),
            &placed,
            &self.backlight,
        );
        use_fitted(self.area, size);
        rect()
            .expanded()
            .corner_radius(CORNER_CONTROL_CENTER.fitted)
            .background(color(scheme(
                CONTROL_CENTER_TINT_LIGHT,
                CONTROL_CENTER_TINT_DARK,
            )))
            .on_global_key_down(move |event| expanded.escape(event))
            .on_press(expanded.collapse())
            .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
            .child(content)
    }
}

fn privacy_band(apps: String) -> Rect {
    let menu = over_glass(resolved().menu);
    let side = CONTROL_CENTER_PILL_HEIGHT - CONTROL_CENTER_LABEL_GAP;
    let microphone = rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .background(color(ACCENT_SWATCHES[1].1))
        .center()
        .child(Glyph::Svg(WAVEFORM).image(menu.fg, CAPTION));
    let pill = rect()
        .height(Size::px(CONTROL_CENTER_PILL_HEIGHT))
        .padding(Gaps::new(
            0.0,
            CONTROL_CENTER_LABEL_GAP * 2.0,
            0.0,
            CONTROL_CENTER_LABEL_GAP / 2.0,
        ))
        .corner_radius(CONTROL_CENTER_PILL_HEIGHT / 2.0)
        .background(color(scheme(
            CONTROL_CENTER_MODULE_LIGHT,
            CONTROL_CENTER_MODULE_DARK,
        )))
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .spacing(CONTROL_CENTER_LABEL_GAP)
        .a11y_alt(apps.clone())
        .child(microphone)
        .child(text(apps, CAPTION, menu.fg));
    rect()
        .width(Size::fill())
        .height(Size::px(CONTROL_CENTER_PRIVACY_BAND))
        .direction(Direction::Horizontal)
        .center()
        .child(pill)
}

#[derive(PartialEq)]
struct PlacedModule {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    tile: Tile,
}

impl Component for PlacedModule {
    fn render(&self) -> impl IntoElement {
        let reflow = Animation::Spring {
            duration_ms: CONTROL_CENTER_REFLOW_MS,
            bounce: 0.0,
        };
        let left = use_animated(self.left, reflow);
        let top = use_animated(self.top, reflow);
        let width = use_animated(self.width, reflow);
        let height = use_animated(self.height, reflow);
        rect()
            .position(Position::new_absolute().left(left).top(top))
            .width(Size::px(width))
            .height(Size::px(height))
            .child(self.tile.clone())
    }
}

#[derive(Clone, PartialEq)]
pub(super) enum Module {
    Display(Backlight),
    Keyboard(Backlight),
    Sound(Live<Volume>),
}

pub(super) fn module_panel_size() -> (f32, f32) {
    (
        panel_width(),
        CONTROL_CENTER_MODULE + 2.0 * CONTROL_CENTER_PADDING,
    )
}

pub(super) struct ModulePanel {
    pub(super) area: Area,
    pub(super) module: Module,
}

impl App for ModulePanel {
    fn render(&self) -> impl IntoElement {
        use_fitted(self.area, module_panel_size());
        let slider = match &self.module {
            Module::Display(backlight) => Some(
                DisplaySlider {
                    title: tr!("display"),
                    backlight: backlight.clone(),
                }
                .into_element(),
            ),
            Module::Keyboard(backlight) => Some(
                DisplaySlider {
                    title: tr!("keyboard-brightness"),
                    backlight: backlight.clone(),
                }
                .into_element(),
            ),
            Module::Sound(volume) => match &*volume.feed.read() {
                Feed::Ready(volume) => Some(SoundSlider { volume: *volume }.into_element()),
                _ => None,
            },
        };
        rect()
            .expanded()
            .corner_radius(CORNER_CONTROL_CENTER.fitted)
            .background(color(scheme(
                CONTROL_CENTER_TINT_LIGHT,
                CONTROL_CENTER_TINT_DARK,
            )))
            .on_global_key_down(closes_on_escape)
            .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
            .maybe_child(slider)
    }
}

fn slider_module(
    title: &'static str,
    value: State<f32>,
    leading: Element,
    trailing: Element,
) -> Element {
    let menu = over_glass(resolved().menu);
    let fill = menu.fg;
    let slider = LevelSlider::new(title, value).style(move |style| LevelSliderStyle {
        height: SLIDER.mini.track,
        track_height: SLIDER.mini.track,
        knob_size: None,
        fill: StateValue::new(ShapeStyle::Color(fill)),
        ..style
    });
    rect()
        .expanded()
        .background(color(scheme(
            CONTROL_CENTER_MODULE_LIGHT,
            CONTROL_CENTER_MODULE_DARK,
        )))
        .content(Content::flex())
        .corner_radius(CONTROL_CENTER_SLIDER_RADIUS)
        .padding(Gaps::new_symmetric(
            CONTROL_CENTER_PADDING,
            2.0 * CONTROL_CENTER_PADDING,
        ))
        .child(text(title, HEADLINE, menu.fg))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(CONTROL_CENTER_LABEL_GAP)
                .child(leading)
                .child(rect().width(Size::flex(1.0)).child(slider))
                .child(trailing),
        )
        .into_element()
}

#[derive(PartialEq)]
struct DisplaySlider {
    title: &'static str,
    backlight: Backlight,
}

impl Component for DisplaySlider {
    fn render(&self) -> impl IntoElement {
        let Backlight {
            subsystem,
            name,
            max,
            level,
        } = self.backlight.clone();
        let value = use_mirror(
            level as f32 / max as f32,
            Callback::new(move |wanted: f32| {
                set_brightness(
                    subsystem,
                    name.clone(),
                    (wanted * max as f32).round() as u32,
                )
            }),
        );
        let ink = over_glass(resolved().menu).shortcut_color;
        slider_module(
            self.title,
            value,
            Glyph::Svg(SUN).image(ink, CAPTION).into(),
            Glyph::Svg(SUN).image(ink, TITLE_3).into(),
        )
    }
}

#[derive(PartialEq)]
struct SoundSlider {
    volume: Volume,
}

impl Component for SoundSlider {
    fn render(&self) -> impl IntoElement {
        let value = use_mirror(self.volume.level, Callback::new(sound::set_level));
        let ink = over_glass(resolved().menu).fg;
        let speaker = match self.volume.muted {
            true => Symbol::SpeakerSlash,
            false => Symbol::SpeakerWave,
        };
        slider_module(
            tr!("sound"),
            value,
            rect()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("mute"))
                .on_press(|_| sound::toggle_mute())
                .child(Glyph::Symbol(speaker).image(ink, CAPTION))
                .into_element(),
            Glyph::Symbol(Symbol::SpeakerWave)
                .image(ink, TITLE_3)
                .into(),
        )
    }
}
