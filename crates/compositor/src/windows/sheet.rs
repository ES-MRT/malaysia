use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use limitless::server::effects::limitless_effects_v1::limitless_visual_effect_v1::Material;
use smithay::desktop::Space;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{IsAlive, Logical, Point};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::wayland::shell::xdg::dialog::ToplevelDialogHint;

use crate::effects::focus_fade::FocusFade;
use crate::effects::{app_id, with_text};
use crate::protocols::effects::{self, EffectState, Kind};
use crate::protocols::window_style::Panel;
use crate::spring::REDUCED_MOTION;
use crate::state::State;
use crate::windows::frame::{Window, shown};

const ALERTS: [&str; 4] = [
    "org.malaysia.AgentAlert",
    "org.malaysia.Ask",
    "org.malaysia.Authenticate",
    "org.malaysia.Power",
];
pub const FORCE_QUIT: &str = "org.malaysia.ForceQuit";
pub const ACCESSIBILITY_SHORTCUTS: &str = "org.malaysia.AccessibilityShortcuts";
const SYSTEM_WINDOWS: [&str; 3] = ["org.malaysia.About", ACCESSIBILITY_SHORTCUTS, FORCE_QUIT];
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

fn alert_scale(elapsed: Duration) -> f32 {
    let growing = elapsed.saturating_sub(Duration::from_millis(u64::from(
        ctdesign::GLASS_ALERT_SCALE_START_MS,
    )));
    let grown = eased(
        growing,
        ctdesign::GLASS_ALERT_PEAK_MS - ctdesign::GLASS_ALERT_SCALE_START_MS,
        ctdesign::GLASS_ALERT_SCALE_IN_CURVE,
    );
    let settling = elapsed.saturating_sub(Duration::from_millis(u64::from(
        ctdesign::GLASS_ALERT_PEAK_MS,
    )));
    let settled = ctdesign::ease_in_out(progress(
        settling,
        ctdesign::GLASS_ALERT_PRESENT_MS - ctdesign::GLASS_ALERT_PEAK_MS,
    ));
    let peak = ctdesign::GLASS_ALERT_PEAK_SCALE;
    let start = ctdesign::GLASS_ALERT_START_SCALE;
    start + (peak - start) * grown + (1.0 - peak) * settled
}

fn presented(alert: bool, elapsed: Duration) -> Option<Presented> {
    let milliseconds = elapsed.as_millis();
    match alert {
        true => {
            let longest = ctdesign::GLASS_ALERT_FADE_IN_MS.max(ctdesign::GLASS_ALERT_PRESENT_MS);
            (milliseconds < u128::from(longest)).then(|| Presented {
                opacity: eased(
                    elapsed,
                    ctdesign::GLASS_ALERT_FADE_IN_MS,
                    ctdesign::GLASS_ALERT_FADE_IN_CURVE,
                ),
                lift: 0.0,
                scale: f64::from(alert_scale(elapsed)),
            })
        }
        false => {
            let longest = ctdesign::GLASS_SHEET_FADE_IN_MS.max(ctdesign::GLASS_SHEET_SLIDE_IN_MS);
            (milliseconds < u128::from(longest)).then(|| {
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
    }
}

pub fn presenting(window: &Window) -> Option<Presented> {
    window.user_data().get::<Presenting>()?.drawn.get()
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

pub fn system_window(window: &Window) -> bool {
    shell_owned(window)
        && window.toplevel().is_some_and(|toplevel| {
            with_text(toplevel.wl_surface(), app_id, |id| {
                SYSTEM_WINDOWS.contains(&id) || ALERTS.contains(&id) || id.starts_with(ABOUT_PANELS)
            })
            .unwrap_or(false)
        })
}

pub fn asks_the_person(window: &Window) -> bool {
    shell_owned(window)
        && window.toplevel().is_some_and(|toplevel| {
            with_text(toplevel.wl_surface(), app_id, |id| ALERTS.contains(&id)).unwrap_or(false)
        })
}

pub fn main_window(desktop: &Space<Window>) -> Option<&Window> {
    let main = desktop
        .elements()
        .rev()
        .find(|window| window.panel().is_none())?;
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
            .chain(self.minimized.iter().map(|minimized| &minimized.window))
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
            || self.slide.is_some()
    }

    pub fn advance_panels(&mut self, now: Duration) {
        let held = self.modal_motion_held();
        let fades_at = Instant::now();
        let mut moving = false;
        for desktop in &self.desktops {
            let mut has_sheets = false;
            for window in desktop.elements() {
                if sheet_parent(window).is_none() {
                    continue;
                }
                has_sheets = true;
                if !shown(window.toplevel().unwrap().wl_surface()) {
                    continue;
                }
                let presenting = window.user_data().get_or_insert(|| Presenting {
                    started: now,
                    drawn: Cell::new(None),
                });
                let drawn = presented(is_alert(window), now.saturating_sub(presenting.started))
                    .filter(|_| !held);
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
