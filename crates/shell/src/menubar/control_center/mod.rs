mod catalog;
mod controls;
mod edit;
mod expanded;
mod gallery;
mod grid;
mod tiles;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use bk::animation::{use_animated, use_animated_opacity};
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::level::LevelSlider;
use bk::modifiers::ViewModifiers;
use bk::platform::{GlassShape, PopupHandle};
use bk::prelude::{Slider, SliderStyle};
use bk::style::text;
use bk::styles::{LevelSliderStyle, ShapeStyle, StateValue};
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, resolved};
use config::{ControlCenter as ControlCenterLayout, Enhancements, Module as Placement, ModuleSize};
use ctdesign::{
    ACCENT_SWATCHES, CAPTION, CORNER_CONTROL_CENTER, Font, HEADLINE, MENU_POPOVER, Rgba, SLIDER,
    SUBHEADLINE, TITLE_3,
};
use design::{
    CONTROL_CENTER_CARD_RADIUS, CONTROL_CENTER_CIRCLE, CONTROL_CENTER_DISABLED_OPACITY,
    CONTROL_CENTER_DISPLAY_TOGGLE_LABEL_GAP, CONTROL_CENTER_DISPLAY_TOGGLES,
    CONTROL_CENTER_DISPLAY_TOGGLES_GAP, CONTROL_CENTER_EDIT_BOTTOM, CONTROL_CENTER_EDIT_GAP,
    CONTROL_CENTER_GAP, CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_MODULE,
    CONTROL_CENTER_MODULE_DARK, CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_OFF_DARK,
    CONTROL_CENTER_OFF_GLASS, CONTROL_CENTER_OFF_LIGHT, CONTROL_CENTER_OUTPUT_BUTTON,
    CONTROL_CENTER_PADDING, CONTROL_CENTER_PANEL_SLIDER_BOTTOM, CONTROL_CENTER_PANEL_SLIDER_TOP,
    CONTROL_CENTER_PILL_HEIGHT, CONTROL_CENTER_PRIVACY_BAND, CONTROL_CENTER_SCREEN_MARGIN,
    CONTROL_CENTER_SLIDER_BOTTOM, CONTROL_CENTER_SLIDER_GAP, CONTROL_CENTER_SLIDER_INSET,
    CONTROL_CENTER_SLIDER_OUTPUT_GAP, CONTROL_CENTER_SLIDER_RADIUS, CONTROL_CENTER_SLIDER_TOP,
    CONTROL_CENTER_SUBTITLE_DARK, CONTROL_CENTER_TINT_DARK, CONTROL_CENTER_TINT_LIGHT,
    CONTROL_CENTER_TOP_GAP, CONTROL_CENTER_WELL_DARK, CONTROL_CENTER_WELL_LIGHT,
    CONTROLS_GALLERY_CORNER, CONTROLS_GALLERY_HEIGHT, CONTROLS_GALLERY_WIDTH, DOCK_EDGE_GAP,
    DOCK_HEIGHT, MENUBAR_MENU_GAP, MENUBAR_STATUS_MENU_INSET, MENUBAR_STATUS_MENU_ROW,
    MENUBAR_STATUS_MENU_SLIDER, MENUBAR_STATUS_MENU_SLIDER_GAP, MENUBAR_STATUS_MENU_SLIDER_ROW,
    MENUBAR_STATUS_MENU_SLIDER_SYMBOL, MENUBAR_TITLE_OPEN_OUTSET_X,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedReceiver;
use futures_util::StreamExt;
use limitless::client::expansion::limitless_expansion_v1::limitless_expansion_v1::LimitlessExpansionV1;
use services::backlight::{self, Backlight};
use services::bluez::Bluetooth;
use services::bus::{Feed, Live};
use services::ferricast::Mirroring;
use services::nm::Nm;
use services::power::{Profiles, Supply};
use services::sound::{self, Output, Volume};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size, Size2D};
use wayland_client::Proxy;

use super::Requests;
use super::capture::Capturing;
use super::focuses::FocusOn;
use super::mpris::Playing;
use super::settings_pane;
use super::status::{Glyph, closes_on_escape, use_fitted};
use super::status_menu::{MenuRow, Row, use_mirror};
use crate::localize::tr;
use catalog::Control;
use grid::{COLUMNS, Cell};
use tiles::{RECORD, WAVEFORM};

