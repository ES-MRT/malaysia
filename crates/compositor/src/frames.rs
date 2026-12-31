use std::os::fd::OwnedFd;
use std::time::Duration;

use smithay::backend::renderer::element::{
    RenderElementStates, default_primary_scanout_output_compare,
};
use smithay::desktop::utils::{
    OutputPresentationFeedback, surface_presentation_feedback_flags_from_states,
    surface_primary_scanout_output, update_surface_primary_scanout_output,
};
use smithay::desktop::{LayerMap, Space};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{Interest, Mode, PostAction};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Clock, Monotonic};
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;

use crate::protocols::color::{self, Description};
use crate::state::{Backend, State};
use crate::wallpaper::update_wallpaper_scanout;
use crate::windows::frame::Window;
use crate::workspaces::desktops::View;

const FLIP_TIMEOUT_REFRESHES: u32 = 30;
const RENDER_TIME_FLOOR: Duration = Duration::from_millis(2);
const RENDER_TIME_CEILING_REFRESHES: u32 = 2;
const RENDER_TIME_WINDOW: u8 = 60;
const DISPATCH_MARGIN: Duration = Duration::from_millis(1);
const HOST_COMPOSITING_SHARE: u32 = 3;
const DOUBLE_BUFFERING_SHARE: f64 = 0.95;
const FRAMES_BEFORE_DOUBLE_BUFFERING: u8 = 10;
const TRIPLE_BUFFERING_KILL_SWITCH: &str = "MALAYSIA_DISABLE_TRIPLE_BUFFERING";
const TALLY_PERIOD: Duration = Duration::from_secs(1);

pub struct FrameClock {
    pub refresh: Duration,
    pub variable: bool,
    last_presentation: Option<Duration>,
    longest_renders: [Duration; 2],
    renders_in_window: u8,
    triple_buffering_allowed: bool,
    triple_buffering: bool,
    frames_under_budget: u8,
}

impl FrameClock {
    fn new(refresh: Duration, triple_buffering_allowed: bool, variable: bool) -> FrameClock {
        FrameClock {
            refresh,
            variable,
            last_presentation: None,
            longest_renders: [Duration::ZERO; 2],
            renders_in_window: 0,
            triple_buffering_allowed,
            triple_buffering: false,
            frames_under_budget: 0,
        }
    }

    pub fn presented(&mut self, time: Duration) {
        self.last_presentation = Some(time);
    }

    pub fn next_presentation(&self, now: Duration) -> Duration {
        let Some(last) = self.last_presentation.filter(|_| !self.refresh.is_zero()) else {
            return now.saturating_add(self.refresh);
        };
        if self.variable {
            return now.max(last + self.refresh);
        }
        let refreshes = now.saturating_sub(last).as_nanos() / self.refresh.as_nanos() + 1;
        last + self.refresh * refreshes as u32
    }

    pub fn latch_opens(&self, target: Duration) -> Duration {
        let lead = match self.variable {
            true => self.render_time() + DISPATCH_MARGIN,
            false => self.refresh,
        };
        self.next_presentation(target.saturating_sub(Duration::from_nanos(1)))
            .saturating_sub(lead)
    }

    fn plan(&self, now: Duration, in_flight: u8) -> (Duration, Duration) {
        if in_flight > 0 {
            return (
                now,
                self.next_presentation(now) + self.refresh * u32::from(in_flight),
            );
        }
        let lead = self.render_time() + DISPATCH_MARGIN;
        let next = self.next_presentation(now);
        if now + lead <= next {
            return (next - lead, next);
        }
        (now, self.next_presentation(now + lead))
    }

    fn estimated_vblank(&self, now: Duration, callbacks_sent: Duration) -> Duration {
        match self.variable {
            true => now.max(callbacks_sent + self.refresh),
            false => self.next_presentation(now),
        }
    }

    fn frames_allowed(&self) -> u8 {
        1 + u8::from(self.triple_buffering)
    }

