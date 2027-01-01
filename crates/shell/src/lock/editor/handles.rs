use std::f32::consts::FRAC_1_SQRT_2;

use bk::gesture::{Attachable, Point, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::prelude::*;
use bk::style::continuous_corner;
use bk::theme::resolved;
use config::{
    ClockSide, LOCK_CLOCK_SIZES, LOCK_CLOCK_STRETCH, LOCK_USER_SIZES, LockCustom, Widget,
    WidgetSize,
};
use ctdesign::HAIRLINE;
use design::{
    CONTROL_CENTER_BADGE_FILL, LOCK_CELL, LOCK_CLEARANCE, LOCK_CLOCK_RADIUS, LOCK_EDITOR_BAR,
    LOCK_EDITOR_CLOCK_RADIUS, LOCK_EDITOR_GUIDE_INK, LOCK_EDITOR_HANDLE, LOCK_EDITOR_NUDGE,
    LOCK_EDITOR_RECTANGLE_RADIUS, LOCK_EDITOR_SNAP, LOCK_EDITOR_USER_RADIUS, LOCK_FIELD_BOTTOM,
    LOCK_PLAYER_WAVEFORM_STEP, LOCK_SIDE_MARGIN, LOCK_SONG_RADIUS, LOCK_TIME_INK, WIDGET_OUTLINE,
    WIDGET_RADIUS,
};
use services::lock_clock::Digits;
use services::lock_layout::{CLOCK_TOP, Placed, at, put, widget_points};
use torin::prelude::{Area, Point2D, Position, Vector2D};

use super::super::scene::face;
use super::arrange::Part;
use super::bound::hundredths;
use super::plan::{self, Edge};
use super::{Held, Lifted, Page, Stage};
use crate::localize::tr;
use crate::shared::cards::{size_title, title};
use crate::shared::edit::badge;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Piece {
    Clock,
    User,
    Song,
    Widget(Widget),
    Part(Part),
}

impl Piece {
    pub(super) fn of(widget: Widget) -> Piece {
        Piece::Widget(Widget {
            at: (0.0, 0.0),
            ..widget
        })
    }

    fn label(self) -> String {
        match self {
            Piece::Clock => tr!("lock-edit-clock-handle").to_owned(),
            Piece::User => tr!("lock-edit-user-handle").to_owned(),
            Piece::Song => tr!("lock-edit-song-handle").to_owned(),
            Piece::Widget(widget) => {
                format!("{}, {}", title(widget.kind), size_title(widget.size))
            }
            Piece::Part(part) => part.label().to_owned(),
        }
    }

    pub(super) fn radius(self) -> f32 {
        match self {
            Piece::Clock | Piece::Part(_) => LOCK_EDITOR_CLOCK_RADIUS,
            Piece::User => LOCK_EDITOR_USER_RADIUS,
            Piece::Song => LOCK_SONG_RADIUS,
            Piece::Widget(widget) => match widget.size {
                WidgetSize::Circle => LOCK_CELL / 2.0,
                WidgetSize::Rectangle => LOCK_EDITOR_RECTANGLE_RADIUS,
                _ => WIDGET_RADIUS,
            },
        }
    }

    fn page(self) -> Option<Page> {
        match self {
            Piece::Clock => Some(Page::Clock),
            Piece::User => Some(Page::Shown),
            Piece::Song => Some(Page::Song),
            Piece::Widget(widget) if plan::is_record(widget.kind) => Some(Page::Song),
            Piece::Widget(widget) if widget.size.is_accessory() => Some(Page::All),
            Piece::Widget(_) => Some(Page::Widgets),
            Piece::Part(_) => None,
        }
    }

    pub(super) fn area(self, placed: &Placed) -> Option<Area> {
        match self {
            Piece::Clock => placed.clock.map(|clock| clock.area),
            Piece::User => placed.user.map(|(user, _)| user),
            Piece::Song => placed.song.map(|(song, _)| song),
            Piece::Widget(_) | Piece::Part(_) => None,
        }
    }

    fn home(self, placed: &Placed, area: Area, screen: Size2D) -> (f32, f32) {
        let top = match self {
            Piece::Clock => CLOCK_TOP * placed.growth,
            Piece::User => {
                let foot = placed.foot.map_or(0.0, |foot| foot.height());
                screen.height - foot.max(LOCK_FIELD_BOTTOM) - area.height()
            }
            _ => (screen.height - area.height()) / 2.0,
        };
        (screen.width / 2.0, top)
    }

    fn place(self, custom: &mut LockCustom) -> Option<&mut Option<(f32, f32)>> {
        match self {
            Piece::Clock => Some(&mut custom.clock_at),
            Piece::User => Some(&mut custom.user_at),
            Piece::Song => Some(&mut custom.song_at),
            Piece::Widget(_) | Piece::Part(_) => None,
        }
    }

    pub(super) fn key(self) -> DiffKey {
        DiffKey::U64(match self {
            Piece::Clock => 0,
            Piece::User => 1,
            Piece::Song => 2,
            Piece::Part(part) => 3 + part as u64,
            Piece::Widget(widget) => (1 + widget.kind as u64) << 3 | widget.size as u64,
        })
    }
}

fn snapped(
    (center, top): (f32, f32),
    width: f32,
    centers: impl Iterator<Item = f32>,
    home_top: f32,
    screen: Size2D,
) -> ((f32, f32), [Option<f32>; 2]) {
    let [reach, _] = LOCK_EDITOR_SNAP;
    let near = |one: f32, other: f32| (one - other).abs() < reach;
    let (left, right) = (LOCK_SIDE_MARGIN, screen.width - LOCK_SIDE_MARGIN);
    let sides = [(left + width / 2.0, left), (right - width / 2.0, right)];
    let stop = centers
        .map(|center| (center, center))
        .chain(sides)
        .find(|(stop, _)| near(*stop, center));
    let level = Some(home_top).filter(|home| near(*home, top));
    let at = (stop.map_or(center, |(stop, _)| stop), level.unwrap_or(top));
    (at, [stop.map(|(_, guide)| guide), level])
}

fn grown(reach: Point, by: Point) -> f32 {
    1.0 + (by.0 * reach.0 + by.1 * reach.1) / (reach.0 * reach.0 + reach.1 * reach.1)
}

pub(super) fn toward(key: &Key) -> Option<Point> {
    match key {
        Key::Named(NamedKey::ArrowLeft) => Some((-1.0, 0.0)),
        Key::Named(NamedKey::ArrowRight) => Some((1.0, 0.0)),
        Key::Named(NamedKey::ArrowUp) => Some((0.0, -1.0)),
        Key::Named(NamedKey::ArrowDown) => Some((0.0, 1.0)),
        _ => None,
    }
}

impl Stage {
    pub(super) fn carry_widget(mut self, widget: Widget, from: Point2D, held: &Held, by: Point) {
        let start = self.lifted.peek().map_or(from, |lifted| lifted.start);
        let by = Vector2D::from(by);
        let center = start + by + widget_points(widget.size).to_vector() / 2.0;
        let screen = *self.screen.peek();
        let custom = plan::set_down(&held.custom, &held.placed, widget, center, screen);
        let mut widgets = custom.row.iter().chain(&custom.loose);
        let index = widgets.position(|kept| plan::same(kept, &widget));
        self.lifted.set(Some(Lifted { widget, start, by }));
        self.desk.held.set_if_modified(index);
        self.desk.chosen.set_if_modified(Some(Piece::of(widget)));
        self.customize(|kept| *kept = custom);
    }

    pub(super) fn add(mut self, widget: Widget) {
        let now = self.snapshot();
        let custom = plan::added(&now.custom, &now.placed, widget, *self.screen.peek());
        self.customize(|kept| *kept = custom);
        self.desk.chosen.set(Some(Piece::of(widget)));
    }

    fn carry(mut self, piece: Piece, held: &Held, by: Point, snaps: bool) {
        if let Piece::Part(part) = piece {
            return self.carry_part(part, held, by, snaps);
        }
        let Some(area) = piece.area(&held.placed) else {
            return;
        };
        let screen = *self.screen.peek();
        let home = piece.home(&held.placed, area, screen);
        let clock = Piece::Clock.area(&held.placed);
        let clock = clock.filter(|_| piece != Piece::Clock);
        let centers = std::iter::once(home.0).chain(clock.map(|clock| clock.center().x));
        let wanted = (area.center().x + by.0, area.min_y() + by.1);
        let (at, guides) = match snaps {
            true => snapped(wanted, area.width(), centers, home.1, screen),
            false => (wanted, [None; 2]),
        };
        self.guides.set_if_modified(guides);
        self.customize(|custom| {
            if let Some(place) = piece.place(custom) {
                *place = Some(at);
            }
        });
    }

    fn settle(self, piece: Piece, held: &Held) {
        let Some(area) = piece.area(&held.placed) else {
            return;
        };
        let home = piece.home(&held.placed, area, *self.screen.peek());
        self.customize(|custom| {
            let Some(place) = piece.place(custom) else {
                return;
            };
            if place.is_some_and(|(x, y)| (x - home.0).hypot(y - home.1) < 1.0) {
                *place = None;
                if piece == Piece::Clock {
                    custom.clock_side = ClockSide::Center;
                }
            }
        });
    }

    fn nudge(self, piece: Piece, area: Area, (x, y): Point) {
        let now = self.snapshot();
        let [step, _] = LOCK_EDITOR_NUDGE;
        match piece {
            Piece::Widget(widget) => {
                let screen = *self.screen.peek();
                let moved = plan::nudged(&now.custom, &now.placed, widget, area, (x, y), screen);
                if let Some(moved) = moved {
                    self.customize(|custom| *custom = moved);
                }
            }
            Piece::Part(part) => self.nudge_part(part, &now, (x, y)),
            _ => {
                self.carry(piece, &now, (x * step, y * step), false);
                self.settle(piece, &now);
            }
        }
    }

    fn open(mut self, piece: Piece, area: Area) {
        self.desk.chosen.set(Some(piece));
        if let Some(page) = piece.page() {
            self.desk.page.set(page);
            self.desk.lowered.set_if_modified(false);
            self.step_aside(area);
        }
    }

    fn remove(mut self, piece: Piece) {
        if let Piece::Widget(widget) = piece {
            self.desk.hand.write().cancel();
            self.put_down();
            self.customize(|custom| *custom = plan::removed(custom, &widget));
        }
    }
}

#[derive(PartialEq)]
pub(super) struct Handles {
    pub(super) stage: Stage,
    pub(super) shows_player: bool,
}

impl Component for Handles {
    fn render(&self) -> impl IntoElement {
        let stage = self.stage;
        let screen = *stage.screen.read();
        let placed = stage.placed.read().clone();
        let held = stage.is_held();
        let mut pieces: Vec<(Piece, Area)> = match self.shows_player {
            true => stage.parts(),
            false => {
                let draft = stage.draft.read();
                let custom = &draft.custom;
                let areas = placed.row_widgets.iter().zip(&custom.row);
                let areas = areas.chain(placed.loose.iter().zip(&custom.loose));
                let clock = placed.clock.map(|clock| {
                    placed
                        .date
                        .map_or(clock.area, |date| date.union(&clock.area))
                });
                [
                    clock.map(|clock| (Piece::Clock, clock)),
                    placed.user.map(|(user, _)| (Piece::User, user)),
                    placed.song.map(|(song, _)| (Piece::Song, song)),
                ]
                .into_iter()
                .chain(areas.map(|(area, widget)| Some((Piece::of(*widget), (*area)?))))
                .flatten()
                .collect()
            }
        };
        let [across, down] = match held {
            true => *stage.guides.read(),
            false => [None; 2],
        };
        let guide = |area: Area| {
            put(area)
                .interactive(false)
                .background(color(LOCK_EDITOR_GUIDE_INK))
        };
        let lifted = *stage.lifted.read();
        let lifted = lifted.map(|lifted| {
            let origin = lifted.start + lifted.by;
            (
                lifted.widget,
                Area::new(origin, widget_points(lifted.widget.size)),
            )
        });
        if let Some((widget, area)) = lifted
            && plan::contains(&stage.draft.read().custom, &widget)
            && pieces.iter().all(|(piece, _)| *piece != Piece::of(widget))
        {
            pieces.push((Piece::of(widget), area));
        }
        let mut chosen = stage.chosen;
        let all = at(0.0, 0.0, screen.width, screen.height);
        put(all)
            .layer(Layer::Overlay)
            .child(put(all).on_pointer_down(move |_| chosen.set_if_modified(None)))
            .children(
                pieces
                    .into_iter()
                    .map(|(piece, area)| Mover { stage, piece, area }.into_element()),
            )
            .maybe_child(across.map(|x| guide(at(x, 0.0, HAIRLINE, screen.height))))
            .maybe_child(down.map(|y| guide(at(0.0, y, screen.width, HAIRLINE))))
            .maybe_child(lifted.filter(|_| held).map(|(widget, area)| {
                let custom = &stage.draft.read().custom;
                put(area)
                    .layer(Layer::Overlay)
                    .interactive(false)
                    .child(face(widget, LOCK_TIME_INK, custom, false, false))
            }))
    }
}

fn outlined(element: Rect, shown: bool, inside: bool) -> Rect {
    element.maybe(shown, |element| {
        element.border(
            Border::new()
                .width(WIDGET_OUTLINE)
                .alignment(match inside {
                    true => BorderAlignment::Inner,
                    false => BorderAlignment::Outer,
                })
                .fill(color(Palette::system().on_accent)),
        )
    })
}

#[derive(PartialEq)]
struct Mover {
    stage: Stage,
    piece: Piece,
    area: Area,
}

impl Component for Mover {
    fn render_key(&self) -> DiffKey {
        self.piece.key()
    }

    fn render(&self) -> impl IntoElement {
        let (stage, piece, area) = (self.stage, self.piece, self.area);
        let interaction = use_interaction();
        let mut hovered = use_state(|| false);
        let covered = interaction.keyboard_focused() && stage.covers(area);
        let mut lowered = stage.lowered;
        use_side_effect_with_deps(&covered, move |covered| {
            if *covered {
                lowered.set_if_modified(true);
            }
        });
        let shown = *stage.chosen.read() == Some(piece);
        let drag = stage.drag(
            move |held, by| {
                let mut chosen = stage.chosen;
                chosen.set_if_modified(Some(piece));
                match piece {
                    Piece::Widget(widget) => stage.carry_widget(widget, area.origin, held, by),
                    _ => stage.carry(piece, held, by, true),
                }
            },
            move |held| stage.settle(piece, held),
        );
        let tap = TapGesture::new().on_ended(move |_| stage.open(piece, area));
        let keys = move |event: Event<KeyboardEventData>| {
            match &event.key {
                Key::Named(NamedKey::Delete | NamedKey::Backspace) => stage.remove(piece),
                key => match toward(key) {
                    Some(step) => stage.nudge(piece, area, step),
                    None if matches!(key, Key::Character(typed) if typed == " ") => {
                        stage.open(piece, area)
                    }
                    None => return,
                },
            }
            event.prevent_default();
        };
        let radius = piece.radius();
        let round = matches!(piece, Piece::Widget(widget) if widget.size == WidgetSize::Circle);
        let room = match piece {
            Piece::Clock => LOCK_CLEARANCE / 2.0 + HAIRLINE,
            _ if round => -HAIRLINE,
            _ => 0.0,
        };
        let corner = match round {
            true => radius.into(),
            false => continuous_corner(radius),
        };
        let frame = rect()
            .position(Position::new_absolute().left(-room).top(-room))
            .width(Size::px(area.width() + 2.0 * room))
            .height(Size::px(area.height() + 2.0 * room))
            .corner_radius(corner)
            .interactive(false);
        let grip = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(piece.label())
            .width(Size::fill())
            .height(Size::fill())
            .corner_radius(corner)
            .on_key_down(keys)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .gesture(drag.exclusively(tap)),
            );
        let frame = outlined(frame, shown || *hovered.read(), round);
        let stretches = Digits::of(&stage.draft.read()).can_stretch();
        let knobs = match piece {
            Piece::Clock if stretches => vec![Knob::Stretch, Knob::Clock],
            Piece::Clock => vec![Knob::Clock],
            Piece::User => vec![Knob::User],
            Piece::Part(Part::Waveform) => {
                let edges = Edge::ALL.into_iter().filter(|edge| stage.reaches(*edge));
                edges.map(Knob::Waveform).collect()
            }
            _ => Vec::new(),
        };
        let removes = matches!(piece, Piece::Widget(_)) && !stage.is_held();
        put(area)
            .on_pointer_over(move |_| hovered.set_if_modified(true))
            .on_pointer_out(move |_| hovered.set_if_modified(false))
            .child(interaction.focus_ring(grip, radius))
            .child(frame)
            .children(
                knobs
                    .into_iter()
                    .map(|knob| Sizer { stage, knob, area }.into_element()),
            )
            .maybe_child(removes.then(|| {
                badge(CONTROL_CENTER_BADGE_FILL, Symbol::Minus)
                    .layer(1)
                    .a11y_alt(tr!("widgets-remove"))
                    .on_press(move |_| stage.remove(piece))
            }))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Knob {
    Stretch,
    Clock,
    User,
    Waveform(Edge),
}

impl Knob {
    fn label(self) -> &'static str {
        match self {
            Knob::Stretch => tr!("lock-edit-clock-stretch"),
            Knob::Clock => tr!("lock-edit-clock-size"),
            Knob::User => tr!("lock-edit-user-size"),
            Knob::Waveform(Edge::Top) => tr!("lock-edit-waveform-top"),
            Knob::Waveform(Edge::Bottom) => tr!("lock-edit-waveform-bottom"),
            Knob::Waveform(Edge::Left) => tr!("lock-edit-waveform-left"),
            Knob::Waveform(Edge::Right) => tr!("lock-edit-waveform-right"),
        }
    }

    fn value(self, custom: &mut LockCustom) -> Option<(&mut f32, [f32; 2])> {
        let (value, range) = match self {
            Knob::Stretch => (&mut custom.clock_stretch, LOCK_CLOCK_STRETCH),
            Knob::Clock => (&mut custom.clock_size, LOCK_CLOCK_SIZES),
            Knob::User => (&mut custom.user_size, LOCK_USER_SIZES),
            Knob::Waveform(_) => return None,
        };
        Some((value, [*range.start(), *range.end()]))
    }

    fn reach(self, custom: &LockCustom, placed: &Placed) -> Option<(Area, Point)> {
        match self {
            Knob::Stretch => {
                let area = placed.clock?.area;
                Some((area, (0.0, area.height())))
            }
            Knob::Clock => {
                let area = placed.clock?.area;
                let across = match custom.clock_side {
                    ClockSide::Left if custom.clock_at.is_none() => 1.0,
                    ClockSide::Right if custom.clock_at.is_none() => -1.0,
                    _ => 0.5,
                };
                Some((area, (across * area.width(), area.height())))
            }
            Knob::User => {
                let (area, _) = placed.user?;
                let down = if custom.user_at.is_some() { 1.0 } else { -1.0 };
                Some((area, (area.width() / 2.0, down * area.height())))
            }
            Knob::Waveform(_) => None,
        }
    }

    fn pulled(self, held: &Held, by: Point) -> Option<f32> {
        let (custom, placed) = (&held.custom, &held.placed);
        let (_, reach) = self.reach(custom, placed)?;
        let now = match self {
            Knob::Stretch => placed.clock?.stretch,
            Knob::Clock => custom.clock_size,
            Knob::User => custom.user_size,
            Knob::Waveform(_) => return None,
        };
        Some(now * grown(reach, by))
    }

    fn set(self, stage: Stage, wanted: f32) {
        stage.customize(|custom| {
            if let Some((value, [least, most])) = self.value(custom) {
                *value = hundredths(wanted).clamp(least, most);
            }
        });
    }

    fn pull(self, stage: Stage, held: &Held, by: Point) {
        match self {
            Knob::Waveform(edge) => stage.stretch(edge, held, by),
            _ => {
                if let Some(wanted) = self.pulled(held, by) {
                    self.set(stage, wanted);
                }
            }
        }
    }

    fn step(self, stage: Stage, (x, y): Point) {
        match self {
            Knob::Waveform(edge) => {
                let [across, down] = LOCK_PLAYER_WAVEFORM_STEP;
                stage.stretch(edge, &stage.snapshot(), (x * across, y * down));
            }
            _ => {
                let mut custom = stage.draft.peek().custom.clone();
                if let Some((value, _)) = self.value(&mut custom) {
                    self.set(stage, *value + (x + y) / 20.0);
                }
            }
        }
    }

    fn shape(self) -> (f32, f32) {
        let [dot, _] = LOCK_EDITOR_HANDLE;
        let [long, short] = LOCK_EDITOR_BAR;
        match self {
            Knob::Clock | Knob::User => (dot, dot),
            Knob::Waveform(edge) if edge.is_side() => (short, long),
            Knob::Stretch | Knob::Waveform(_) => (long, short),
        }
    }

    fn clear_of_glass(self, (across, down): Point) -> Point {
        if self == Knob::User {
            return (0.0, 0.0);
        }
        let (width, height) = self.shape();
        let room = LOCK_CLEARANCE / 2.0;
        let half = |side: f32| side / 2.0 + WIDGET_OUTLINE + HAIRLINE;
        let side = |toward: f32| {
            toward
                .partial_cmp(&0.0)
                .map_or(0.0, |side| side as i8 as f32)
        };
        if across == 0.0 || down == 0.0 {
            return (
                side(across) * (room + half(width)),
                side(down) * (room + half(height)),
            );
        }
        let glass = LOCK_CLOCK_RADIUS as f32;
        let out = room + (glass + half(width)) * FRAC_1_SQRT_2 - glass;
        (side(across) * out, side(down) * out)
    }

    fn position(self, stage: Stage, area: Area) -> Position {
        let [_, target] = LOCK_EDITOR_HANDLE;
        let middle = |start: f32, end: f32| (start + end - target) / 2.0;
        let screen = *stage.screen.peek();
        let seen = (
            (-area.min_x()).max(0.0),
            (screen.width - area.min_x()).min(area.width()),
        );
        let absolute = Position::new_absolute();
        match self {
            Knob::Stretch | Knob::Clock | Knob::User => {
                let reach = self.reach(&stage.draft.read().custom, &stage.placed.read());
                let Some((piece, (across, down))) = reach else {
                    return absolute;
                };
                let piece = piece.translate(-area.origin.to_vector());
                let end = |near: f32, far: f32, toward: f32| match toward {
                    toward if toward < 0.0 => near,
                    toward if toward > 0.0 => far,
                    _ => (near + far) / 2.0,
                };
                let (out, below) = self.clear_of_glass((across, down));
                let x = end(piece.min_x(), piece.max_x(), across) + out;
                let y = end(piece.min_y(), piece.max_y(), down) + below;
                absolute.left(x - target / 2.0).top(y - target / 2.0)
            }
            Knob::Waveform(Edge::Top) => absolute.left(middle(seen.0, seen.1)).top(0.0),
            Knob::Waveform(Edge::Bottom) => absolute.left(middle(seen.0, seen.1)).bottom(0.0),
            Knob::Waveform(Edge::Left) => absolute.left(0.0).top(middle(0.0, area.height())),
            Knob::Waveform(Edge::Right) => absolute.right(0.0).top(middle(0.0, area.height())),
        }
    }
}

#[derive(PartialEq)]
struct Sizer {
    stage: Stage,
    knob: Knob,
    area: Area,
}

impl Component for Sizer {
    fn render(&self) -> impl IntoElement {
        let (stage, knob) = (self.stage, self.knob);
        let interaction = use_interaction();
        let drag = stage.drag(move |held, by| knob.pull(stage, held, by), |_| {});
        let keys = move |event: Event<KeyboardEventData>| {
            if let Some(step) = toward(&event.key) {
                knob.step(stage, step);
                event.prevent_default();
            }
        };
        let mut custom = stage.draft.read().custom.clone();
        let value = knob
            .value(&mut custom)
            .map(|(value, range)| (*value, range));
        let [_, target] = LOCK_EDITOR_HANDLE;
        let (width, height) = knob.shape();
        let radius = width.min(height) / 2.0;
        let mark = rect()
            .corner_radius(radius + WIDGET_OUTLINE)
            .padding(WIDGET_OUTLINE)
            .background(color(resolved().accent))
            .child(
                rect()
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .corner_radius(radius)
                    .background(color(Palette::system().on_accent)),
            );
        interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Slider)
            .a11y_alt(knob.label())
            .a11y_builder(move |node| {
                if let Some((value, [least, most])) = value {
                    node.set_numeric_value(f64::from((value * 100.0).round()));
                    node.set_min_numeric_value(f64::from(least * 100.0));
                    node.set_max_numeric_value(f64::from(most * 100.0));
                }
            })
            .position(knob.position(stage, self.area))
            .layer(1)
            .width(Size::px(target))
            .height(Size::px(target))
            .on_key_down(keys)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .center()
                    .gesture(drag)
                    .child(interaction.focus_ring(mark, radius + WIDGET_OUTLINE)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knob_grows_its_piece_until_its_corner_is_the_nearest_it_gets_to_the_pointer() {
        let reach = (150.0, 120.0);
        assert_eq!(grown(reach, (0.0, 0.0)), 1.0);
        assert_eq!(grown(reach, (75.0, 60.0)), 1.5);
        assert_eq!(grown(reach, (-75.0, -60.0)), 0.5);
        assert_eq!(grown(reach, (-120.0, 150.0)), 1.0);
        assert_eq!(grown((0.0, 120.0), (500.0, 60.0)), 1.5);
    }
}