const SUN: &[u8] = include_bytes!("../symbols/sun.svg");
const AIRPLAY_AUDIO: &[u8] = include_bytes!("../symbols/cc-airplay-audio.svg");

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Feeds {
    pub(super) nm: Live<Nm>,
    pub(super) bluetooth: Live<Bluetooth>,
    pub(super) playing: Live<Playing>,
    pub(super) volume: Live<Volume>,
    pub(super) focus: Live<FocusOn>,
    pub(super) supply: Live<Supply>,
    pub(super) profiles: Live<Profiles>,
    pub(super) recording: Live<Vec<String>>,
    pub(super) capturing: Live<Capturing>,
    pub(super) enhancements: Live<Enhancements>,
    pub(super) mirroring: Live<Mirroring>,
}

pub(super) fn recording(feeds: Feeds) -> Option<String> {
    match &*feeds.recording.feed.read() {
        Feed::Ready(apps) if !apps.is_empty() => Some(apps.join(", ")),
        _ => None,
    }
}

pub(super) fn capturing(feeds: Feeds) -> bool {
    matches!(&*feeds.capturing.feed.read(), Feed::Ready(Capturing(programs)) if !programs.is_empty())
}

pub(super) fn recorded(feeds: Feeds) -> bool {
    recording(feeds).is_some() || capturing(feeds)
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

pub(super) fn panel_size(page: &[Placement], recording: bool) -> (f32, f32) {
    let placed = Placed::of(page);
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

const PILL: u64 = u64::MAX;
const PRIVACY: u64 = u64::MAX - 1;
const GALLERY: u64 = u64::MAX - 2;
const CARD: u64 = u64::MAX - 3;
const COLUMN: u64 = u64::MAX - 4;
const GALLERY_VIEW: u64 = u64::MAX - 5;
const PREVIEW: u64 = 1 << 32;

pub(super) fn glass_shown() -> bool {
    !resolved().reduce_transparency
}

#[derive(Clone, Copy)]
pub(super) struct OnGlass;

pub(super) fn well() -> Option<Rgba> {
    (glass_shown() && try_consume_context::<Glasses>().is_some())
        .then(|| scheme(CONTROL_CENTER_WELL_LIGHT, CONTROL_CENTER_WELL_DARK))
}

pub(super) fn dark_glass(ink: Rgba) -> bool {
    well().is_some() && (resolved().scheme.is_dark() || ink.luma() >= 0.5)
}

pub(super) fn off_fill(ink: Rgba) -> Rgba {
    match well() {
        Some(_) if dark_glass(ink) => CONTROL_CENTER_OFF_GLASS,
        Some(well) => well,
        None => scheme(CONTROL_CENTER_OFF_LIGHT, CONTROL_CENTER_OFF_DARK),
    }
}

pub(super) fn module_fill() -> Rgba {
    match well() {
        Some(_) => Rgba::TRANSPARENT,
        None => module(),
    }
}

fn module() -> Rgba {
    let fill = scheme(CONTROL_CENTER_MODULE_LIGHT, CONTROL_CENTER_MODULE_DARK);
    Rgba {
        a: fill.a,
        ..resolved().tint_part(ctappearance::TintPart::Controls, Rgba { a: 1.0, ..fill })
    }
}

fn pill_fill() -> Rgba {
    match glass_shown() {
        true => Rgba::TRANSPARENT,
        false => module(),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Glasses(State<Vec<(u64, Area)>>);

impl Glasses {
    pub(super) fn measure(self, key: u64) -> impl FnMut(Event<SizedEventData>) {
        move |event: Event<SizedEventData>| self.place(key, Some(event.area))
    }

    pub(super) fn place(mut self, key: u64, area: Option<Area>) {
        let placed = self
            .0
            .peek()
            .iter()
            .find(|(kept, _)| *kept == key)
            .map(|(_, area)| *area);
        if placed != area {
            let mut list = self.0.write();
            list.retain(|(kept, _)| *kept != key);
            list.extend(area.map(|area| (key, area)));
        }
    }

    fn rects(self, live: impl Fn(u64) -> bool) -> Vec<GlassShape> {
        let list = self.0.read();
        let view = list
            .iter()
            .find(|(key, _)| *key == GALLERY_VIEW)
            .map(|(_, area)| *area);
        let mut shown: Vec<(u64, Area, Option<Area>)> = list
            .iter()
            .filter(|(key, _)| live(*key))
            .filter_map(|(key, area)| match *key >> 32 == PREVIEW >> 32 {
                true => {
                    let view = view?;
                    let cut = area.intersection(&view)? != *area;
                    Some((*key, *area, cut.then_some(view)))
                }
                false => Some((*key, *area, None)),
            })
            .collect();
        shown.sort_by_key(|(key, ..)| *key == GALLERY);
        shown
            .into_iter()
            .map(|(key, area, clip)| GlassShape {
                rect: pixels(area),
                radius: match key {
                    GALLERY => CONTROLS_GALLERY_CORNER,
                    CARD => CONTROL_CENTER_CARD_RADIUS,
                    _ if key != COLUMN && area.width() > span(3.0) => CONTROL_CENTER_SLIDER_RADIUS,
                    _ => CONTROL_CENTER_MODULE / 2.0,
                } as u32,
                clip: clip.map(pixels),
                clear: key != GALLERY && key != COLUMN,
            })
            .collect()
    }
}

fn pixels(area: Area) -> (i32, i32, i32, i32) {
    (
        area.min_x().round() as i32,
        area.min_y().round() as i32,
        area.width().round() as i32,
        area.height().round() as i32,
    )
}

fn use_content_shape(shapes: Vec<GlassShape>) {
    let sent = use_hook(|| Rc::new(RefCell::new(Vec::new())));
    if *sent.borrow() != shapes {
        PopupHandle::get().content_shape(shapes.iter().map(|shape| shape.rect).collect());
        *sent.borrow_mut() = shapes;
    }
}

fn gallery_room(screen: Size2D) -> f32 {
    screen.height - DOCK_HEIGHT - DOCK_EDGE_GAP
}

fn gallery_height(screen: Size2D) -> f32 {
    CONTROLS_GALLERY_HEIGHT.min(gallery_room(screen) - 2.0 * CONTROL_CENTER_TOP_GAP)
}

fn gallery_centred(screen: Size2D) -> (f32, f32) {
    (
        ((screen.width - CONTROLS_GALLERY_WIDTH) / 2.0)
            .min(screen.width - panel_width() - CONTROLS_GALLERY_WIDTH)
            .max(0.0),
        ((gallery_room(screen) - gallery_height(screen)) / 4.0).max(CONTROL_CENTER_TOP_GAP),
    )
}

fn gallery_kept(screen: Size2D, moved: (f32, f32)) -> (f32, f32) {
    let centred = gallery_centred(screen);
    let left = (centred.0 + moved.0).clamp(0.0, (screen.width - CONTROLS_GALLERY_WIDTH).max(0.0));
    let lowest = (gallery_room(screen) - gallery_height(screen)).max(0.0);
    let top = (centred.1 + moved.1).clamp(0.0, lowest);
    (left - centred.0, top - centred.1)
}

pub(super) fn use_glass_effect(shapes: Vec<GlassShape>) {
    let sent = use_hook(|| Rc::new(RefCell::new(Vec::new())));
    if *sent.borrow() != shapes {
        PopupHandle::get().glass_effect(shapes.clone());
        *sent.borrow_mut() = shapes;
    }
}

struct Placed {
    modules: Vec<(Control, ModuleSize)>,
    cells: Vec<Cell>,
    rows: usize,
}

impl Placed {
    fn of(page: &[Placement]) -> Placed {
        let (modules, wanted): (Vec<(Control, ModuleSize)>, Vec<Option<Cell>>) = page
            .iter()
            .filter_map(|module| {
                Some((
                    (Control::from_id(&module.control)?, module.size),
                    module.cell,
                ))
            })
            .unzip();
        let spans: Vec<Cell> = modules.iter().map(|(_, size)| size.cells()).collect();
        let cells = grid::pack(&spans, &wanted);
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
            follow_layout(layout).await;
        })
    });
    layout
}

async fn follow_layout(mut layout: State<ControlCenterLayout>) {
    let mut changes = crate::domain_changes("control-center");
    while changes.next().await.is_some() {
        layout.set_if_modified(ControlCenterLayout::load());
    }
}

pub(super) static EXPANSION: OnceLock<Option<LimitlessExpansionV1>> = OnceLock::new();

static EDIT_REQUESTS: Requests<bool> = Requests::new();

pub(crate) use controls::notify;
pub(super) use controls::{clock_text, start_timer, stop_timer, timer_changes, timer_left};
pub(crate) use edit::{badge, inked_badge};
pub(crate) use gallery::{BLUE, GREEN, ORANGE, PINK, PURPLE, row_style, tint};

pub(super) fn edit_requests() -> UnboundedReceiver<bool> {
    EDIT_REQUESTS.receiver()
}

pub(super) fn request(editing: bool) {
    EDIT_REQUESTS.send(editing);
}

fn use_edit_space(editing: bool) {
    let sent = use_hook(|| Rc::new(std::cell::Cell::new(false)));
    if sent.get() != editing {
        sent.set(editing);
        edit_space(editing);
    }
    use_drop(move || {
        if sent.get() {
            edit_space(false);
        }
    });
}

fn edit_space(editing: bool) {
    if let Some(expansion) = EXPANSION.get().and_then(Option::as_ref)
        && expansion.version() >= 3
    {
        expansion.edit_controls(u32::from(editing));
    }
}

pub(super) struct ControlCenter {
    pub(super) area: Area,
    pub(super) bar_width: f32,
    pub(super) feeds: Feeds,
    pub(super) backlight: Option<Backlight>,
    pub(super) editing: bool,
    pub(super) page: usize,
    pub(super) layout: State<ControlCenterLayout>,
    pub(super) edited: State<Option<usize>>,
}

impl App for ControlCenter {
    fn render(&self) -> impl IntoElement {
        let layout = self.layout;
        let expanded = expanded::use_expanded(self.feeds, &[]);
        let recording = recording(self.feeds);
        let capturing = capturing(self.feeds);
        let recorded = recorded(self.feeds);
        let list = use_state(Vec::new);
        let glasses = use_provide_context(|| Glasses(list));
        let mut editing = use_state(|| false);
        let editing_at_start = self.editing;
        use_hook(move || {
            if editing_at_start {
                spawn(async move { editing.set(true) });
            }
        });
        let page = self.page;
        let edit = edit::use_edit(layout, editing, page);
        let is_editing = *editing.read();
        let mut edited = self.edited;
        use_side_effect(move || edited.set_if_modified(editing.read().then_some(page)));
        use_drop(move || {
            if edited
                .try_peek()
                .is_some_and(|edited| *edited == Some(page))
            {
                edited.set(None);
            }
        });
        let placed = Placed::of(layout.read().page(page));
        let menu = over_glass(resolved().menu);
        let interaction = use_interaction();
        let edit_controls = (!is_editing).then(|| {
            let pill = interaction
                .attach(rect(), true)
                .height(Size::px(CONTROL_CENTER_PILL_HEIGHT))
                .padding(Gaps::new_symmetric(0.0, CONTROL_CENTER_LABEL_GAP * 2.0))
                .corner_radius(CONTROL_CENTER_PILL_HEIGHT / 2.0)
                .background(color(pill_fill()))
                .on_sized(glasses.measure(PILL))
                .center()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("cc-edit-controls"))
                .on_press(move |_| editing.set(true))
                .child(text(tr!("cc-edit-controls"), CAPTION, menu.fg));
            interaction.focus_ring(pill, CONTROL_CENTER_PILL_HEIGHT / 2.0)
        });
        let column = rect()
            .width(Size::fill())
            .maybe_child(recorded.then(|| privacy_band(recording, capturing, glasses)))
            .child(edit::Grid {
                edit,
                feeds: self.feeds,
                backlight: self.backlight.clone(),
                expanded,
            })
            .maybe_child(edit_controls.map(|edit_controls| {
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(CONTROL_CENTER_EDIT_GAP, 0.0, 0.0, 0.0))
                    .main_align(Alignment::Center)
                    .direction(Direction::Horizontal)
                    .child(edit_controls)
            }))
            .into_element();
        let (shown, content) = expanded.around(
            column,
            panel_size(layout.read().page(page), recorded),
            &placed,
            &self.backlight,
            glasses.measure(CARD),
        );
        let animated = (
            shown.0.round(),
            use_animated(shown.1, edit::reflow()).round(),
        );
        let size = match is_editing {
            true => (
                self.bar_width - 2.0 * CONTROL_CENTER_SCREEN_MARGIN,
                self.bar_width,
            ),
            false => animated,
        };
        let mut area = self.area;
        area.origin.x -= size.0 - panel_width();
        use_fitted(area, size);
        use_edit_space(is_editing);
        let column_height = match is_editing {
            true => Size::px(edit::panel_height(placed.rows).max(shown.1)),
            false => Size::fill(),
        };
        let shown_gallery = use_animated_opacity(f32::from(u8::from(is_editing)), edit::reflow());
        let screen = *Platform::get().current_window().root_size.read();
        let mut moved = use_state(|| (0.0, 0.0));
        let mut moved_from = use_state(|| None::<(f32, f32)>);
        let kept = gallery_kept(screen, *moved.read());
        let centred = gallery_centred(screen);
        let drag = DragGesture::new()
            .on_changed(move |value: DragValue| {
                let from = moved_from.peek().unwrap_or(*moved.peek());
                moved_from.set(Some(from));
                moved.set((from.0 + value.translation.0, from.1 + value.translation.1));
            })
            .on_ended(move |_| {
                moved_from.set(None);
                let kept = gallery_kept(screen, *moved.peek());
                moved.set(kept);
            });
        let gallery_frame = rect().gesture(drag);
        let gallery = is_editing.then(move || {
            gallery_frame
                .position(
                    Position::new_absolute()
                        .left(centred.0 + kept.0)
                        .top(centred.1 + kept.1),
                )
                .opacity(shown_gallery)
                .child(gallery::Gallery {
                    edit,
                    feeds: self.feeds,
                    backlight: self.backlight.clone(),
                    height: gallery_height(screen),
                })
        });
        use_content_shape(match is_editing {
            true => glasses.rects(|key| key == GALLERY || key == COLUMN),
            false => Vec::new(),
        });
        let glass = glass_shown();
        let opened = expanded.opened() && glasses.0.read().iter().any(|(key, _)| *key == CARD);
        use_glass_effect(match (glass, is_editing) {
            (false, true) => glasses.rects(|key| key == GALLERY || key == COLUMN),
            (false, false) => Vec::new(),
            (true, _) => glasses.rects(|key| match key {
                GALLERY => is_editing,
                COLUMN | GALLERY_VIEW => false,
                PILL => !is_editing && !opened,
                PRIVACY => recorded && !opened,
                CARD => opened,
                _ => !opened,
            }),
        });
        rect()
            .expanded()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                match *editing.peek() && event.key == Key::Named(NamedKey::Escape) {
                    true => edit.leave(),
                    false => expanded.escape(event),
                }
            })
            .direction(Direction::Horizontal)
            .main_align(Alignment::End)
            .maybe_child(gallery)
            .child(
                rect()
                    .width(Size::px(match is_editing {
                        true => panel_width(),
                        false => size.0,
                    }))
                    .height(column_height)
                    .on_sized(glasses.measure(COLUMN))
                    .corner_radius(CORNER_CONTROL_CENTER.fitted)
                    .maybe(!glass, |panel| {
                        panel.background(color(resolved().tint_part(
                            ctappearance::TintPart::Menus,
                            scheme(CONTROL_CENTER_TINT_LIGHT, CONTROL_CENTER_TINT_DARK),
                        )))
                    })
                    .padding(Gaps::new_all(CONTROL_CENTER_PADDING))
                    .child(content),
            )
    }
}

