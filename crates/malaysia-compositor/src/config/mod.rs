use std::os::fd::AsFd;
use std::sync::atomic::Ordering;

use malaysia_config::{Accessibility, Change, Displays, Keyboard, Watch};
use smithay::desktop::{Space, layer_map_for_output};
use smithay::output::{Output, Scale};
use smithay::reexports::calloop::{Interest, LoopHandle, Mode, PostAction, generic::Generic};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Transform;
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;

use crate::backend::scale::closest_scale;
use crate::displays::{identity, mirror_scale};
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
                    state.restyle(events.contains(&Change::Wallpaper));
                }
                if events
                    .iter()
                    .any(|event| matches!(event, Change::Defaults(_) | Change::Appearance))
                {
                    state.apply_accessibility();
                }
                if events
                    .iter()
                    .any(|event| matches!(event, Change::Defaults(_)))
                {
                    state.set_key_repeat();
                    state.minimize_effect = malaysia_config::Dock::load().minimize_effect;
                    state.idle.settings = malaysia_config::LockScreen::load();
                    state.watch_idle();
                    state.apply_refresh();
                    state.apply_rotation();
                    state.apply_scale();
                    state.arrange_outputs();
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
    fn apply_accessibility(&mut self) {
        let accessibility = Accessibility::load();
        self.shake.enabled = accessibility.shake_to_locate;
        self.shake.size = f64::from(accessibility.pointer_size);
        self.choose_display_filter(&accessibility);
        self.needs_redraw = true;
    }

    fn set_key_repeat(&self) {
        let keyboard = Keyboard::load();
        self.seat
            .get_keyboard()
            .unwrap()
            .change_repeat_info(keyboard.repeat_rate.into(), keyboard.repeat_delay.into());
    }

    fn apply_refresh(&mut self) {
        let Backend::Drm(drm) = &mut self.backend else {
            return;
        };
        let mut changed = Vec::new();
        for frames in &mut self.frames {
            if let Some(variable) = drm.apply_refresh(&frames.output) {
                frames.retune(variable);
                changed.push(frames.output.clone());
            }
        }
        if changed.is_empty() {
            return;
        }
        drm.publish_offers();
        for output in changed {
            let scale = self.chosen_scale(&output);
            self.rescale(&output, scale);
        }
        self.publish_places();
        self.needs_redraw = true;
    }

    pub fn apply_scale(&mut self) {
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            let scale = self.chosen_scale(&output);
            if scale != output.current_scale().fractional_scale() {
                tracing::info!(output = output.name(), scale, "scale chosen");
                self.rescale(&output, scale);
            }
        }
    }

    pub fn apply_rotation(&mut self) {
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            if self.rotate(&output) {
                self.rescale(&output, output.current_scale().fractional_scale());
            }
        }
    }

    pub fn rotate(&self, output: &Output) -> bool {
        let degrees = Displays::load().rotation_of(&identity(output), &output.name());
        let transform = match degrees {
            Some(90) => Transform::_90,
            Some(180) => Transform::_180,
            Some(270) => Transform::_270,
            _ => Transform::Normal,
        };
        let rotated =
            !output.current_transform().flipped() && output.current_transform() != transform;
        if rotated {
            output.change_current_state(None, Some(transform), None, None);
        }
        rotated
    }

    pub fn chosen_scale(&self, output: &Output) -> f64 {
        if let Some(source) = self.mirror_source(output) {
            return mirror_scale(output, source);
        }
        let wanted = Displays::load().scale_of(&identity(output), &output.name());
        match &self.backend {
            Backend::Drm(drm) => {
                drm.offer(output)
                    .map_or(output.current_scale().fractional_scale(), |offer| {
                        wanted.map_or(offer.automatic_scale, |wanted| {
                            closest_scale(&offer.scales, wanted)
                        })
                    })
            }
            Backend::Winit(winit) => wanted.unwrap_or(winit.host_scale),
        }
    }

    pub fn rescale(&mut self, output: &Output, scale: f64) {
        output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
        let prefer_scale = |_: &WlSurface, states: &SurfaceData| {
            with_fractional_scale(states, |fractional| fractional.set_preferred_scale(scale))
        };
        let mut layers = layer_map_for_output(output);
        layers.arrange();
        for layer in layers.layers() {
            layer.with_surfaces(prefer_scale);
        }
        drop(layers);
        self.arrange_outputs();
        if *output != self.output {
            self.needs_redraw = true;
            return;
        }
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

    pub fn restyle(&mut self, wallpaper_replaced: bool) {
        let appearance = malaysia_config::appearance();
        REDUCED_MOTION.store(appearance.reduced_motion, Ordering::Relaxed);
        let windows_tinted = appearance.wallpaper_tinting.is_some();
        self.wallpaper_changed |= windows_tinted && !self.windows_tinted;
        self.windows_tinted = windows_tinted;
        let look = Some((appearance.scheme, appearance.accent));
        let looked = std::mem::replace(&mut self.look, look);
        if wallpaper_replaced || looked.is_some() && looked != look {
            self.start_theme_fade();
        }
        let effects = match &mut self.backend {
            Backend::Drm(drm) => &mut drm.effects,
            Backend::Winit(winit) => &mut winit.effects,
        };
        effects.restyle(&appearance);
        self.needs_redraw = true;
    }
}
