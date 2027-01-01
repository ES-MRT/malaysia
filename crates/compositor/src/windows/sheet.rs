use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use limitless::server::effects::limitless_effects_v1::limitless_visual_effect_v1::Material;
use smithay::desktop::Space;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point, Rectangle};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::wayland::shell::xdg::dialog::ToplevelDialogHint;

use crate::effects::focus_fade::FocusFade;
use crate::effects::{app_id, with_text};
use crate::protocols::effects::{self, EffectState, Kind};
use crate::protocols::window_style::Panel;
use crate::spring::{REDUCED_MOTION, rests, spring};
use crate::state::State;
use crate::windows::frame::{Window, shown};
use crate::windows::minimize::Minimized;
use crate::windows::stage::off_stage;
use crate::workspaces::full_screen::is_full_screen;

const ALERTS: [&str; 5] = [
    "org.malaysia.AgentAlert",
    "org.malaysia.Ask",
    "org.malaysia.Authenticate",
    DICTATION,
    "org.malaysia.Power",
];
const DICTATION: &str = "org.malaysia.Dictation";
pub const FORCE_QUIT: &str = "org.malaysia.ForceQuit";
pub const ACCESSIBILITY_SHORTCUTS: &str = "org.malaysia.AccessibilityShortcuts";
pub const STAGE_MANAGER: &str = "org.malaysia.StageManager";
const SYSTEM_WINDOWS: [&str; 4] = [
    "org.malaysia.About",
    ACCESSIBILITY_SHORTCUTS,
    FORCE_QUIT,
    STAGE_MANAGER,
];
const ABOUT_PANELS: &str = "org.malaysia.About.";

struct ShellOwned;

struct Presenting {
    started: Duration,
    drawn: Cell<Option<Presented>>,
}

#[derive(Clone, Copy)]
pub struct Presented {
    pub opacity: f32,
    pub lift: f64,
    pub scale: f64,
}

pub fn progress(elapsed: Duration, milliseconds: u32) -> f32 {
    (elapsed.as_secs_f32() * 1000.0 / milliseconds as f32).min(1.0)
}

pub fn eased(elapsed: Duration, milliseconds: u32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    ctdesign::cubic_bezier(x1, y1, x2, y2, progress(elapsed, milliseconds))
}

struct AlertMotion {
    start_scale: f32,
    peak_scale: f32,
    scale_start_ms: u32,
    peak_ms: u32,
    scale_in_curve: [f32; 4],
    present_ms: u32,
    settle: fn(f32) -> f32,
    fade_in_ms: u32,
    fade_in_curve: [f32; 4],
}

const SHEET_ALERT: AlertMotion = AlertMotion {
    start_scale: ctdesign::GLASS_ALERT_START_SCALE,
    peak_scale: ctdesign::GLASS_ALERT_PEAK_SCALE,
    scale_start_ms: ctdesign::GLASS_ALERT_SCALE_START_MS,
    peak_ms: ctdesign::GLASS_ALERT_PEAK_MS,
    scale_in_curve: ctdesign::GLASS_ALERT_SCALE_IN_CURVE,
    present_ms: ctdesign::GLASS_ALERT_PRESENT_MS,
    settle: ctdesign::ease_in_out,
    fade_in_ms: ctdesign::GLASS_ALERT_FADE_IN_MS,
    fade_in_curve: ctdesign::GLASS_ALERT_FADE_IN_CURVE,
};

const LONE_ALERT: AlertMotion = AlertMotion {
    start_scale: design::WINDOW_ALERT_START_SCALE,
    peak_scale: design::WINDOW_ALERT_PEAK_SCALE,
    scale_start_ms: design::WINDOW_ALERT_SCALE_START_MS,
    peak_ms: design::WINDOW_ALERT_PEAK_MS,
    scale_in_curve: design::WINDOW_ALERT_SCALE_IN_CURVE,
    present_ms: design::WINDOW_ALERT_PRESENT_MS,
    settle: |progress| {
        let [x1, y1, x2, y2] = design::WINDOW_ALERT_SETTLE_CURVE;
        ctdesign::cubic_bezier(x1, y1, x2, y2, progress)
    },
    fade_in_ms: design::WINDOW_ALERT_FADE_IN_MS,
    fade_in_curve: design::WINDOW_ALERT_FADE_IN_CURVE,
};