fn privacy_band(apps: Option<String>, capturing: bool, glasses: Glasses) -> Rect {
    let menu = over_glass(resolved().menu);
    let side = CONTROL_CENTER_PILL_HEIGHT - CONTROL_CENTER_LABEL_GAP;
    let mark = |glyph: &'static [u8]| {
        rect()
            .width(Size::px(side))
            .height(Size::px(side))
            .corner_radius(side / 2.0)
            .background(color(ACCENT_SWATCHES[1].1))
            .center()
            .child(Glyph::Svg(glyph).image(menu.fg, CAPTION))
    };
    let screen = capturing.then(|| tr!("cc-screen-recording"));
    let named = screen.into_iter().chain(apps.as_deref());
    let named = named.collect::<Vec<_>>().join(", ");
    let pill = rect()
        .height(Size::px(CONTROL_CENTER_PILL_HEIGHT))
        .padding(Gaps::new(
            0.0,
            CONTROL_CENTER_LABEL_GAP * 2.0,
            0.0,
            CONTROL_CENTER_LABEL_GAP / 2.0,
        ))
        .corner_radius(CONTROL_CENTER_PILL_HEIGHT / 2.0)
        .background(color(pill_fill()))
        .on_sized(glasses.measure(PRIVACY))
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .spacing(CONTROL_CENTER_LABEL_GAP)
        .a11y_alt(named)
        .maybe_child(screen.map(|_| mark(RECORD)))
        .maybe_child(screen.map(|screen| text(screen, CAPTION, menu.fg)))
        .maybe_child(apps.as_ref().map(|_| mark(WAVEFORM)))
        .maybe_child(apps.map(|apps| text(apps, CAPTION, menu.fg)));
    rect()
        .width(Size::fill())
        .height(Size::px(CONTROL_CENTER_PRIVACY_BAND))
        .direction(Direction::Horizontal)
        .center()
        .child(pill)
}

