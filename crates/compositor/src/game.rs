use std::cell::Cell;
use std::fmt::Write;
use std::time::Duration;

use config::{GameMode, GameOverlay, GameScaling};
use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State as ToplevelState;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Buffer, Logical, Physical, Point, Rectangle, Size};
use smithay::wayland::compositor::{BufferAssignment, SurfaceAttributes, get_parent, with_states};
use smithay::wayland::shell::xdg::XdgToplevelSurfaceRoleAttributes;

use crate::displays::output_geometry;
use crate::effects::{GameLook, app_id, with_text};
use crate::frames::monotonic_now;
use crate::localize::tr;
use crate::state::State;
use crate::workspaces::full_screen::fills_screen;

const COUNTED: Duration = Duration::from_secs(1);

pub struct Game {
    settings: GameMode,
    playing: Option<Playing>,
    background_interval: Option<Duration>,
    frames: u32,
    counted_at: Duration,
    card: String,
    figures: String,
}

struct Playing {
    surface: WlSurface,
    interval: Option<Duration>,
}

#[derive(Default)]
struct LastSlot(Cell<Duration>);

fn next_slot(last: Duration, now: Duration, interval: Duration) -> Duration {
    (last + interval).max(now.saturating_sub(interval / 2))
}

fn interval(limit: u32) -> Option<Duration> {
    (limit > 0).then(|| Duration::from_secs(1) / limit)
}

fn app_id_behind(window: &XdgToplevelSurfaceRoleAttributes) -> Option<&str> {
    let in_front = window
        .last_acked
        .as_ref()
        .is_some_and(|configure| configure.state.states.contains(ToplevelState::Activated));
    app_id(window).filter(|_| !in_front)
}

pub fn fits(source: Size<f64, Buffer>, screen: Size<i32, Physical>) -> bool {
    let (width, height) = (f64::from(screen.w), f64::from(screen.h));
    source.w > 0.0
        && source.h > 0.0
        && source.w <= width
        && source.h <= height
        && (source.w < width || source.h < height)
}

pub fn whole_area(
    screen: Rectangle<i32, Physical>,
    source: Size<f64, Buffer>,
) -> Rectangle<i32, Physical> {
    let times = (f64::from(screen.size.w) / source.w)
        .min(f64::from(screen.size.h) / source.h)
        .floor();
    let size: Size<i32, Physical> = (
        (source.w * times).round() as i32,
        (source.h * times).round() as i32,
    )
        .into();
    let bars = screen.size - size;
    Rectangle::new(screen.loc + Point::from((bars.w / 2, bars.h / 2)), size)
}

fn point_in_whole(
    screen: Rectangle<i32, Logical>,
    source: Size<f64, Buffer>,
    scale: f64,
    location: Point<f64, Logical>,
) -> Option<Point<f64, Logical>> {
    let physical = screen.to_physical_precise_round(scale);
    if !fits(source, physical.size) {
        return None;
    }
    let area = whole_area(physical, source).to_f64().to_logical(scale);
    let within = location - area.loc;
    Some(Point::from((
        (within.x / area.size.w).clamp(0.0, 1.0) * f64::from(screen.size.w),
        (within.y / area.size.h).clamp(0.0, 1.0) * f64::from(screen.size.h),
    )))
}

impl Game {
    pub fn load() -> Game {
        Game {
            settings: GameMode::load(),
            playing: None,
            background_interval: None,
            frames: 0,
            counted_at: Duration::ZERO,
            card: String::new(),
            figures: String::new(),
        }
    }

    pub fn slot(&mut self, surface: &WlSurface) -> Option<Duration> {
        let front = self.playing.as_ref();
        if front.is_none() && self.background_interval.is_none() {
            return None;
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        let front = front.filter(|playing| playing.surface == root);
        let in_front = front.is_some();
        let interval = match front {
            Some(playing) => playing.interval,
            None => Some(self.background_interval.filter(|_| {
                with_text(&root, app_id_behind, |id| self.settings.is_known_game(id)) == Some(true)
            })?),
        };
        with_states(surface, |states| {
            let mut attributes = states.cached_state.get::<SurfaceAttributes>();
            if !matches!(
                attributes.pending().buffer,
                Some(BufferAssignment::NewBuffer(_))
            ) {
                return None;
            }
            self.frames += u32::from(in_front);
            let interval = interval?;
            let now = monotonic_now();
            let last = &states.data_map.get_or_insert(LastSlot::default).0;
            last.set(next_slot(last.get(), now, interval));
            (last.get() > now).then_some(last.get())
        })
    }

    fn count(&mut self) {
        let now = monotonic_now();
        let elapsed = now.saturating_sub(self.counted_at);
        if elapsed < COUNTED {
            return;
        }
        let rate = (f64::from(self.frames) / elapsed.as_secs_f64()).round();
        self.frames = 0;
        self.counted_at = now;
        self.figures.clear();
        let _ = write!(self.figures, "{rate} {}", tr!("frames-per-second"));
        if self.settings.overlay == GameOverlay::Card && !self.card.is_empty() {
            let _ = write!(self.figures, "  {}", self.card);
        }
    }
}

impl State {
    pub fn reload_game(&mut self) {
        self.game.settings = GameMode::load();
        self.limit_games();
    }

    pub fn limit_games(&mut self) {
        let limit = self.game.settings.background_limit(self.on_battery());
        self.game.background_interval = interval(limit);
        self.game.playing = None;
        self.backend.renderer_and_effects().1.game.take();
        self.needs_redraw = true;
    }

    fn on_battery(&self) -> bool {
        self.lid.has_battery && !self.lid.on_power
    }

    pub fn show_card_figures(&mut self, card: String) {
        self.game.card = card;
    }