impl AlertMotion {
    fn scale(&self, elapsed: Duration) -> f32 {
        let since = |start: u32| elapsed.saturating_sub(Duration::from_millis(u64::from(start)));
        let grown = eased(
            since(self.scale_start_ms),
            self.peak_ms - self.scale_start_ms,
            self.scale_in_curve,
        );
        let settled = (self.settle)(progress(
            since(self.peak_ms),
            self.present_ms - self.peak_ms,
        ));
        self.start_scale
            + (self.peak_scale - self.start_scale) * grown
            + (1.0 - self.peak_scale) * settled
    }

    fn presented(&self, elapsed: Duration) -> Option<Presented> {
        let longest = self.fade_in_ms.max(self.present_ms);
        (elapsed.as_millis() < u128::from(longest)).then(|| Presented {
            opacity: eased(elapsed, self.fade_in_ms, self.fade_in_curve),
            lift: 0.0,
            scale: f64::from(self.scale(elapsed)),
        })
    }
}

fn presented_sheet(elapsed: Duration) -> Option<Presented> {
    let longest = ctdesign::GLASS_SHEET_FADE_IN_MS.max(ctdesign::GLASS_SHEET_SLIDE_IN_MS);
    (elapsed.as_millis() < u128::from(longest)).then(|| {
        let slid = eased(
            elapsed,
            ctdesign::GLASS_SHEET_SLIDE_IN_MS,
            ctdesign::GLASS_SHEET_SLIDE_IN_CURVE,
        );
        Presented {
            opacity: progress(elapsed, ctdesign::GLASS_SHEET_FADE_IN_MS),
            lift: f64::from(ctdesign::GLASS_SHEET_OFFSET * (1.0 - slid)),
            scale: 1.0,
        }
    })
}

fn presented_window(elapsed: Duration, longest_side: i32) -> Option<Presented> {
    let omega = f64::from(design::WINDOW_OPEN_OMEGA);
    let (missing, velocity) = spring(
        omega,
        f64::from(design::WINDOW_OPEN_DAMPING),
        f64::from(1.0 - design::WINDOW_OPEN_SCALE),
        0.0,
        elapsed.as_secs_f64(),
    );
    (!rests(omega, missing, velocity, f64::from(longest_side))).then_some(Presented {
        opacity: 1.0,
        lift: 0.0,
        scale: 1.0 - missing,
    })
}

pub fn presenting(window: &Window) -> Option<Presented> {
    window.user_data().get::<Presenting>()?.drawn.get()
}

pub fn drawn_before(window: &Window) -> bool {
    window.user_data().get::<Presenting>().is_some()
}

pub fn skip_presenting(window: &Window) {
    window.user_data().insert_if_missing(|| Presenting {
        started: Duration::ZERO,
        drawn: Cell::new(None),
    });
}

pub fn settle_presenting(window: &Window) {
    if let Some(presenting) = window.user_data().get::<Presenting>() {
        presenting.drawn.set(None);
    }
}

pub fn panel_effect(window: &Window) -> Option<EffectState> {
    let effect = with_states(window.toplevel().unwrap().wl_surface(), effects::committed);
    (matches!(
        effect.kind,
        Some(Kind::Material(Material::Sheet | Material::Alert))
    ) && effect.rects.contains(&window.geometry()))
    .then_some(effect)
}

pub fn is_alert(window: &Window) -> bool {
    panel_effect(window).is_some_and(|effect| effect.kind == Some(Kind::Material(Material::Alert)))
}

pub fn sheet_parent(window: &Window) -> Option<WlSurface> {
    with_states(window.toplevel().unwrap().wl_surface(), |states| {
        let role = states
            .data_map
            .get::<XdgToplevelSurfaceData>()?
            .lock()
            .unwrap();
        role.parent
            .clone()
            .filter(|_| role.dialog_hint == ToplevelDialogHint::Modal)
    })
}

pub fn attached(window: &Window) -> bool {
    let named = with_states(window.toplevel().unwrap().wl_surface(), |states| {
        let role = states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .unwrap()
            .lock()
            .unwrap();
        role.parent.is_some() || role.dialog_hint == ToplevelDialogHint::Modal
    });
    named || panel_effect(window).is_some()
}