#[derive(Clone, PartialEq)]
pub(super) enum Module {
    Display(Backlight),
    Keyboard(Backlight),
}

fn display_rows() -> [Row; 2] {
    [
        Row::Separator,
        Row::action(tr!("display-settings"), || settings_pane("displays")),
    ]
}

pub(super) fn module_panel_size(module: &Module) -> (f32, f32) {
    let below = match module {
        Module::Display(_) => {
            CONTROL_CENTER_DISPLAY_TOGGLES
                + CONTROL_CENTER_LABEL_GAP
                + display_rows().iter().map(Row::height).sum::<f32>()
                + MENU_POPOVER.padding
        }
        Module::Keyboard(_) => CONTROL_CENTER_PADDING,
    };
    (
        panel_width(),
        CONTROL_CENTER_PADDING + CONTROL_CENTER_MODULE + below,
    )
}

pub(super) struct ModulePanel {
    pub(super) area: Area,
    pub(super) feeds: Feeds,
    pub(super) module: Module,
}

impl App for ModulePanel {
    fn render(&self) -> impl IntoElement {
        use_fitted(self.area, module_panel_size(&self.module));
        let (title, backlight, feeds) = match &self.module {
            Module::Display(backlight) => (tr!("display"), backlight, Some(self.feeds)),
            Module::Keyboard(backlight) => (tr!("keyboard-brightness"), backlight, None),
        };
        let below = feeds.map(|feeds| {
            let toggles =
                display_toggles(feeds).padding(Gaps::new_symmetric(0.0, CONTROL_CENTER_PADDING));
            let rows = rect()
                .width(Size::fill())
                .padding(Gaps::new(
                    CONTROL_CENTER_LABEL_GAP,
                    MENU_POPOVER.padding,
                    0.0,
                    MENU_POPOVER.padding,
                ))
                .children(display_rows().map(|row| {
                    MenuRow {
                        row,
                        stays_open: false,
                    }
                    .into_element()
                }));
            rect().width(Size::fill()).child(toggles).child(rows)
        });
        rect()
            .expanded()
            .padding(Gaps::new(CONTROL_CENTER_PADDING, 0.0, 0.0, 0.0))
            .on_global_key_down(closes_on_escape)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(CONTROL_CENTER_MODULE))
                    .padding(Gaps::new_symmetric(0.0, MENU_POPOVER.padding))
                    .child(DisplaySlider {
                        title,
                        backlight: backlight.clone(),
                    }),
            )
            .maybe_child(below)
    }
}