    pub fn follow_game(&mut self) {
        let desktop = &self.desktops[self.current_desktop];
        let window = match self.game.settings.active && !self.expansion.open {
            true => desktop.elements().find(|window| fills_screen(window)),
            false => None,
        };
        let surface = window.map(|window| window.toplevel().unwrap().wl_surface());
        if surface == self.game.playing.as_ref().map(|playing| &playing.surface) {
            return;
        }
        let settings = &self.game.settings;
        let on_battery = self.on_battery();
        let found = surface.and_then(|surface| {
            with_text(surface, app_id, |id| {
                let game = settings.games.get(id)?;
                Some((
                    Playing {
                        surface: surface.clone(),
                        interval: interval(settings.front_limit(id, on_battery)),
                    },
                    GameLook {
                        surface: surface.clone(),
                        scaling: settings.scaling,
                        sharpness: game.sharpness,
                    },
                ))
            })
            .flatten()
        });
        let (playing, look) = found.unzip();
        self.game.playing = playing;
        self.game.figures.clear();
        self.game.frames = 0;
        self.game.counted_at = monotonic_now();
        self.backend.renderer_and_effects().1.game.replace(look);
    }

    pub fn push_game_figures(&mut self, output: &Output) {
        if self.game.settings.overlay == GameOverlay::None || self.lock.locked() {
            return;
        }
        let shown_here = self.game.playing.as_ref().is_some_and(|playing| {
            self.window_for_surface(&playing.surface)
                .and_then(|window| self.desktops[self.current_desktop].element_location(window))
                .is_some_and(|location| output_geometry(output).contains(location))
        });
        if !shown_here {
            return;
        }
        self.game.count();
        if self.game.figures.is_empty() {
            return;
        }
        let (renderer, effects) = self.backend.renderer_and_effects();
        effects.push_game_figures(
            renderer,
            output,
            &self.game.figures,
            &mut self.frame_elements,
        );
    }

    pub fn point_in_whole_game(
        &self,
        surface: &WlSurface,
        screen: Rectangle<i32, Logical>,
        location: Point<f64, Logical>,
    ) -> Option<Point<f64, Logical>> {
        if self.game.settings.scaling != GameScaling::Whole
            || self.game.playing.as_ref()?.surface != *surface
        {
            return None;
        }
        let scale = self.output_at(location)?.current_scale().fractional_scale();
        let source = with_renderer_surface_state(surface, |state| {
            let view = state.view()?;
            let times = f64::from(state.buffer_scale());
            (view.dst == screen.size)
                .then(|| Size::from((view.src.size.w * times, view.src.size.h * times)))
        })??;
        point_in_whole(screen, source, scale, location)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_millis(20);

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn a_limited_game_keeps_its_rate_and_forgives_a_frame_that_came_a_little_early() {
        assert_eq!(next_slot(ms(100), ms(101), INTERVAL), ms(120));
        assert_eq!(next_slot(ms(100), ms(125), INTERVAL), ms(120));
        assert_eq!(next_slot(ms(120), ms(139), INTERVAL), ms(140));
        assert_eq!(next_slot(ms(100), ms(500), INTERVAL), ms(490));
    }

    #[test]
    fn a_whole_scaled_game_is_centred_at_the_largest_exact_multiple_that_fits() {
        let screen = Rectangle::new((10, 0).into(), (2560, 1440).into());
        let twice = whole_area(screen, (1280.0, 720.0).into());
        assert_eq!(twice, screen);
        let once = whole_area(screen, (1920.0, 1080.0).into());
        assert_eq!(once, Rectangle::new((330, 180).into(), (1920, 1080).into()));
        assert!(!fits((2560.0, 1440.0).into(), screen.size));
        assert!(!fits((3840.0, 2160.0).into(), screen.size));
    }

    fn near(point: Option<Point<f64, Logical>>, x: f64, y: f64) -> bool {
        point.is_some_and(|point| (point.x - x).abs() < 1e-6 && (point.y - y).abs() < 1e-6)
    }

    #[test]
    fn the_pointer_over_a_whole_scaled_game_lands_on_the_pixel_under_it_and_stays_inside_from_the_bars()
     {
        let screen = Rectangle::new((0, 0).into(), (2560, 1440).into());
        let at = |x, y| point_in_whole(screen, (1920.0, 1080.0).into(), 1.0, (x, y).into());
        assert!(near(at(320.0, 180.0), 0.0, 0.0));
        assert!(near(at(1280.0, 720.0), 1280.0, 720.0));
        assert!(near(at(2240.0, 1260.0), 2560.0, 1440.0));
        assert!(near(at(100.0, 1400.0), 0.0, 1440.0));
        let filled = point_in_whole(screen, (1280.0, 720.0).into(), 1.0, (700.0, 300.0).into());
        assert!(near(filled, 700.0, 300.0));
        let native = point_in_whole(screen, (2560.0, 1440.0).into(), 1.0, (700.0, 300.0).into());
        assert_eq!(native, None);
    }

    #[test]
    fn the_pointer_over_a_whole_scaled_game_is_right_on_a_scaled_display_beside_another() {
        let screen = Rectangle::new((1280, 0).into(), (1280, 800).into());
        let at = |x, y| point_in_whole(screen, (800.0, 600.0).into(), 1.5, (x, y).into());
        let left_bar = 160.0 / 1.5;
        assert!(near(at(1280.0 + left_bar, 0.0), 0.0, 0.0));
        assert!(near(at(1920.0, 400.0), 640.0, 400.0));
        assert!(near(at(2560.0 - left_bar, 800.0), 1280.0, 800.0));
        assert!(near(at(1290.0, 400.0), 0.0, 400.0));
    }
}