pub fn mark_shell_owned(window: &Window) {
    window.user_data().insert_if_missing(|| ShellOwned);
}

fn shell_owned(window: &Window) -> bool {
    window.user_data().get::<ShellOwned>().is_some()
}

fn shell_window(window: &Window, wanted: impl Fn(&str) -> bool) -> bool {
    shell_owned(window)
        && window.toplevel().is_some_and(|toplevel| {
            with_text(toplevel.wl_surface(), app_id, |id| wanted(id)).unwrap_or(false)
        })
}

pub fn system_window(window: &Window) -> bool {
    shell_window(window, |id| {
        SYSTEM_WINDOWS.contains(&id) || ALERTS.contains(&id) || id.starts_with(ABOUT_PANELS)
    })
}

pub fn asks_the_person(window: &Window) -> bool {
    shell_window(window, |id| ALERTS.contains(&id))
}

pub fn has_alert_corners(window: &Window) -> bool {
    shell_window(window, |id| ALERTS.contains(&id) && id != DICTATION)
}

pub fn main_window(desktop: &Space<Window>) -> Option<&Window> {
    let main = desktop
        .elements()
        .rev()
        .find(|window| window.panel().is_none() && !off_stage(window))?;
    Some(sheet_root(desktop, main))
}

pub fn sheet_root<'a>(desktop: &'a Space<Window>, sheet: &'a Window) -> &'a Window {
    let mut main = sheet;
    while let Some(parent) = sheet_parent(main).and_then(|parent| {
        desktop
            .elements()
            .find(|window| window.toplevel().unwrap().wl_surface() == &parent)
    }) {
        main = parent;
    }
    main
}

pub fn with_sheets<'a>(
    desktop: &'a Space<Window>,
    window: &'a Window,
) -> impl DoubleEndedIterator<Item = &'a Window> {
    desktop.elements().filter(move |drawn| {
        shown(drawn.toplevel().unwrap().wl_surface()) && sheet_root(desktop, drawn) == window
    })
}

pub fn frame_with_sheets(
    desktop: &Space<Window>,
    window: &Window,
) -> Option<Rectangle<i32, Logical>> {
    with_sheets(desktop, window)
        .filter_map(|drawn| desktop.element_geometry(drawn))
        .reduce(Rectangle::merge)
}

pub fn child_below(desktop: &Space<Window>, parent: &Window) -> Option<Window> {
    let surface = parent.toplevel().unwrap().wl_surface();
    desktop
        .elements()
        .take_while(|window| *window != parent)
        .find(|window| window.toplevel().unwrap().parent().as_ref() == Some(surface))
        .cloned()
}

pub fn floating_below(desktop: &Space<Window>, raised: &Window) -> Option<Window> {
    let client = raised.toplevel().unwrap().client();
    desktop
        .elements()
        .take_while(|window| *window != raised)
        .find(|window| {
            window
                .panel()
                .is_some_and(|flags| flags.contains(Panel::Floating))
                && (window.toplevel().unwrap().client() == client || asks_the_person(window))
        })
        .cloned()
}

pub fn modal_child(desktop: &Space<Window>, parent: &Window) -> Option<Window> {
    let surface = parent.toplevel().unwrap().wl_surface();
    desktop
        .elements()
        .find(|window| window.alive() && sheet_parent(window).as_ref() == Some(surface))
        .cloned()
}

pub fn under_foreign_sheet(desktop: &Space<Window>, parent: &Window) -> bool {
    modal_child(desktop, parent).is_some_and(|sheet| {
        let sheet = sheet.toplevel().unwrap();
        shown(sheet.wl_surface()) && sheet.client() != parent.toplevel().unwrap().client()
    })
}

struct Veil {
    fade: RefCell<FocusFade>,
    drawn: Cell<f32>,
}

pub fn veiled(window: &Window) -> f32 {
    window
        .user_data()
        .get::<Veil>()
        .map_or(0.0, |veil| veil.drawn.get())
}

pub fn relocate_with_sheets(
    desktop: &mut Space<Window>,
    window: &Window,
    location: Point<i32, Logical>,
) {
    let Some(from) = desktop.element_location(window) else {
        return;
    };
    desktop.relocate_element(window, location);
    let mut parent = window.clone();
    while let Some(sheet) = modal_child(desktop, &parent) {
        if let Some(at) = desktop.element_location(&sheet) {
            desktop.relocate_element(&sheet, at + location - from);
        }
        parent = sheet;
    }
}