fn display_toggles(feeds: Feeds) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(CONTROL_CENTER_DISPLAY_TOGGLES))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .spacing(CONTROL_CENTER_DISPLAY_TOGGLES_GAP)
        .children(
            [Control::DarkMode, Control::NightShift]
                .map(|control| LookToggle { control, feeds }.into_element()),
        )
}

#[derive(PartialEq)]
struct LookToggle {
    control: Control,
    feeds: Feeds,
}

impl Component for LookToggle {
    fn render(&self) -> impl IntoElement {
        let mut stored = use_state(|| false);
        let _ = *stored.read();
        let look = tiles::look(self.control, self.feeds, &None);
        let interaction = use_interaction();
        let menu = over_glass(resolved().menu);
        let title = self.control.title();
        let state = match look.lit {
            true => tr!("on"),
            false => tr!("off"),
        };
        let name = Font {
            weight: HEADLINE.weight,
            ..SUBHEADLINE
        };
        let press = look.press;
        let toggle = interaction
            .attach(rect(), look.enabled)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(format!("{title}, {state}"))
            .width(Size::flex(1.0))
            .height(Size::fill())
            .main_align(Alignment::End)
            .cross_align(Alignment::Center)
            .on_press(move |_| {
                if let Some(press) = &press {
                    press.call(());
                    stored.toggle();
                }
            })
            .child(
                tiles::circle(&look.glyph, look.lit, false, CONTROL_CENTER_CIRCLE).margin(
                    Gaps::new(0.0, 0.0, CONTROL_CENTER_DISPLAY_TOGGLE_LABEL_GAP, 0.0),
                ),
            )
            .child(text(title, name, menu.fg))
            .child(text(
                state,
                SUBHEADLINE,
                scheme(menu.shortcut_color, CONTROL_CENTER_SUBTITLE_DARK),
            ));
        interaction.focus_ring(toggle, MENU_POPOVER.item_radius)
    }
}

