use std::cell::Cell;

use ctdesign::{CORNER_WINDOW, POPOVER, PopoverMetrics, WINDOW_CORNER};
use design::{
    DOCK_LABEL_ARROW_FILLET, DOCK_LABEL_ARROW_HEIGHT, DOCK_LABEL_ARROW_TIP_RADIUS,
    DOCK_LABEL_ARROW_WIDTH, DOCK_LABEL_RADIUS, DOCK_MENU_ARROW_FILLET, DOCK_MENU_ARROW_TIP_RADIUS,
    DOCK_MENU_RADIUS,
};
pub use limitless::server::style::limitless_window_style_v1::limitless_window_style_v1::Panel;
use limitless::server::style::limitless_window_style_v1::limitless_window_style_v1::{
    self, Knob, LimitlessWindowStyleV1, PopoverShape,
};
use smithay::backend::renderer::utils::CommitCounter;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Client, DataInit, DisplayHandle, New, WEnum};
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER, Size};
use smithay::wayland::compositor::{Cacheable, SurfaceData, with_states};
use smithay::wayland::shell::xdg::PopupSurface;
use smithay::wayland::{Dispatch2, GlobalDispatch2};

use crate::effects::Arrow;
use crate::state::State;

pub const VERSION: u32 = 9;
pub const MAX_KNOBS: usize = 4;

const FITTED_PER_RADIUS: f32 = CORNER_WINDOW.fitted / CORNER_WINDOW.radius;
const BAR_CORNERS: [f32; 4] = [
    WINDOW_CORNER.titlebar as f32 * FITTED_PER_RADIUS,
    WINDOW_CORNER.unified_compact as f32 * FITTED_PER_RADIUS,
    WINDOW_CORNER.unified as f32 * FITTED_PER_RADIUS,
    WINDOW_CORNER.utility as f32 * FITTED_PER_RADIUS,
];

struct BarCorner(Cell<f32>);
struct WallpaperDesktop(Cell<u32>);

pub fn wallpaper_desktop(surface: &WlSurface) -> u32 {
    with_states(surface, |states| {
        states
            .data_map
            .get::<WallpaperDesktop>()
            .map_or(0, |desktop| desktop.0.get())
    })
}

pub fn corner_radius(surface: &WlSurface) -> f32 {
    with_states(surface, |states| {
        states
            .data_map
            .get::<BarCorner>()
            .map_or(CORNER_WINDOW.fitted, |corner| corner.0.get())
    })
}

#[derive(Clone, Copy, Default)]
pub struct Knobs {
    pub switch: bool,
    pub tint: [f32; 4],
    pub rects: [Rectangle<i32, Logical>; MAX_KNOBS],
    pub commit: CommitCounter,
}

impl Cacheable for Knobs {
    fn commit(&mut self, _dh: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _dh: &DisplayHandle) {
        if (self.switch, self.tint, self.rects) != (into.switch, into.tint, into.rects) {
            *into = Knobs {
                commit: into.commit,
                ..self
            };
            into.commit.increment();
        }
    }
}

pub fn knobs(states: &SurfaceData) -> Knobs {
    *states.cached_state.get::<Knobs>().current()
}

fn tint_of(argb: u32) -> [f32; 4] {
    let [alpha, red, green, blue] = argb.to_be_bytes();
    [red, green, blue, alpha].map(|channel| f32::from(channel) / 255.0)
}

struct Popover(Cell<PopoverShape>);

struct PanelFlags(Cell<Panel>);

