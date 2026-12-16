use std::os::fd::AsFd;
use std::sync::atomic::Ordering;

use malaysia_config::{Change, Displays, Keyboard, Watch};
use smithay::desktop::{Space, layer_map_for_output};
use smithay::output::Scale;
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;

use crate::backend::scale::closest_scale;
use crate::spring::REDUCED_MOTION;
use crate::state::{Backend, State};

pub fn watch(loop_handle: &LoopHandle<'static, State>) -> Result<(), Box<dyn std::error::Error>> {
    let mut watch = Watch::new()?;
    let fd = watch.as_fd().try_clone_to_owned()?;
    loop_handle.insert_source(
        Generic::new(fd, Interest::READ, Mode::Level),
        move |_, _, state| match watch.drain() {
            Ok(events) => {
                if events.iter().any(Change::restyles) {
                    state.restyle();
                }
                if events
                    .iter()
                    .any(|event| matches!(event, Change::Defaults(_)))
                {
                    state.set_key_repeat();
                    state.minimize_effect = malaysia_config::Dock::load().minimize_effect;
                    state.shake.enabled = malaysia_config::Accessibility::load().shake_to_locate;
                    state.idle.settings = malaysia_config::LockScreen::load();
                    state.watch_idle();
                    state.apply_refresh();
                    state.apply_scale();
                    if let Backend::Drm(drm) = &mut state.backend {
                        drm.apply_trackpad();
                    }
                }
                Ok(PostAction::Continue)
            }
            Err(error) => {
                tracing::warn!(%error, "the settings are no longer followed");
                Ok(PostAction::Remove)
            }
        },
    )?;
    Ok(())
}

impl State {
    fn set_key_repeat(&self) {
        let keyboard = Keyboard::load();
        self.seat
            .get_keyboard()
            .unwrap()
            .change_repeat_info(keyboard.repeat_rate.into(), keyboard.repeat_delay.into());
    }

    fn apply_refresh(&mut self) {
        if let Backend::Drm(drm) = &mut self.backend
            && let Some(variable) = drm.apply_refresh(&self.output)
        {
            self.frames.retune(&self.output, variable);
            self.needs_redraw = true;
        }
    }

    pub fn apply_scale(&mut self) {
        let scale = self.chosen_scale();
        if scale != self.output.current_scale().fractional_scale() {
            tracing::info!(scale, "scale chosen");
            self.rescale(scale);
        }
    }

    pub fn chosen_scale(&self) -> f64 {
        let wanted = Displays::load().scale.get(&self.output.name()).copied();
        match &self.backend {
            Backend::Drm(drm) => wanted.map_or(drm.automatic_scale, |wanted| {
                closest_scale(&drm.scales, wanted)
            }),
            Backend::Winit(winit) => wanted.unwrap_or(winit.host_scale),
        }
    }

    pub fn rescale(&mut self, scale: f64) {
        self.output
            .change_current_state(None, None, Some(Scale::Fractional(scale)), None);
        let prefer_scale = |_: &WlSurface, states: &SurfaceData| {
            with_fractional_scale(states, |fractional| fractional.set_preferred_scale(scale))
        };
        let mut layers = layer_map_for_output(&self.output);
        layers.arrange();
        for layer in layers.layers() {
            layer.with_surfaces(prefer_scale);
        }
        drop(layers);
        let unmapped = self.minimized.iter().map(|minimized| &minimized.window);
        let unmapped = unmapped.chain(self.hidden.iter().map(|hidden| &hidden.window));
        let unmapped = unmapped.chain(self.hidden_panels.iter().map(|(window, ..)| window));
        for window in self
            .desktops
            .iter()
            .flat_map(Space::elements)
            .chain(unmapped)
        {
            window.with_surfaces(prefer_scale);
        }
        self.fit_to_work_area();
        self.rearrange_expansion();
        self.needs_redraw = true;
    }

    pub fn restyle(&mut self) {
        let appearance = malaysia_config::appearance();
        REDUCED_MOTION.store(appearance.reduced_motion, Ordering::Relaxed);
        let effects = match &mut self.backend {
            Backend::Drm(drm) => &mut drm.effects,
            Backend::Winit(winit) => &mut winit.effects,
        };
        effects.restyle(&appearance);
        self.needs_redraw = true;
    }
}