fn padded(size: (f32, f32)) -> (f32, f32) {
    (
        (size.0 + 2.0 * MENU_POPOVER.padding).round(),
        (size.1 + 2.0 * MENU_POPOVER.padding).round(),
    )
}

pub(super) fn sound_panel_size(feeds: Feeds, outputs: &[Output]) -> (f32, f32) {
    padded(expanded::sound_size(feeds, outputs))
}

pub(super) struct SoundPanel {
    pub(super) area: Area,
    pub(super) feeds: Feeds,
    pub(super) outputs: Vec<Output>,
}

impl App for SoundPanel {
    fn render(&self) -> impl IntoElement {
        let expanded = expanded::use_expanded(self.feeds, &self.outputs);
        let page = expanded.use_sound_page();
        let (size, pages) = expanded.bar_sound(false, page);
        use_fitted(self.area, padded(size));
        rect()
            .expanded()
            .padding(Gaps::new_all(MENU_POPOVER.padding))
            .on_global_key_down(move |event| expanded.escape(event))
            .child(pages)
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
    let on_glass = try_consume_context::<OnGlass>().is_some();
    let (tile, radius, inset, slider_inset) = match on_glass {
        true => (
            module_fill(),
            CONTROL_CENTER_SLIDER_RADIUS,
            2.0 * CONTROL_CENTER_PADDING,
            CONTROL_CENTER_SLIDER_INSET,
        ),
        false => (
            Rgba::TRANSPARENT,
            0.0,
            MENUBAR_STATUS_MENU_INSET,
            CONTROL_CENTER_SLIDER_INSET - MENU_POPOVER.padding,
        ),
    };
    let (top, bottom, track) = match on_glass {
        true => (
            CONTROL_CENTER_SLIDER_TOP,
            CONTROL_CENTER_SLIDER_BOTTOM,
            SLIDER.mini.track,
        ),
        false => (
            CONTROL_CENTER_PANEL_SLIDER_TOP,
            CONTROL_CENTER_PANEL_SLIDER_BOTTOM,
            SLIDER.track,
        ),
    };
    let slider = LevelSlider::new(title, value).style(move |style| LevelSliderStyle {
        height: track,
        track_height: track,
        knob_size: None,
        fill: StateValue::new(ShapeStyle::Color(fill)),
        ..style
    });
    rect()
        .expanded()
        .background(color(tile))
        .content(Content::flex())
        .corner_radius(radius)
        .padding(Gaps::new(top, 0.0, bottom, 0.0))
        .child(
            rect()
                .padding(Gaps::new_symmetric(0.0, inset))
                .child(text(title, HEADLINE, menu.fg)),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .padding(Gaps::new_symmetric(0.0, slider_inset))
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(CONTROL_CENTER_SLIDER_GAP)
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
                backlight::set(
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
            Glyph::Symbol(Symbol::SunMinFill).image(ink, TITLE_3).into(),
            Glyph::Symbol(Symbol::SunMaxFill).image(ink, TITLE_3).into(),
        )
    }
}

fn bar_volume_height() -> f32 {
    MENUBAR_STATUS_MENU_ROW + MENUBAR_STATUS_MENU_SLIDER_ROW + MENUBAR_STATUS_MENU_SLIDER_GAP
}

#[derive(PartialEq)]
struct BarVolume {
    volume: Volume,
    card: bool,
}

impl Component for BarVolume {
    fn render(&self) -> impl IntoElement {
        let value = use_mirror(self.volume.level, Callback::new(sound::set_level));
        let menu = over_glass(resolved().menu);
        let ink = self.card.then_some(menu.fg);
        let quiet = match self.volume.muted {
            true => Symbol::SpeakerSlashFill,
            false => Symbol::SpeakerFill,
        };
        rect()
            .width(Size::fill())
            .padding(Gaps::new(
                0.0,
                MENUBAR_STATUS_MENU_INSET,
                MENUBAR_STATUS_MENU_SLIDER_GAP,
                MENUBAR_STATUS_MENU_INSET,
            ))
            .child(
                rect()
                    .height(Size::px(MENUBAR_STATUS_MENU_ROW))
                    .main_align(Alignment::Center)
                    .child(text(tr!("sound"), HEADLINE, menu.fg)),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(MENUBAR_STATUS_MENU_SLIDER_ROW))
                    .direction(Direction::Horizontal)
                    .main_align(Alignment::SpaceBetween)
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .width(Size::px(MENUBAR_STATUS_MENU_SLIDER_SYMBOL))
                            .a11y_role(AccessibilityRole::Button)
                            .a11y_alt(tr!("mute"))
                            .on_press(|_| sound::toggle_mute())
                            .child(Glyph::Symbol(quiet).image(menu.fg, TITLE_3)),
                    )
                    .child(
                        Slider::new(tr!("sound"), value).style(move |style| SliderStyle {
                            width: MENUBAR_STATUS_MENU_SLIDER,
                            fill: match ink {
                                Some(ink) => StateValue::new(ShapeStyle::Color(ink)),
                                None => style.fill,
                            },
                            ..style
                        }),
                    )
                    .child(Glyph::Symbol(Symbol::SpeakerWave3Fill).image(menu.fg, TITLE_3)),
            )
    }
}