pub fn center_sheets(desktop: &mut Space<Window>, window: &Window) {
    let mut parent = window.clone();
    while let Some(sheet) = modal_child(desktop, &parent) {
        if let Some(frame) = desktop.element_geometry(&parent) {
            let free = frame.size - sheet.geometry().size;
            desktop.relocate_element(&sheet, frame.loc + free.downscale(2).to_point());
        }
        parent = sheet;
    }
}

impl State {
    pub fn open_shell_window(&self, wanted: &str) -> Option<Window> {
        self.desktops
            .iter()
            .flat_map(Space::elements)
            .chain(self.minimized.iter().flat_map(Minimized::windows))
            .find(|window| {
                window.alive()
                    && shell_owned(window)
                    && with_text(window.toplevel().unwrap().wl_surface(), app_id, |id| {
                        id == wanted
                    }) == Some(true)
            })
            .cloned()
    }

    pub fn modal_motion_held(&self) -> bool {
        REDUCED_MOTION.load(Ordering::Relaxed)
            || self.expansion.progress.value > 0.0
            || self.sliding()
    }

    pub fn advance_panels(&mut self, now: Duration) {
        let held = self.modal_motion_held();
        let fades_at = Instant::now();
        let mut moving = false;
        for desktop in &self.desktops {
            let mut has_sheets = false;
            for window in desktop.elements() {
                let is_sheet = sheet_parent(window).is_some();
                has_sheets |= is_sheet;
                if !shown(window.toplevel().unwrap().wl_surface()) {
                    continue;
                }
                let presenting = window.user_data().get_or_insert(|| Presenting {
                    started: now,
                    drawn: Cell::new(None),
                });
                let elapsed = now.saturating_sub(presenting.started);
                let drawn = if is_sheet && is_alert(window) {
                    SHEET_ALERT.presented(elapsed)
                } else if is_sheet {
                    presented_sheet(elapsed)
                } else if asks_the_person(window) {
                    LONE_ALERT.presented(elapsed)
                } else if window.panel().is_none() && !is_full_screen(window) {
                    let size = window.geometry().size;
                    presented_window(elapsed, size.w.max(size.h))
                } else {
                    None
                };
                let drawn = drawn.filter(|_| !held);
                presenting.drawn.set(drawn);
                moving |= drawn.is_some();
            }
            for window in desktop.elements() {
                let under = has_sheets && under_foreign_sheet(desktop, window);
                if !under && veiled(window) == 0.0 {
                    continue;
                }
                let veil = window.user_data().get_or_insert(|| Veil {
                    fade: RefCell::new(FocusFade::resting(false, fades_at)),
                    drawn: Cell::new(0.0),
                });
                let drawn = veil.fade.borrow_mut().toward(under, fades_at);
                veil.drawn.set(drawn);
                moving |= drawn != f32::from(u8::from(under));
            }
        }
        self.needs_redraw |= moving;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alert_without_a_parent_grows_past_its_size_and_settles_as_macos_measures_it() {
        let measured = [
            (46, 0.03),
            (101, 0.13),
            (158, 0.34),
            (212, 0.71),
            (268, 1.19),
            (296, 1.14),
            (351, 1.05),
            (410, 1.005),
        ];
        for (milliseconds, scale) in measured {
            let drawn = LONE_ALERT.scale(Duration::from_millis(milliseconds));
            assert!((drawn - scale).abs() < 0.02, "{milliseconds} ms: {drawn}");
        }
        assert!(LONE_ALERT.presented(Duration::from_millis(430)).is_none());
    }

    #[test]
    fn a_window_opens_opaque_at_98_percent_and_is_at_its_size_within_250_ms() {
        let at = |milliseconds| presented_window(Duration::from_millis(milliseconds), 1800);
        let first = at(0).unwrap();
        assert_eq!(first.opacity, 1.0);
        assert!((first.scale - 0.98).abs() < 1e-6);
        assert!(at(100).unwrap().scale > first.scale);
        assert!((250..2000).all(|milliseconds| at(milliseconds).is_none()));
    }
}
