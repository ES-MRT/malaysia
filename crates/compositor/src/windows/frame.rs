use std::cell::Cell;
use std::ops::Deref;
use std::sync::LazyLock;

use ctappearance::traffic::{ButtonLayout, TrafficPointer, button_rect};
use ctdesign::{ButtonKind, TITLEBAR, WINDOW_RESIZE};
use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::desktop::space::SpaceElement;
use smithay::desktop::{self, WindowSurfaceType};
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{FrameExtents, IsAlive, Logical, Point, Rectangle, Size};
use smithay::wayland::compositor::{Cacheable, with_states};
use smithay::wayland::shell::xdg::ToplevelSurface;

use super::mosaic::{arranged, bare, edged, plain, tab_bar_below, tabs};
use super::sheet::sheet_parent;
use super::tiling::size_limits;
use crate::protocols::gtk_shell::is_gtk;
use crate::protocols::window_style::{self, Panel};

pub const BAR: i32 = TITLEBAR.thickness as i32;

static ANY_LAYOUT: LazyLock<ButtonLayout> = LazyLock::new(ButtonLayout::default);
static NO_BUTTONS: LazyLock<ButtonLayout> = LazyLock::new(|| ButtonLayout::from(String::new()));

pub fn shown(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |state| state.buffer().is_some()).unwrap_or(false)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window(desktop::Window);

#[derive(Clone, Copy, Default)]
pub struct KdeServerSide(pub Option<bool>);

#[derive(Default)]
struct BarRevealed {
    shown: Cell<bool>,
    lent: Cell<bool>,
}

#[derive(Default)]
struct AsksOwnBar(Cell<bool>);

pub fn ask_own_bar(surface: &WlSurface, asks: bool) {
    with_states(surface, |states| {
        let asked = states.data_map.get_or_insert(AsksOwnBar::default);
        asked.0.set(asks);
    });
}

fn asks_own_bar(surface: &WlSurface) -> bool {
    with_states(surface, |states| {
        let asked = states.data_map.get::<AsksOwnBar>();
        asked.is_some_and(|asked| asked.0.get())
    })
}

impl Cacheable for KdeServerSide {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        *into = self;
    }
}

#[derive(Default)]
struct CloseBlocked(Cell<bool>);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Lights(Option<ButtonKind>),
    Tab(usize),
    CloseTab(usize),
    Bar,
    Edge(Point<i32, Logical>),
}

fn toward(position: f64, length: f64) -> i32 {
    let corner = f64::from(WINDOW_RESIZE.corner).min(length / 2.0);
    if position < corner {
        -1
    } else {
        i32::from(position >= length - corner)
    }
}

pub fn third_toward(point: Point<f64, Logical>, frame: Size<f64, Logical>) -> Point<i32, Logical> {
    let along = |position: f64, length: f64| {
        if position < length / 3.0 {
            -1
        } else {
            i32::from(position > length * 2.0 / 3.0)
        }
    };
    (along(point.x, frame.w), along(point.y, frame.h)).into()
}

fn part(
    point: Point<f64, Logical>,
    frame: Size<f64, Logical>,
    bar: i32,
    resizable: bool,
    layout: &ButtonLayout,
) -> Option<Part> {
    if !Rectangle::from_size(frame).contains(point) {
        let edge = f64::from(WINDOW_RESIZE.edge);
        let reach = Rectangle::new(
            (-edge, -edge).into(),
            (frame.w + 2.0 * edge, frame.h + 2.0 * edge).into(),
        );
        return (resizable && reach.contains(point))
            .then(|| Part::Edge((toward(point.x, frame.w), toward(point.y, frame.h)).into()));
    }
    if point.y >= f64::from(bar) {
        return None;
    }
    Some(lights_at(point, frame.w, layout).unwrap_or(Part::Bar))
}

pub fn lights_at(point: Point<f64, Logical>, width: f64, layout: &ButtonLayout) -> Option<Part> {
    let (_, top, diameter) = button_rect(0);
    let (left, right) = layout.span(width)?;
    if !(left..right).contains(&point.x) || !(top..top + diameter).contains(&point.y) {
        return None;
    }
    let hit = layout.kinds().iter().enumerate().find(|&(slot, _)| {
        let left = layout.button_x(slot, width);
        (left..left + diameter).contains(&point.x)
    });
    Some(Part::Lights(hit.map(|(_, kind)| *kind)))
}

pub fn buttons<'a>(window: &Window, layout: &'a ButtonLayout) -> &'a ButtonLayout {
    match plain(window) {
        true => &NO_BUTTONS,
        false => layout,
    }
}

impl Window {
    pub fn new(toplevel: ToplevelSurface) -> Window {
        Window(desktop::Window::new_wayland_window(toplevel))
    }