#[derive(PartialEq)]
struct SoundSlider {
    volume: Volume,
    output: Option<Callback<(), ()>>,
}

impl Component for SoundSlider {
    fn render(&self) -> impl IntoElement {
        let value = use_mirror(self.volume.level, Callback::new(sound::set_level));
        let interaction = use_interaction();
        let ink = over_glass(resolved().menu).fg;
        let speaker = match self.volume.muted {
            true => Symbol::SpeakerSlashFill,
            false => Symbol::SpeakerFill,
        };
        slider_module(
            tr!("sound"),
            value,
            rect()
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(tr!("mute"))
                .on_press(|_| sound::toggle_mute())
                .child(Glyph::Symbol(speaker).image(ink, TITLE_3))
                .into_element(),
            rect()
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(CONTROL_CENTER_SLIDER_OUTPUT_GAP)
                .child(Glyph::Symbol(Symbol::SpeakerWave3Fill).image(ink, TITLE_3))
                .maybe_child(self.output.clone().map(|output| {
                    interaction.focus_ring(
                        interaction.attach(output_button(ink, Some(output)), true),
                        CONTROL_CENTER_OUTPUT_BUTTON / 2.0,
                    )
                }))
                .into_element(),
        )
    }
}

fn output_button(ink: Rgba, output: Option<Callback<(), ()>>) -> Rect {
    rect()
        .width(Size::px(CONTROL_CENTER_OUTPUT_BUTTON))
        .height(Size::px(CONTROL_CENTER_OUTPUT_BUTTON))
        .corner_radius(CONTROL_CENTER_OUTPUT_BUTTON / 2.0)
        .background(color(off_fill(ink)))
        .center()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(tr!("sound-output"))
        .map(output, |button, output| {
            button.on_press(move |event: Event<PressEventData>| {
                event.stop_propagation();
                output.call(())
            })
        })
        .child(Glyph::Svg(AIRPLAY_AUDIO).image(ink, CAPTION))
}