    fn render_time(&self) -> Duration {
        let [before, now] = self.longest_renders;
        before
            .max(now)
            .min(self.refresh * RENDER_TIME_CEILING_REFRESHES)
            .max(RENDER_TIME_FLOOR)
    }

    fn rendered(&mut self, render_time: Duration) {
        let [_, longest] = &mut self.longest_renders;
        *longest = render_time.max(*longest);
        self.renders_in_window += 1;
        if self.renders_in_window == RENDER_TIME_WINDOW {
            self.longest_renders = [*longest, Duration::ZERO];
            self.renders_in_window = 0;
        }
        if !self.triple_buffering_allowed {
            return;
        }
        let triple_buffering = self.triple_buffering;
        if render_time >= self.refresh {
            self.triple_buffering = true;
            self.frames_under_budget = 0;
        } else if render_time.as_secs_f64() < self.refresh.as_secs_f64() * DOUBLE_BUFFERING_SHARE {
            self.frames_under_budget = self.frames_under_budget.saturating_add(1);
            self.triple_buffering &= self.frames_under_budget < FRAMES_BEFORE_DOUBLE_BUFFERING;
        } else {
            self.frames_under_budget = 0;
        }
        if triple_buffering != self.triple_buffering {
            tracing::debug!(
                triple_buffering = self.triple_buffering,
                render_time = ?self.render_time(),
                "buffering changed"
            );
        }
    }
}

#[derive(Default)]
struct Tally {
    since: Duration,
    frames: u32,
    total: Duration,
    longest: Duration,
    late: u32,
}

impl Tally {
    fn add(&mut self, render_time: Duration, refresh: Duration, now: Duration) {
        self.frames += 1;
        self.total += render_time;
        self.longest = self.longest.max(render_time);
        self.late += u32::from(render_time >= refresh);
        if now.saturating_sub(self.since) < TALLY_PERIOD {
            return;
        }
        tracing::debug!(
            frames = self.frames,
            mean = ?self.total / self.frames,
            longest = ?self.longest,
            late = self.late,
            "frame times"
        );
        *self = Tally {
            since: now,
            ..Tally::default()
        };
    }
}

pub struct Frames {
    pub output: Output,
    pub needs_redraw: bool,
    pub clock: FrameClock,
    tally: Tally,
    pub in_flight: u8,
    waiting_for_estimated_vblank: bool,
    waiting_for_dispatch: bool,
    watching_flips: bool,
    flip_progress: Duration,
    pub drawn_at: Duration,
    callbacks_sent: Duration,
    pub view: View,
}

fn output_refresh(output: &Output) -> Duration {
    output
        .current_mode()
        .filter(|mode| mode.refresh > 0)
        .map(|mode| Duration::from_secs_f64(1000.0 / mode.refresh as f64))
        .unwrap_or_default()
}

impl Frames {
    pub fn new(output: &Output, variable: bool) -> Frames {
        Frames {
            output: output.clone(),
            needs_redraw: true,
            clock: FrameClock::new(
                output_refresh(output),
                std::env::var_os(TRIPLE_BUFFERING_KILL_SWITCH).is_none(),
                variable,
            ),
            tally: Tally::default(),
            in_flight: 0,
            waiting_for_estimated_vblank: false,
            waiting_for_dispatch: false,
            watching_flips: false,
            flip_progress: Duration::ZERO,
            drawn_at: Duration::ZERO,
            callbacks_sent: Duration::ZERO,
            view: View::default(),
        }
    }

    fn rendered(&mut self, render_time: Duration) {
        self.clock.rendered(render_time);
        self.tally
            .add(render_time, self.clock.refresh, monotonic_now());
    }

    pub fn retune(&mut self, variable: bool) {
        self.clock = FrameClock::new(
            output_refresh(&self.output),
            self.clock.triple_buffering_allowed,
            variable,
        );
    }
}

pub fn monotonic_now() -> Duration {
    Clock::<Monotonic>::new().now().into()
}