    pub fn reveal_bar(&self, revealed: bool, lent: bool) {
        let flag = self.user_data().get_or_insert(BarRevealed::default);
        flag.shown.set(revealed);
        flag.lent.set(lent);
    }

    fn decorated_as(&self, mode: Option<Mode>) -> bool {
        let surface = self.toplevel().unwrap().wl_surface();
        match mode {
            Some(mode) => mode == Mode::ServerSide && !asks_own_bar(surface),
            None => with_states(surface, |states| {
                states.cached_state.get::<KdeServerSide>().current().0
            })
            .unwrap_or_else(|| !is_gtk(surface)),
        }
    }

    pub fn draws_own_bar(&self) -> bool {
        let mode = self
            .toplevel()
            .unwrap()
            .with_committed_state(|state| state.map(|state| state.decoration_mode));
        mode.is_some_and(|mode| !self.decorated_as(mode))
    }

    fn framed(&self) -> bool {
        self.bar() > 0 || edged(self)
    }

    pub fn bar(&self) -> i32 {
        if tab_bar_below(self).is_some() {
            return BAR;
        }
        if bare(self) {
            return 0;
        }
        let toplevel = self.toplevel().unwrap();
        let (revealed, lent) = self
            .user_data()
            .get::<BarRevealed>()
            .map_or((false, false), |flag| (flag.shown.get(), flag.lent.get()));
        if revealed && lent {
            return BAR;
        }
        let decoration = toplevel.with_committed_state(|state| {
            state
                .filter(|state| {
                    revealed
                        || !state.states.contains(ToplevelState::Fullscreen)
                            && !state.states.contains(ToplevelState::TiledLeft)
                })
                .map(|state| state.decoration_mode)
        });
        let decorated = decoration.is_some_and(|mode| self.decorated_as(mode));
        if decorated && sheet_parent(self).is_none() {
            BAR
        } else {
            0
        }
    }

    pub fn bar_above(&self) -> i32 {
        match tab_bar_below(self) {
            Some(true) => 0,
            _ => self.bar(),
        }
    }

    pub fn bar_in(&self, frame: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
        let (bar, above) = (self.bar(), self.bar_above());
        let top = if above < bar { frame.size.h - bar } else { 0 };
        Rectangle::new(
            frame.loc + Point::from((0, top)),
            (frame.size.w, bar).into(),
        )
    }

    pub fn geometry(&self) -> Rectangle<i32, Logical> {
        let (bar, above) = (self.bar(), self.bar_above());
        self.client_geometry() + FrameExtents::new(0, 0, above, bar - above)
    }

    pub fn client_geometry(&self) -> Rectangle<i32, Logical> {
        self.0.geometry()
    }

    pub fn client_size(&self, frame: Size<i32, Logical>) -> Size<i32, Logical> {
        frame - Size::from((0, self.bar()))
    }

    pub fn panel(&self) -> Option<Panel> {
        window_style::panel(self.toplevel().unwrap().wl_surface())
    }

    pub fn resizable(&self) -> bool {
        let (min, max) = size_limits(self);
        min != max || max.is_empty()
    }

    pub fn lights(&self) -> &Cell<TrafficPointer> {
        self.user_data().get_or_insert(Cell::default)
    }

    pub fn close_blocked(&self) -> &Cell<bool> {
        &self.user_data().get_or_insert(CloseBlocked::default).0
    }

    pub fn part_at(&self, point: Point<f64, Logical>, layout: &ButtonLayout) -> Option<Part> {
        if !self.framed() || self.client_geometry().is_empty() {
            return None;
        }
        let frame = self.geometry();
        let layout = buttons(self, layout);
        let strip = self.bar_in(frame).to_f64();
        let hit = match tabs(self) {
            Some(tabs) if frame.to_f64().contains(point) => strip
                .contains(point)
                .then(|| tabs.part(point - strip.loc, strip.size.w, layout)),
            _ => part(
                point - frame.loc.to_f64(),
                frame.size.to_f64(),
                self.bar(),
                self.resizable() && !arranged(self),
                layout,
            ),
        };
        hit.filter(|_| {
            self.surface_under(
                point,
                WindowSurfaceType::POPUP | WindowSurfaceType::SUBSURFACE,
            )
            .is_none()
        })
    }
}

impl Deref for Window {
    type Target = desktop::Window;

    fn deref(&self) -> &desktop::Window {
        &self.0
    }
}

impl IsAlive for Window {
    fn alive(&self) -> bool {
        self.0.alive()
    }
}

impl SpaceElement for Window {
    fn geometry(&self) -> Rectangle<i32, Logical> {
        self.geometry()
    }

    fn bbox(&self) -> Rectangle<i32, Logical> {
        let bbox = SpaceElement::bbox(&self.0);
        if !self.framed() {
            return bbox;
        }
        let edge = WINDOW_RESIZE.edge.ceil() as i32;
        bbox.merge(self.geometry() + FrameExtents::new(edge, edge, edge, edge))
    }