#[derive(PartialEq)]
struct UnavailableSlider {
    control: Control,
}

impl Component for UnavailableSlider {
    fn render(&self) -> impl IntoElement {
        let value = use_state(|| 0.0);
        let ink = over_glass(resolved().menu).shortcut_color;
        let (leading, trailing): (Element, Element) = match self.control {
            Control::Sound => (
                Glyph::Symbol(Symbol::SpeakerFill)
                    .image(ink, TITLE_3)
                    .into(),
                output_button(ink, None).into(),
            ),
            _ => (
                Glyph::Symbol(Symbol::SunMinFill).image(ink, TITLE_3).into(),
                Glyph::Symbol(Symbol::SunMaxFill).image(ink, TITLE_3).into(),
            ),
        };
        rect()
            .expanded()
            .opacity(CONTROL_CENTER_DISABLED_OPACITY)
            .interactive(false)
            .child(slider_module(
                self.control.title(),
                value,
                leading,
                trailing,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_gallery_stays_on_the_screen_and_above_the_dock() {
        let screen = Size2D::new(1280.0, 800.0);
        let centred = gallery_centred(screen);
        let (left, top) = gallery_kept(screen, (-5000.0, 5000.0));
        assert_eq!(centred.0 + left, 0.0);
        assert!(centred.1 + top + gallery_height(screen) <= gallery_room(screen));
        assert_eq!(gallery_kept(screen, (10.0, 0.0)), (10.0, 0.0));
    }

    #[test]
    fn the_gallery_opens_beside_the_modules_on_a_narrow_screen() {
        let narrow = gallery_centred(Size2D::new(1270.0, 800.0)).0;
        assert_eq!(narrow + CONTROLS_GALLERY_WIDTH, 1270.0 - panel_width());
        let wide = gallery_centred(Size2D::new(2550.0, 1440.0)).0;
        assert_eq!(wide, (2550.0 - CONTROLS_GALLERY_WIDTH) / 2.0);
    }
}