pub fn mapped_windows(desktops: &[Space<Window>]) -> impl Iterator<Item = &Window> {
    desktops
        .iter()
        .filter(|desktop| desktop.outputs().next().is_some())
        .flat_map(Space::elements)
}

pub fn scanout(
    output: &Output,
    desktops: &[Space<Window>],
    layers: &LayerMap,
    promised: Option<&(WlSurface, Description)>,
    states: &RenderElementStates,
) -> OutputPresentationFeedback {
    update_wallpaper_scanout(layers, output, states);
    let scale = output.current_scale().fractional_scale();
    let mut feedback = OutputPresentationFeedback::new(output);
    let flags = |surface: &WlSurface, _: &SurfaceData| {
        surface_presentation_feedback_flags_from_states(surface, None, states)
    };
    let shown = color::description_of(output);
    for window in mapped_windows(desktops) {
        let preferred = promised
            .filter(|(surface, _)| window.toplevel().unwrap().wl_surface() == surface)
            .map_or(shown, |(_, description)| *description);
        window.with_surfaces(|surface, data| {
            update_surface_primary_scanout_output(
                surface,
                output,
                data,
                None,
                states,
                default_primary_scanout_output_compare,
            );
            if surface_primary_scanout_output(surface, data).as_ref() == Some(output) {
                with_fractional_scale(data, |fractional| fractional.set_preferred_scale(scale));
                color::prefer(data, preferred);
            }
        });
        window.take_presentation_feedback(&mut feedback, surface_primary_scanout_output, flags);
    }
    for layer in layers.layers() {
        layer.take_presentation_feedback(&mut feedback, surface_primary_scanout_output, flags);
    }
    feedback
}

impl State {
    pub fn frames_index(&self, output: &Output) -> Option<usize> {
        self.frames
            .iter()
            .position(|frames| frames.output == *output)
    }

    pub fn forget_frames_in_flight(&mut self) {
        for frames in &mut self.frames {
            frames.in_flight = 0;
        }
    }

    pub fn redraw_if_needed(&mut self) {
        if std::mem::take(&mut self.needs_redraw) {
            for frames in &mut self.frames {
                frames.needs_redraw = true;
            }
        }
        for index in 0..self.frames.len() {
            let frames = &self.frames[index];
            if !frames.needs_redraw
                || frames.waiting_for_estimated_vblank
                || frames.waiting_for_dispatch
            {
                continue;
            }
            if self.backend.draws(&frames.output) {
                self.schedule_render(index);
            }
        }
    }

    fn schedule_render(&mut self, index: usize) {
        let frames = &self.frames[index];
        let (frames_allowed, host_compositing) = match &self.backend {
            Backend::Drm(_) => (frames.clock.frames_allowed(), Duration::ZERO),
            Backend::Winit(_) => (1, frames.clock.refresh / HOST_COMPOSITING_SHARE),
        };
        if frames.in_flight >= frames_allowed {
            return;
        }
        let now = monotonic_now();
        let (dispatch, target) = frames.clock.plan(now, frames.in_flight);
        let dispatch = dispatch.saturating_sub(host_compositing);
        if dispatch <= now {
            return self.render(index, target - now);
        }
        let output = frames.output.clone();
        let timer = Timer::from_duration(dispatch - now);
        match self.loop_handle.insert_source(timer, move |_, _, state| {
            let Some(index) = state.frames_index(&output) else {
                return TimeoutAction::Drop;
            };
            state.frames[index].waiting_for_dispatch = false;
            if state.backend.draws(&output) {
                state.render(index, target.saturating_sub(monotonic_now()));
            }
            TimeoutAction::Drop
        }) {
            Ok(_) => self.frames[index].waiting_for_dispatch = true,
            Err(error) => tracing::error!(%error, "dispatch timer failed"),
        }
    }

