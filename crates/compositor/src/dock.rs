use std::time::Duration;

use smithay::desktop::{LayerSurface, layer_map_for_output};
use smithay::output::Output;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{FrameExtents, Logical, Point};
use smithay::wayland::shell::wlr_layer::{Anchor, ExclusiveZone};

use crate::displays::output_geometry;
use crate::layers::{dock_plate, is_dock};
use crate::state::State;

impl State {
    fn dock(&self) -> Option<(Output, LayerSurface)> {
        self.outputs().find_map(|output| {
            let dock = layer_map_for_output(output)
                .layers()
                .find(|surface| is_dock(surface))
                .cloned()?;
            Some((output.clone(), dock))
        })
    }

    pub fn dock_output(&self) -> Output {
        self.dock()
            .map_or_else(|| self.output.clone(), |(output, _)| output)
    }

    pub fn hidden_dock(&self) -> Option<(Output, FrameExtents<i32, Logical>)> {
        let (output, dock) = self.dock().filter(|_| self.dock.autohide)?;
        let layer = dock.cached_state();
        let ExclusiveZone::Exclusive(strip) = layer.exclusive_zone else {
            return None;
        };
        let plate = dock_plate(&dock).size;
        let edge_gap = design::DOCK_EDGE_GAP.round() as i32 + self.screen_frame.dock_inset();
        let beside = edge_gap - self.screen_frame.width().max(strip as i32);
        let room = match layer.exclusive_edge {
            Some(Anchor::LEFT) => FrameExtents::new(plate.w + beside, 0, 0, 0),
            Some(Anchor::RIGHT) => FrameExtents::new(0, plate.w + beside, 0, 0),
            _ => FrameExtents::new(0, 0, 0, plate.h + beside),
        };
        Some((output, room))
    }

    pub fn track_dock(&mut self, location: Point<f64, Logical>) {
        if self.frames.len() < 2 {
            self.dock_push = None;
            return;
        }
        let pushed = self.dock().and_then(|(holder, dock)| {
            let screen = self.output_at(location)?;
            let past = past_dock_edge(&dock, screen, location)?;
            (*screen != holder && self.output_at(past).is_none()).then(|| screen.clone())
        });
        match pushed {
            None => self.dock_push = None,
            Some(screen)
                if self
                    .dock_push
                    .as_ref()
                    .is_some_and(|(armed, _)| *armed == screen) => {}
            Some(screen) => self.arm_dock(screen),
        }
    }

    fn arm_dock(&mut self, screen: Output) {
        let now = self.start_time.elapsed();
        self.dock_push = Some((screen.clone(), now));
        let delay = Duration::from_millis(u64::from(ctdesign::FULLSCREEN_BAR.reveal_delay_ms));
        if let Err(error) =
            self.loop_handle
                .insert_source(Timer::from_duration(delay), move |_, _, state| {
                    if state.dock_push == Some((screen.clone(), now)) {
                        state.move_dock(&screen);
                    }
                    TimeoutAction::Drop
                })
        {
            tracing::error!(%error, "dock timer failed");
        }
    }

    fn move_dock(&mut self, to: &Output) {
        self.dock_push = None;
        let Some((from, dock)) = self.dock() else {
            return;
        };
        layer_map_for_output(&from).unmap_layer(&dock);
        let mapped = layer_map_for_output(to).map_layer(&dock);
        match mapped {
            Ok(()) => self.arrive(&dock),
            Err(error) => tracing::warn!(%error, "dock not moved"),
        }
        self.fit_to_work_area();
        self.needs_redraw = true;
    }
}

fn past_dock_edge(
    dock: &LayerSurface,
    screen: &Output,
    location: Point<f64, Logical>,
) -> Option<Point<f64, Logical>> {
    let anchor = dock.cached_state().anchor;
    let area = output_geometry(screen).to_f64();
    let right = area.loc.x + area.size.w;
    let bottom = area.loc.y + area.size.h;
    let only = |edge: Anchor, opposite: Anchor| anchor.contains(edge) && !anchor.contains(opposite);
    if only(Anchor::BOTTOM, Anchor::TOP) {
        (location.y >= bottom - 1.0).then(|| (location.x, bottom).into())
    } else if only(Anchor::LEFT, Anchor::RIGHT) {
        (location.x <= area.loc.x).then(|| (area.loc.x - 1.0, location.y).into())
    } else if only(Anchor::RIGHT, Anchor::LEFT) {
        (location.x >= right - 1.0).then(|| (right, location.y).into())
    } else {
        None
    }
}