    fn is_in_input_region(&self, point: &Point<f64, Logical>) -> bool {
        self.part_at(*point, &ANY_LAYOUT).is_some() || self.0.is_in_input_region(point)
    }

    fn z_index(&self) -> u8 {
        self.0.z_index()
    }

    fn set_activate(&self, activated: bool) {
        self.0.set_activate(activated);
    }

    fn output_enter(&self, output: &Output, overlap: Rectangle<i32, Logical>) {
        self.0.output_enter(output, overlap);
    }

    fn output_leave(&self, output: &Output) {
        self.0.output_leave(output);
    }

    fn refresh(&self) {
        self.0.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Option<Part> {
        part(
            (x, y).into(),
            (400.0, 300.0).into(),
            BAR,
            true,
            &ButtonLayout::default(),
        )
    }

    #[test]
    fn a_press_inside_resizes_toward_the_third_it_is_in_and_the_middle_third_resizes_nothing() {
        let toward = |x, y| {
            let direction = third_toward((x, y).into(), (300.0, 150.0).into());
            (direction.x, direction.y)
        };
        assert_eq!(toward(99.0, 49.0), (-1, -1));
        assert_eq!(toward(150.0, 49.0), (0, -1));
        assert_eq!(toward(201.0, 49.0), (1, -1));
        assert_eq!(toward(99.0, 75.0), (-1, 0));
        assert_eq!(toward(201.0, 75.0), (1, 0));
        assert_eq!(toward(150.0, 101.0), (0, 1));
        assert_eq!(toward(201.0, 101.0), (1, 1));
        assert_eq!(toward(100.0, 50.0), (0, 0));
        assert_eq!(toward(200.0, 100.0), (0, 0));
    }

    #[test]
    fn the_bar_holds_three_lights_with_gaps_and_ends_where_the_client_starts() {
        for (index, button) in TITLEBAR.buttons.order.iter().enumerate() {
            let (x, y, diameter) = button_rect(index);
            let light = Some(Part::Lights(Some(button.kind)));
            assert_eq!(at(x, y), light);
            assert_eq!(at(x + diameter - 0.1, y + diameter - 0.1), light);
            assert_eq!(at(x, y - 0.1), Some(Part::Bar));
        }
        let (x, y, diameter) = button_rect(0);
        assert_eq!(at(x + diameter, y), Some(Part::Lights(None)));
        assert_eq!(at(0.0, 0.0), Some(Part::Bar));
        assert_eq!(at(399.0, f64::from(BAR) - 0.1), Some(Part::Bar));
        assert_eq!(at(0.0, f64::from(BAR)), None);
        assert_eq!(at(399.0, 299.0), None);
    }

    #[test]
    fn the_edges_lie_outside_the_frame_turn_into_corners_near_its_ends_and_need_a_resizable_window()
    {
        let edge = |x, y| Some(Part::Edge((x, y).into()));
        let corner = f64::from(WINDOW_RESIZE.corner);
        assert_eq!(at(200.0, -1.0), edge(0, -1));
        assert_eq!(at(200.0, 300.0), edge(0, 1));
        assert_eq!(at(-1.0, 150.0), edge(-1, 0));
        assert_eq!(at(400.0, 150.0), edge(1, 0));
        assert_eq!(at(-1.0, corner - 1.0), edge(-1, -1));
        assert_eq!(at(400.0 - corner, -1.0), edge(1, -1));
        assert_eq!(at(corner - 1.0, 300.0), edge(-1, 1));
        assert_eq!(at(401.0, 301.0), edge(1, 1));
        assert_eq!(at(400.0 + f64::from(WINDOW_RESIZE.edge), 150.0), None);
        let narrow = Size::from((10.0, 300.0));
        let layout = ButtonLayout::default();
        assert_eq!(
            part((10.0, 150.0).into(), narrow, BAR, true, &layout),
            edge(1, 0)
        );
        assert_eq!(
            part((10.0, 150.0).into(), narrow, BAR, false, &layout),
            None
        );
    }

    #[test]
    fn a_trailing_layout_puts_its_last_button_at_the_right_edge_and_leaves_the_left_to_the_bar() {
        let layout = ButtonLayout::from(String::from(":minimize,close"));
        let (_, y, diameter) = button_rect(0);
        let close = layout.button_x(1, 400.0);
        let hit = part((close, y).into(), (400.0, 300.0).into(), BAR, true, &layout);
        assert_eq!(hit, Some(Part::Lights(Some(ButtonKind::Close))));
        assert_eq!(close + diameter, 400.0 - button_rect(0).0);
        let (left, y, _) = button_rect(0);
        let leading = part((left, y).into(), (400.0, 300.0).into(), BAR, true, &layout);
        assert_eq!(leading, Some(Part::Bar));
    }
}