    pub fn measure_render(&mut self, index: usize, started: Duration, fence: Option<OwnedFd>) {
        let Some(fence) = fence else {
            return self.frames[index].rendered(monotonic_now() - started);
        };
        let output = self.frames[index].output.clone();
        let source = Generic::new(fence, Interest::READ, Mode::OneShot);
        if let Err(error) = self.loop_handle.insert_source(source, move |_, _, state| {
            if let Some(index) = state.frames_index(&output) {
                state.frames[index].rendered(monotonic_now() - started);
            }
            Ok(PostAction::Remove)
        }) {
            tracing::error!(%error, "render fence source failed");
        }
    }

    pub fn frame_in_flight(&mut self, index: usize) {
        let frames = &mut self.frames[index];
        if frames.in_flight == 0 {
            frames.flip_progress = monotonic_now();
        }
        frames.in_flight += 1;
        self.watch_flips(index);
    }

    pub fn flip_finished(&mut self, index: usize) {
        let frames = &mut self.frames[index];
        frames.in_flight = frames.in_flight.saturating_sub(1);
        frames.flip_progress = monotonic_now();
    }

    pub fn wait_for_estimated_vblank(&mut self, index: usize) {
        let frames = &self.frames[index];
        if frames.waiting_for_estimated_vblank {
            return;
        }
        let now = monotonic_now();
        let vblank = frames.clock.estimated_vblank(now, frames.callbacks_sent);
        let output = frames.output.clone();
        let timer = Timer::from_duration(vblank - now);
        match self.loop_handle.insert_source(timer, move |_, _, state| {
            let Some(index) = state.frames_index(&output) else {
                return TimeoutAction::Drop;
            };
            let frames = &mut state.frames[index];
            frames.waiting_for_estimated_vblank = false;
            let since_callbacks = monotonic_now().saturating_sub(frames.callbacks_sent);
            if since_callbacks >= frames.clock.refresh / 2 {
                state.frame_done(index);
            }
            TimeoutAction::Drop
        }) {
            Ok(_) => self.frames[index].waiting_for_estimated_vblank = true,
            Err(error) => tracing::error!(%error, "frame timer failed"),
        }
    }

    pub fn callbacks_sent(&mut self, index: usize) {
        self.frames[index].callbacks_sent = monotonic_now();
    }

