use std::sync::atomic::Ordering;

use config::{Accessibility, Change, Displays, Mouse, Trackpad};
use smithay::desktop::{Space, layer_map_for_output};
use smithay::output::{Output, Scale};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::Event;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::Transform;
use smithay::wayland::compositor::SurfaceData;
use smithay::wayland::fractional_scale::with_fractional_scale;

use crate::backend::scale::closest_scale;
use crate::displays::{identity, mirror_scale};
use crate::spring::REDUCED_MOTION;
use crate::state::{Backend, State};
use crate::windows::minimize::Minimized;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reader {
    Keyboard,
    Pointers,
    Dock,
    Agents,
    Idle,
    Displays,
    Accessibility,
    Game,
    Tiling,
    ScreenFrame,
    Expansion,
    MenuBar,
    StageManager,
}

fn readers(domain: &str) -> &'static [Reader] {
    match domain {
        "keyboard" => &[Reader::Keyboard],
        "mouse" | "trackpad" => &[Reader::Pointers],
        "dock" => &[Reader::Dock],
        "privacy" => &[Reader::Agents],
        "lock-screen" | "energy" => &[Reader::Idle],
        "displays" => &[Reader::Displays, Reader::Accessibility],
        "accessibility" | "appearance" => &[Reader::Accessibility],
        "game-mode" => &[Reader::Game],
        "tiling" | "other-desktops" => &[Reader::Tiling],
        "screen-frame" => &[Reader::ScreenFrame],
        "expansion" => &[Reader::Expansion],
        "menubar" => &[Reader::MenuBar],
        "stage-manager" => &[Reader::StageManager],
        _ => &[],
    }
}

pub fn watch(loop_handle: &LoopHandle<'static, State>) -> Result<(), Box<dyn std::error::Error>> {
    let mut dominant = ctappearance::preferences::appearance().dominant;
    loop_handle.insert_source(config::changes(), move |event, _, state| {
        let Event::Msg(change) = event else {
            return;
        };
        match change {
            Change::Appearance(appearance) => {
                let wallpaper_replaced = appearance.dominant != dominant;
                dominant = appearance.dominant;
                state.restyle(wallpaper_replaced);
                state.apply_accessibility();
                state.refresh_mouse_hardware();
            }
            Change::Keys { domain, .. } => {
                for reader in readers(&domain) {
                    state.reload(*reader);
                }
            }
        }
    })?;
    Ok(())
}

impl State {
    fn reload(&mut self, reader: Reader) {
        match reader {
            Reader::Keyboard => self.reload_keyboard(),
            Reader::Pointers => {
                self.mouse = Mouse::load();
                self.trackpad = Trackpad::load();
                if let Backend::Drm(drm) = &mut self.backend {
                    drm.configure_pointers(&self.mouse, &self.trackpad);
                }
                self.refresh_mouse_hardware();
            }
            Reader::Dock => {
                let separate = self.dock.separate_spaces;
                self.dock = config::Dock::load();
                if self.dock.separate_spaces != separate {
                    self.separate_spaces_changed();
                }
            }
            Reader::Agents => self.forbid_agents(),
            Reader::Idle => {
                self.idle.settings = config::LockScreen::load();
                self.idle.energy = config::Energy::load();
                self.watch_idle();
            }
            Reader::Displays => self.apply_displays(),
            Reader::Accessibility => self.apply_accessibility(),
            Reader::Game => self.reload_game(),
            Reader::Tiling => self.reload_tiling(),
            Reader::ScreenFrame => self.reload_screen_frame(),
            Reader::StageManager => self.reload_stage(),
            Reader::MenuBar => self.layouts_in_bar = config::MenuBar::load().tiling,
            Reader::Expansion => {
                self.expansion.strip.axis = config::Expansion::load().domains.into();
                self.restyle(false);
                self.rearrange_expansion();
            }
        }
    }

    fn apply_accessibility(&mut self) {
        let accessibility = Accessibility::load();
        self.shake.enabled = accessibility.shake_to_locate;
        self.shake.size = f64::from(accessibility.pointer_size);
        self.cursors.follow(&accessibility);
        self.choose_display_filter(&accessibility);
        self.zoom.follow(&accessibility, self.start_time.elapsed());
        self.assist_keys(&accessibility);
        self.follow_mouse_keys(&accessibility);
        self.needs_redraw = true;
    }

    pub fn apply_displays(&mut self) {
        if let Backend::Drm(drm) = &mut self.backend {
            drm.apply_signal();
            self.needs_redraw = true;
        }
        self.apply_refresh();
        self.apply_rotation();
        self.apply_scale();
        self.arrange_outputs();
        self.choose_color_profiles();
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

    fn apply_scale(&mut self) {
        for index in 0..self.frames.len() {
            let output = self.frames[index].output.clone();
            let scale = self.chosen_scale(&output);
            if scale != output.current_scale().fractional_scale() {
                tracing::info!(output = output.name(), scale, "scale chosen");
                self.rescale(&output, scale);
            }
        }
    }

    fn apply_rotation(&mut self) {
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
            self.fit_to_work_area();
            self.needs_redraw = true;
            return;
        }
        let unmapped = self.minimized.iter().flat_map(Minimized::windows);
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
        let appearance = config::appearance();
        REDUCED_MOTION.store(appearance.reduced_motion, Ordering::Relaxed);
        let windows_tinted = appearance.wallpaper_tinting.is_some();
        self.wallpaper_changed |= windows_tinted && !self.windows_tinted;
        self.windows_tinted = windows_tinted;
        self.button_layout = appearance.button_layout;
        let look = Some((appearance.scheme, appearance.accent));
        let looked = std::mem::replace(&mut self.look, look);
        let changed = wallpaper_replaced || looked.is_some() && looked != look;
        if changed && !appearance.reduced_motion {
            self.start_theme_fade(crate::theme_fade::DURATION);
        }
        let effects = match &mut self.backend {
            Backend::Drm(drm) => &mut drm.effects,
            Backend::Winit(winit) => &mut winit.effects,
        };
        effects.restyle(&appearance);
        if changed {
            self.forget_icons();
        }
        self.needs_redraw = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_key_reloads_only_what_reads_its_domain() {
        assert_eq!(readers("dock"), [Reader::Dock]);
        assert_eq!(readers("mouse"), readers("trackpad"));
        assert_eq!(
            readers("displays"),
            [Reader::Displays, Reader::Accessibility]
        );
        assert_eq!(readers("appearance"), [Reader::Accessibility]);
        assert_eq!(readers("tiling"), [Reader::Tiling]);
        assert_eq!(readers("screen-frame"), [Reader::ScreenFrame]);
        assert_eq!(readers("expansion"), [Reader::Expansion]);
        assert_eq!(readers("menubar"), [Reader::MenuBar]);
        assert!(readers("sound").is_empty());
        assert!(readers("wallpaper").is_empty());
    }
}