pub fn panel(surface: &WlSurface) -> Option<Panel> {
    with_states(surface, |states| {
        states
            .data_map
            .get::<PanelFlags>()
            .map(|flags| flags.0.get())
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Facing {
    Top,
    Bottom,
    Left,
    Right,
}

fn metrics(shape: PopoverShape) -> PopoverMetrics {
    match shape {
        PopoverShape::Menu => PopoverMetrics {
            radius: DOCK_MENU_RADIUS,
            arrow_tip_radius: DOCK_MENU_ARROW_TIP_RADIUS,
            arrow_fillet: DOCK_MENU_ARROW_FILLET,
            ..POPOVER
        },
        PopoverShape::Label => PopoverMetrics {
            radius: DOCK_LABEL_RADIUS,
            arrow_width: DOCK_LABEL_ARROW_WIDTH,
            arrow_height: DOCK_LABEL_ARROW_HEIGHT,
            arrow_tip_radius: DOCK_LABEL_ARROW_TIP_RADIUS,
            arrow_fillet: DOCK_LABEL_ARROW_FILLET,
            ..POPOVER
        },
        _ => POPOVER,
    }
}

fn facing(
    anchor: Rectangle<i32, Logical>,
    popup: Rectangle<i32, Logical>,
    metrics: PopoverMetrics,
) -> (Facing, f64) {
    let edge = if popup.loc.y + popup.size.h <= anchor.loc.y {
        Facing::Bottom
    } else if popup.loc.x + popup.size.w <= anchor.loc.x {
        Facing::Right
    } else if popup.loc.x >= anchor.loc.x + anchor.size.w {
        Facing::Left
    } else {
        Facing::Top
    };
    let (anchor_centre, start, length) = match edge {
        Facing::Top | Facing::Bottom => (
            f64::from(anchor.loc.x) + f64::from(anchor.size.w) / 2.0,
            popup.loc.x,
            popup.size.w,
        ),
        Facing::Left | Facing::Right => (
            f64::from(anchor.loc.y) + f64::from(anchor.size.h) / 2.0,
            popup.loc.y,
            popup.size.h,
        ),
    };
    let inset = f64::from(metrics.radius + metrics.arrow_width / 2.0);
    let length = f64::from(length);
    if length < 2.0 * inset {
        return (edge, length / 2.0);
    }
    (
        edge,
        (anchor_centre - f64::from(start)).clamp(inset, length - inset),
    )
}

fn popover_facing(
    popup: &PopupSurface,
) -> Option<(Facing, f64, Size<i32, Logical>, PopoverMetrics)> {
    let metrics = with_states(popup.wl_surface(), |states| {
        states
            .data_map
            .get::<Popover>()
            .map(|popover| metrics(popover.0.get()))
    })?;
    popup.with_committed_state(|state| {
        state.map(|state| {
            let (edge, tip) = facing(state.positioner.anchor_rect, state.geometry, metrics);
            (edge, tip, state.geometry.size, metrics)
        })
    })
}

pub fn arrow(popup: &PopupSurface, scale: f64) -> Option<Arrow> {
    let (edge, tip, _, metrics) = popover_facing(popup)?;
    let scale = scale as f32;
    let height = (metrics.arrow_height * scale).ceil();
    Some(Arrow {
        tip: tip as f32 * scale,
        height,
        tip_radius: metrics.arrow_tip_radius * scale,
        fillet: metrics.arrow_fillet * scale,
        slope: metrics.arrow_width * scale / 2.0 / height,
        edge: edge as u8 as f32,
    })
}

pub fn arrow_tip(popup: &PopupSurface) -> Option<Point<i32, Logical>> {
    let (edge, tip, size, _) = popover_facing(popup)?;
    let tip = tip.round() as i32;
    Some(Point::from(match edge {
        Facing::Top => (tip, 0),
        Facing::Bottom => (tip, size.h),
        Facing::Left => (0, tip),
        Facing::Right => (size.w, tip),
    }))
}

fn set_popover_shape(surface: &WlSurface, shape: PopoverShape) {
    with_states(surface, |states| {
        states
            .data_map
            .get_or_insert(|| Popover(Cell::new(shape)))
            .0
            .set(shape);
    });
}

pub struct WindowStyle;

impl GlobalDispatch2<LimitlessWindowStyleV1, State> for WindowStyle {
    fn bind(
        &self,
        _state: &mut State,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<LimitlessWindowStyleV1>,
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, WindowStyle);
    }
}

impl Dispatch2<LimitlessWindowStyleV1, State> for WindowStyle {
    fn request(
        &self,
        state: &mut State,
        _client: &Client,
        _resource: &LimitlessWindowStyleV1,
        request: limitless_window_style_v1::Request,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, State>,
    ) {
        match request {
            limitless_window_style_v1::Request::SetBar { surface, bar } => {
                let Some(&radius) = BAR_CORNERS.get(u32::from(bar) as usize) else {
                    return;
                };
                with_states(&surface, |states| {
                    states
                        .data_map
                        .get_or_insert(|| BarCorner(Cell::new(radius)))
                        .0
                        .set(radius);
                });
            }
            limitless_window_style_v1::Request::SetDesktop { surface, desktop } => {
                with_states(&surface, |states| {
                    states
                        .data_map
                        .get_or_insert(|| WallpaperDesktop(Cell::new(desktop)))
                        .0
                        .set(desktop);
                });
            }
            limitless_window_style_v1::Request::SetPopover { surface } => {
                set_popover_shape(&surface, PopoverShape::Popover);
            }
            limitless_window_style_v1::Request::SetPopoverShape {
                surface,
                shape: WEnum::Value(shape),
            } => set_popover_shape(&surface, shape),
            limitless_window_style_v1::Request::SetPanel { surface, flags } => {
                let flags = match flags {
                    WEnum::Value(flags) => flags,
                    WEnum::Unknown(bits) => Panel::from_bits_truncate(bits),
                };
                with_states(&surface, |states| {
                    states
                        .data_map
                        .get_or_insert(|| PanelFlags(Cell::new(flags)))
                        .0
                        .set(flags);
                });
                let focused = state.seat.get_keyboard().unwrap().current_focus() == Some(surface);
                if focused && flags.contains(Panel::KeyOnlyIfNeeded) {
                    state.focus_top_window(SERIAL_COUNTER.next_serial());
                }
            }
            limitless_window_style_v1::Request::SetKnobs {
                surface,
                kind,
                tint,
                knobs,
            } => with_states(&surface, |states| {
                let parsed = crate::protocols::effects::parsed(&knobs);
                let mut cached = states.cached_state.get::<Knobs>();
                let pending = cached.pending();
                pending.switch = kind == WEnum::Value(Knob::Switch);
                pending.tint = tint_of(tint);
                pending.rects = *parsed.first_chunk().unwrap();
            }),
            _ => return,
        }
        state.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popover_arrow_faces_its_anchor_and_its_tip_points_at_the_anchor_centre_clamped_to_the_body()
     {
        let below = Rectangle::new((100, 60).into(), (300, 200).into());
        let inset = f64::from(POPOVER.radius + POPOVER.arrow_width / 2.0);
        let capsule = Rectangle::new((200, 20).into(), (40, 20).into());
        assert_eq!(facing(capsule, below, POPOVER), (Facing::Top, 120.0));
        let near_left = Rectangle::new((95, 20).into(), (10, 20).into());
        assert_eq!(facing(near_left, below, POPOVER), (Facing::Top, inset));
        let above = Rectangle::new((100, -300).into(), (300, 200).into());
        assert_eq!(facing(capsule, above, POPOVER), (Facing::Bottom, 120.0));
        let left_of = Rectangle::new((-400, -150).into(), (300, 200).into());
        assert_eq!(
            facing(capsule, left_of, POPOVER),
            (Facing::Right, 200.0 - inset)
        );
        let right_of = Rectangle::new((300, 25).into(), (300, 200).into());
        assert_eq!(facing(capsule, right_of, POPOVER), (Facing::Left, inset));
        let narrow = Rectangle::new((210, 60).into(), (40, 200).into());
        assert_eq!(facing(capsule, narrow, POPOVER), (Facing::Top, 20.0));
        let menu = metrics(PopoverShape::Menu);
        let menu_inset = f64::from(menu.radius + menu.arrow_width / 2.0);
        assert_eq!(facing(near_left, below, menu), (Facing::Top, menu_inset));
    }
}