    fn watch_flips(&mut self, index: usize) {
        let frames = &self.frames[index];
        if frames.watching_flips {
            return;
        }
        let timeout = frames.clock.refresh * FLIP_TIMEOUT_REFRESHES;
        let output = frames.output.clone();
        match self
            .loop_handle
            .insert_source(Timer::from_duration(timeout), move |_, _, state| {
                let Some(index) = state.frames_index(&output) else {
                    return TimeoutAction::Drop;
                };
                let frames = &mut state.frames[index];
                if frames.in_flight == 0 {
                    frames.watching_flips = false;
                    return TimeoutAction::Drop;
                }
                let stalled = monotonic_now().saturating_sub(frames.flip_progress);
                if stalled < timeout {
                    return TimeoutAction::ToDuration(timeout - stalled);
                }
                let Backend::Drm(drm) = &mut state.backend else {
                    return TimeoutAction::ToDuration(timeout);
                };
                tracing::warn!(
                    ?stalled,
                    output = output.name(),
                    "a frame was never presented"
                );
                drm.forget_flip(&output);
                state.flip_finished(index);
                TimeoutAction::ToDuration(timeout)
            }) {
            Ok(_) => self.frames[index].watching_flips = true,
            Err(error) => tracing::error!(%error, "flip watchdog failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REFRESH: Duration = Duration::from_millis(16);

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_next_presentation_is_the_first_vblank_after_now_on_the_last_ones_grid() {
        let mut clock = FrameClock::new(REFRESH, true, false);
        assert_eq!(clock.next_presentation(ms(100)), ms(116));
        clock.presented(ms(100));
        assert_eq!(clock.next_presentation(ms(100)), ms(116));
        assert_eq!(clock.next_presentation(ms(120)), ms(132));
        assert_eq!(clock.next_presentation(ms(90)), ms(116));
    }

    #[test]
    fn a_commit_for_a_later_time_waits_for_the_refresh_that_ends_at_or_after_it() {
        let mut clock = FrameClock::new(REFRESH, true, false);
        clock.presented(ms(100));
        assert_eq!(clock.latch_opens(ms(132)), ms(116));
        assert_eq!(clock.latch_opens(ms(133)), ms(132));
        assert_eq!(clock.latch_opens(ms(90)), ms(100));
        let not_shown_yet = FrameClock::new(REFRESH, true, false);
        assert!(not_shown_yet.latch_opens(Duration::MAX) > ms(133));
        let mut variable = FrameClock::new(REFRESH, true, true);
        variable.presented(ms(100));
        variable.rendered(ms(5));
        let opens = variable.latch_opens(ms(133));
        assert!(ms(126) < opens && opens <= ms(127));
    }

    #[test]
    fn a_frame_starts_its_render_time_and_margin_before_the_next_vblank_or_at_once_when_late() {
        let mut clock = FrameClock::new(REFRESH, true, false);
        clock.presented(ms(100));
        clock.rendered(ms(5));
        assert_eq!(clock.plan(ms(101), 0), (ms(110), ms(116)));
        assert_eq!(clock.plan(ms(112), 0), (ms(112), ms(132)));
        assert_eq!(clock.plan(ms(101), 1), (ms(101), ms(132)));
    }

    #[test]
    fn a_slow_render_is_expected_again_for_at_least_sixty_frames_and_forgotten_after_twice_that() {
        let mut clock = FrameClock::new(REFRESH, true, false);
        clock.rendered(ms(9));
        for _ in 0..RENDER_TIME_WINDOW {
            clock.rendered(ms(3));
        }
        assert_eq!(clock.render_time(), ms(9));
        for _ in 0..RENDER_TIME_WINDOW {
            clock.rendered(ms(3));
        }
        assert_eq!(clock.render_time(), ms(3));
    }

    #[test]
    fn a_second_frame_flies_only_while_rendering_takes_a_refresh_and_ten_fast_frames_end_it() {
        let mut clock = FrameClock::new(REFRESH, true, false);
        clock.rendered(ms(15));
        assert_eq!(clock.frames_allowed(), 1);
        clock.rendered(ms(17));
        assert_eq!(clock.frames_allowed(), 2);
        for _ in 0..9 {
            clock.rendered(ms(4));
        }
        assert_eq!(clock.frames_allowed(), 2);
        clock.rendered(ms(4));
        assert_eq!(clock.frames_allowed(), 1);
        let mut killed = FrameClock::new(REFRESH, false, false);
        killed.rendered(ms(30));
        assert_eq!(killed.frames_allowed(), 1);
    }

    #[test]
    fn under_variable_refresh_a_frame_flips_once_ready_but_never_faster_than_the_fastest_rate() {
        let mut clock = FrameClock::new(REFRESH, true, true);
        assert_eq!(clock.next_presentation(ms(100)), ms(116));
        clock.presented(ms(100));
        clock.rendered(ms(5));
        assert_eq!(clock.next_presentation(ms(105)), ms(116));
        assert_eq!(clock.next_presentation(ms(250)), ms(250));
        assert_eq!(clock.plan(ms(101), 0), (ms(110), ms(116)));
        assert_eq!(clock.plan(ms(113), 0), (ms(113), ms(119)));
        assert_eq!(clock.plan(ms(400), 0), (ms(400), ms(406)));
        assert_eq!(clock.plan(ms(400), 1), (ms(400), ms(416)));
    }

    #[test]
    fn idle_frame_callbacks_pace_at_the_fastest_rate_after_the_last_ones_under_variable_refresh() {
        let mut clock = FrameClock::new(REFRESH, true, true);
        clock.presented(ms(100));
        assert_eq!(clock.estimated_vblank(ms(500), ms(495)), ms(511));
        assert_eq!(clock.estimated_vblank(ms(500), ms(300)), ms(500));
        let mut fixed = FrameClock::new(REFRESH, true, false);
        fixed.presented(ms(100));
        assert_eq!(fixed.estimated_vblank(ms(500), ms(495)), ms(516));
    }
}
