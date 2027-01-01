use std::cell::Cell;
use std::fs::File;
use std::os::fd::OwnedFd;
use std::sync::atomic::Ordering;
use std::time::Duration;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::input::InputTime;
use smithay::backend::renderer::ImportDma;
use smithay::backend::renderer::utils::on_commit_buffer_handler;
use smithay::desktop::space::SpaceElement;
use smithay::desktop::{
    PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab, PopupUngrabStrategy,
    find_popup_root_surface, get_popup_toplevel_coords, layer_map_for_output,
};
use smithay::input::dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source};
use smithay::input::pointer::{ClickGrab, CursorImageStatus, Focus, GrabStartData};
use smithay::input::tablet::TabletSeatHandler;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::calloop::Interest;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge;
use smithay::reexports::wayland_server::protocol::{
    wl_buffer::WlBuffer, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
};
use smithay::reexports::wayland_server::{Client, Resource};
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Serial};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    BufferAssignment, CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
    add_blocker, add_pre_commit_hook, get_parent, get_role, is_sync_subsurface, with_states,
};
use smithay::wayland::dmabuf::{
    DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier, get_dmabuf,
};
use smithay::wayland::drm_syncobj::{DrmSyncobjCachedState, DrmSyncobjHandler, DrmSyncobjState};
use smithay::wayland::fractional_scale::{FractionalScaleHandler, with_fractional_scale};
use smithay::wayland::input_method::{InputMethodHandler, PopupSurface as ImePopupSurface};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
};
use smithay::wayland::selection::{SelectionHandler, SelectionTarget};
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer};
use smithay::wayland::shell::xdg::dialog::{ToplevelDialogHint, XdgDialogHandler};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XDG_POPUP_ROLE, XdgShellHandler, XdgShellState,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::text_input::TextInputActivation;
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};
use smithay::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};

use crate::displays::output_geometry;
use crate::effects::{DESTROYED_POPUP_FADE, app_id, with_text};
use crate::layers::bar_bottom;
use crate::protocols::{sibling, window_style};
use crate::screenshot::{CopiedPng, PNG, send_png};
use crate::shell_call::ASK_ATTENTION;
use crate::spring::REDUCED_MOTION;
use crate::state::{ClientState, DndIcon, State};
use crate::windows::frame::Window;
use crate::windows::hide::name_unnamed;
use crate::windows::minimize::Minimized;
use crate::windows::mosaic::arranged;
use crate::windows::sheet::{
    attached, main_window, mark_shell_owned, modal_child, sheet_root, system_window,
    under_foreign_sheet,
};
use crate::windows::window_grab::{Drag, WindowGrab};
use crate::workspaces::desktops::send_changed_state;
use crate::workspaces::expansion::of_app;
use crate::workspaces::full_screen::is_full_screen;

const ACTIVATION_TOKEN_LIFETIME: Duration = Duration::from_secs(10);

struct Mapped;

struct Listed(Cell<bool>);

struct HeldFocus;

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientState>().unwrap().compositor_state
    }

    fn destroyed(&mut self, surface: &WlSurface) {
        self.hold_greetings(surface);
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        add_pre_commit_hook::<Self, _>(surface, |state, _, surface| {
            state.hold_until_its_time(surface);
            let unmapping = with_states(surface, |states| {
                matches!(
                    states
                        .cached_state
                        .get::<SurfaceAttributes>()
                        .pending()
                        .buffer,
                    Some(BufferAssignment::Removed)
                )
            });
            if unmapping {
                state.capture_closing(surface);
            }
            let (dmabuf, acquire_point) = with_states(surface, |states| {
                let dmabuf = match states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .buffer
                    .as_ref()
                {
                    Some(BufferAssignment::NewBuffer(buffer)) => get_dmabuf(buffer).cloned().ok(),
                    _ => None,
                };
                let mut syncobj = states.cached_state.get::<DrmSyncobjCachedState>();
                (dmabuf, syncobj.pending().acquire_point.clone())
            });
            let (Some(dmabuf), Some(client)) = (dmabuf, surface.client()) else {
                return;
            };
            if let Some(Ok((blocker, ready))) = acquire_point.map(|point| point.generate_blocker())
            {
                let waited = state.loop_handle.insert_source(ready, move |_, _, state| {
                    let display = state.display_handle.clone();
                    state
                        .client_compositor_state(&client)
                        .blocker_cleared(state, &display);
                    Ok(())
                });
                if waited.is_ok() {
                    add_blocker(surface, blocker);
                }
                return;
            }
            let Ok((blocker, ready)) = dmabuf.generate_blocker(Interest::READ) else {
                return;
            };
            let waited = state.loop_handle.insert_source(ready, move |_, _, state| {
                let display = state.display_handle.clone();
                state
                    .client_compositor_state(&client)
                    .blocker_cleared(state, &display);
                Ok(())
            });
            if waited.is_ok() {
                add_blocker(surface, blocker);
            }
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.hold_until_shown(surface);
        self.needs_redraw = true;
        if let Some(icon) = self
            .dnd_icon
            .as_mut()
            .filter(|icon| icon.surface == *surface)
        {
            icon.offset += with_states(surface, |states| {
                states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take()
                    .unwrap_or_default()
            });
        }
        self.popups.commit(surface);
        self.popovers_unsettled |= get_role(surface) == Some(XDG_POPUP_ROLE);
        if is_sync_subsurface(surface) {
            return;
        }
        self.own_bar_drawn(surface);
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if self.theme_fade.is_some()
            && self.drawn(&root)
            && let Some(fade) = &mut self.theme_fade
        {
            fade.drawn(&root);
        }
        if let Some(window) = self.window_for_surface(&root).cloned() {
            window.on_commit();
            let listed = !window.geometry().size.is_empty() && !attached(&window);
            self.toplevels_changed |= window
                .user_data()
                .get_or_insert(|| Listed(Cell::new(false)))
                .0
                .replace(listed)
                != listed;
            self.reconcile_full_screen(&window);
            self.place_new_window(&window);
            let toplevel = window.toplevel().unwrap();
            if !toplevel.is_initial_configure_sent() {
                self.size_tab_ahead(&window);
                toplevel.send_configure();
            } else if !window.geometry().size.is_empty()
                && window.user_data().insert_if_missing(|| Mapped)
                && !self.expansion.open
                && (self.popup_return_focus.is_some()
                    || !self.seat.get_keyboard().unwrap().is_grabbed())
            {
                self.focus_window(&window, SERIAL_COUNTER.next_serial());
            }
            self.anchor_resized(&window);
            self.finish_move_resize(&window);
            self.redraw_card(&window);
            self.arrange_expansion();
        } else if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface)
            && !popup.is_initial_configure_sent()
            && let Err(error) = popup.send_configure()
        {
            tracing::warn!(%error, "popup configure failed");
        } else {
            self.commit_layer(&root);
        }
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf_state
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        match self.backend.renderer().import_dmabuf(&dmabuf, None) {
            Ok(_) => {
                let _ = notifier.successful::<State>();
            }
            Err(_) => notifier.failed(),
        }
    }
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let bounds = self
            .work_area_of(&self.active_output())
            .map(|area| area.size);
        surface.with_pending_state(|state| state.bounds = bounds);
        name_unnamed(&surface);
        let shell_owned = surface
            .wl_surface()
            .client()
            .is_some_and(|client| sibling::runs_sibling(&client, "malaysia-shell"));
        let window = Window::new(surface);
        if shell_owned {
            mark_shell_owned(&window);
        }
        let entry = self.current_on(&self.active_output());
        self.desktops[entry].map_element(window.clone(), (0, 0), false);
        self.by_surface
            .insert(window.toplevel().unwrap().wl_surface().clone(), window);
    }

    fn parent_changed(&mut self, _surface: ToplevelSurface) {
        self.send_menu();
    }

    fn title_changed(&mut self, _surface: ToplevelSurface) {
        self.needs_redraw = true;
        self.toplevels_changed = true;
    }

    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        name_unnamed(&surface);
        self.toplevels_changed = true;
        self.mosaic.reread_apps();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.toplevels_changed = true;
        self.capture_closing(surface.wl_surface());
        self.stop_captures_of_window(surface.wl_surface());
        self.by_surface.remove(surface.wl_surface());
        self.hidden.retain(|hidden| {
            hidden.window.toplevel().unwrap().wl_surface() != surface.wl_surface()
        });
        self.needs_redraw = true;
        self.forget_full_screen(&surface);
        self.forget_expansion_app(&surface);
        self.arrange_expansion();
        if self.global_menu.toplevel.as_ref() == Some(surface.wl_surface()) {
            self.global_menu.toplevel = self
                .top_window()
                .map(|window| window.toplevel().unwrap().wl_surface().clone());
            self.send_menu();
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard
            .current_focus()
            .is_none_or(|focus| focus.alive() && self.root_surface(&focus) != *surface.wl_surface())
        {
            return;
        }
        keyboard.unset_grab(self);
        let serial = SERIAL_COUNTER.next_serial();
        let parent = surface
            .parent()
            .and_then(|parent| self.window_for_surface(&parent).cloned());
        match parent {
            Some(parent) => self.focus_window(&parent, serial),
            None => self.focus_top_window(serial),
        }
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, _output: Option<WlOutput>) {
        self.app_requests_full_screen(&surface);
    }

    fn minimize_request(&mut self, surface: ToplevelSurface) {
        if let Some(window) = self.window_for_surface(surface.wl_surface()).cloned() {
            self.minimize(&window);
        }
    }

    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.app_leaves_full_screen(&surface);
    }

    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.zoom_or_full_screen(&surface, true);
    }

    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.zoom_or_full_screen(&surface, false);
    }

    fn move_request(&mut self, surface: ToplevelSurface, _seat: WlSeat, serial: Serial) {
        if let Some((start_data, window, _)) = self.grab_start(&surface, serial) {
            let Some(desktop) = self.shown_desktop_of(&window) else {
                return;
            };
            let window = sheet_root(desktop, &window).clone();
            let Some(initial_location) = desktop
                .element_location(&window)
                .filter(|_| !is_full_screen(&window))
            else {
                return;
            };
            let grab = WindowGrab {
                start_data,
                drag: Drag::moving(&window, initial_location),
                window,
            };
            let pointer = self.seat.get_pointer().unwrap();
            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _seat: WlSeat,
        serial: Serial,
        edges: ResizeEdge,
    ) {
        if let Some((start_data, window, _)) = self.grab_start(&surface, serial)
            && !arranged(&window)
            && let Some(drag) = Drag::resize(&window, edges)
        {
            let grab = WindowGrab {
                start_data,
                window,
                drag,
            };
            let pointer = self.seat.get_pointer().unwrap();
            pointer.set_grab(self, grab, serial, Focus::Clear);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _positioner: PositionerState) {
        self.unconstrain_popup(&surface);
        if let Err(error) = self.popups.track_popup(PopupKind::Xdg(surface)) {
            tracing::warn!(%error, "popup tracking failed");
        }
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        let popup = PopupKind::Xdg(surface.clone());
        let popup_root = find_popup_root_surface(&popup).ok();
        if !REDUCED_MOTION.load(Ordering::Relaxed)
            && let Some(root) = &popup_root
        {
            let scale = self.output.current_scale().fractional_scale();
            let (renderer, effects) = self.backend.renderer_and_effects();
            if effects.keep_destroyed_popup(renderer, root, &popup, scale) {
                self.popups_fading_until = self.start_time.elapsed() + DESTROYED_POPUP_FADE;
            }
        }
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus().as_ref() == Some(surface.wl_surface())
            && let Some(parent) = surface.get_parent_surface()
        {
            self.focus_keys(Some(parent), SERIAL_COUNTER.next_serial());
        }
        self.popups.cleanup();
        if let Some((root, _)) = &self.popup_return_focus
            && (!root.alive() || PopupManager::popups_for_surface(root).next().is_none())
        {
            let (_, previous) = self.popup_return_focus.take().unwrap();
            keyboard.unset_grab(self);
            self.focus_keys(
                previous.filter(IsAlive::alive),
                SERIAL_COUNTER.next_serial(),
            );
        }
        let pointer = self.seat.get_pointer().unwrap();
        if pointer.with_grab(|_, grab| grab.is::<PopupPointerGrab<State>>()) == Some(true) {
            self.move_pointer(pointer.current_location(), InputTime::now());
        } else {
            self.refocus_pointer();
        }
        let menu_closed_on_bar = keyboard
            .current_focus()
            .filter(|focus| popup_root.as_ref().is_none_or(|root| root == focus))
            .and_then(|focus| self.shell_layer(&focus))
            .is_some_and(|layer| {
                layer.layer() != Layer::Bottom
                    && match layer.cached_state().keyboard_interactivity {
                        KeyboardInteractivity::Exclusive => false,
                        KeyboardInteractivity::None => true,
                        KeyboardInteractivity::OnDemand => {
                            PopupManager::popups_for_surface(layer.wl_surface())
                                .next()
                                .is_none()
                        }
                    }
            });
        if menu_closed_on_bar {
            let serial = SERIAL_COUNTER.next_serial();
            if self
                .global_menu
                .toplevel
                .as_ref()
                .is_some_and(|toplevel| self.window_for_surface(toplevel).is_some())
            {
                self.focus_top_window(serial);
            } else {
                self.clear_focus(serial);
            }
        }
        self.track_bar(pointer.current_location());
        let covered = keyboard
            .current_focus()
            .and_then(|focus| self.window_for_surface(&focus).cloned())
            .filter(|window| {
                self.shown_desktop_of(window)
                    .is_some_and(|desktop| modal_child(desktop, window).is_some())
            });
        if let Some(window) = covered {
            self.focus_window(&window, SERIAL_COUNTER.next_serial());
        }
        self.needs_redraw = true;
    }

    fn grab(&mut self, surface: PopupSurface, _seat: WlSeat, serial: Serial) {
        let keyboard = self.seat.get_keyboard().unwrap();
        let pointer = self.seat.get_pointer().unwrap();
        let focused_root = keyboard
            .current_focus()
            .map(|focus| self.root_surface(&focus));
        let pressed_client = self
            .pointer_press
            .as_ref()
            .filter(|(press, ..)| *press == serial)
            .and_then(|(_, focus, _)| focus.client());
        let kind = PopupKind::Xdg(surface.clone());
        let Some(root) = find_popup_root_surface(&kind).ok().filter(|root| {
            self.window_for_surface(root).is_some()
                && (focused_root.as_ref() == Some(root)
                    || pressed_client.is_some() && pressed_client == root.client())
                || self.shell_layer(root).is_some()
        }) else {
            surface.send_popup_done();
            return;
        };
        let keyboardless_layer = self
            .shell_layer(&root)
            .is_some_and(|layer| !layer.can_receive_keyboard_focus());
        let return_focus = (focused_root.as_ref() != Some(&root))
            .then(|| (root.clone(), keyboard.current_focus()));
        let Ok(mut grab) = self.popups.grab_popup(root, kind, &self.seat, serial) else {
            return;
        };
        let previous_serial = grab.previous_serial().unwrap_or(serial);
        if keyboard.is_grabbed()
            && !(keyboard.has_grab(serial) || keyboard.has_grab(previous_serial))
            || pointer.is_grabbed()
                && !(pointer.has_grab(serial) || pointer.has_grab(previous_serial))
        {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        if !keyboardless_layer {
            if self.popup_return_focus.is_none() {
                self.popup_return_focus = return_focus;
            }
            self.focus_keys(grab.current_grab(), serial);
            keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }
}

impl State {
    pub fn root_surface(&self, surface: &WlSurface) -> WlSurface {
        self.popups
            .find_popup(surface)
            .and_then(|popup| find_popup_root_surface(&popup).ok())
            .unwrap_or_else(|| surface.clone())
    }

    fn grab_start(
        &self,
        surface: &ToplevelSurface,
        serial: Serial,
    ) -> Option<(GrabStartData<State>, Window, Point<i32, Logical>)> {
        let start_data =
            self.seat
                .get_pointer()
                .unwrap()
                .with_grab(|grab_serial, grab| {
                    (grab_serial == serial && grab.is::<ClickGrab<State>>())
                        .then(|| grab.start_data().clone())
                })
                .flatten()
                .filter(|start_data| {
                    start_data.focus.as_ref().is_some_and(|(focus, _)| {
                        focus.id().same_client_as(&surface.wl_surface().id())
                    })
                })?;
        let window = self
            .window_for_surface(surface.wl_surface())
            .filter(|window| !is_full_screen(window))?
            .clone();
        let location = self.shown_desktop_of(&window)?.element_location(&window)?;
        Some((start_data, window, location))
    }

    pub fn keeps_app_menu(&self, focused: &WlSurface) -> bool {
        let window = self.window_for_surface(focused);
        if window.is_some_and(system_window) {
            return true;
        }
        let orphan = window.is_some_and(|window| {
            attached(window) && window.toplevel().unwrap().parent().is_none()
        });
        orphan
            && self
                .global_menu
                .toplevel
                .as_ref()
                .is_some_and(|shown| shown.alive() && shown.id().same_client_as(&focused.id()))
    }

    pub fn show_menu_of(&mut self, focused: Option<&WlSurface>) {
        match focused {
            None => self.global_menu.toplevel = None,
            Some(surface) if self.keeps_app_menu(surface) => return,
            Some(surface)
                if self.window_for_surface(surface).is_some() || self.is_desktop_layer(surface) =>
            {
                let entry = self
                    .window_for_surface(surface)
                    .and_then(|window| self.entry_holding(window))
                    .unwrap_or_else(|| self.pointed_current());
                let desktop = &self.desktops[entry];
                let shown = match window_style::panel(surface) {
                    Some(_) => main_window(desktop),
                    None => (self.window_for_surface(surface))
                        .map(|window| sheet_root(desktop, window))
                        .filter(|root| under_foreign_sheet(desktop, root)),
                };
                let shown = shown.map_or(surface, |main| main.toplevel().unwrap().wl_surface());
                self.global_menu.toplevel = Some(shown.clone())
            }
            Some(_) => return,
        }
        self.send_menu();
    }

    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<&Window> {
        self.by_surface.get(surface)
    }

    pub fn unconstrain_popup(&self, popup: &PopupSurface) {
        let kind = PopupKind::Xdg(popup.clone());
        let Some((mut target, root_origin)) = self.popup_bounds(&kind) else {
            return;
        };
        target.loc -= get_popup_toplevel_coords(&kind) + root_origin;
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(target);
        });
    }

    fn popup_bounds(
        &self,
        kind: &PopupKind,
    ) -> Option<(Rectangle<i32, Logical>, Point<i32, Logical>)> {
        let root = find_popup_root_surface(kind).ok()?;
        if let Some(window) = self.window_for_surface(&root) {
            let window_geometry = self
                .desktops
                .iter()
                .find_map(|desktop| desktop.element_geometry(window))?;
            let output = self.window_output(window);
            let bounds = match is_full_screen(window) {
                true => output_geometry(&output),
                false => self.work_area_of(&output)?,
            };
            return Some((
                bounds,
                window_geometry.loc + Point::from((0, window.bar_above())),
            ));
        }
        let layer = self.shell_layer(&root)?;
        let screen = self.layer_output(&root)?;
        let mut output = output_geometry(&screen);
        let layers = layer_map_for_output(&screen);
        let origin = output.loc + layers.layer_geometry(&layer)?.loc;
        let bar = bar_bottom(&layers);
        output.loc.y += bar;
        output.size.h -= bar + design::MENUBAR_POPUP_MARGIN;
        Some((output, origin))
    }
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<State> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        self.interrupt_typing();
        let client = focused.and_then(|surface| self.display_handle.get_client(surface.id()).ok());
        set_data_device_focus(&self.display_handle, seat, client.clone());
        set_primary_focus(&self.display_handle, seat, client);
        self.show_menu_of(focused);
    }

    fn cursor_image(&mut self, _seat: &Seat<Self>, image: CursorImageStatus) {
        self.cursor_status = image;
        self.needs_redraw = true;
    }
}

impl TabletSeatHandler for State {
    type ToolFocus = WlSurface;
}

impl SelectionHandler for State {
    type SelectionUserData = CopiedPng;

    fn send_selection(
        &mut self,
        _target: SelectionTarget,
        mime_type: String,
        fd: OwnedFd,
        _seat: Seat<Self>,
        copied: &CopiedPng,
    ) {
        if mime_type == PNG {
            send_png(copied.clone(), File::from(fd));
        }
    }
}

impl DrmSyncobjHandler for State {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.syncobj_state.as_mut()
    }
}

impl PrimarySelectionHandler for State {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.primary_selection_state
    }
}

impl TextInputActivation for State {}

impl InputMethodHandler for State {
    fn new_popup(&mut self, surface: ImePopupSurface) {
        if let Err(error) = self.popups.track_popup(PopupKind::from(surface)) {
            tracing::warn!(%error, "input method popup not tracked");
        }
    }

    fn dismiss_popup(&mut self, surface: ImePopupSurface) {
        if let Some(parent) = surface.get_parent().map(|parent| parent.surface.clone()) {
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::from(surface));
        }
    }

    fn popup_repositioned(&mut self, _surface: ImePopupSurface) {}

    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.window_for_surface(parent)
            .map(SpaceElement::geometry)
            .unwrap_or_default()
    }
}

impl DataDeviceHandler for State {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.data_device_state
    }
}

impl WaylandDndGrabHandler for State {
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        _type: GrabType,
    ) {
        let pointer = seat.get_pointer().unwrap();
        let Some(start_data) = pointer
            .with_grab(|_, grab| {
                grab.is::<ClickGrab<State>>()
                    .then(|| grab.start_data().clone())
            })
            .flatten()
        else {
            source.cancel();
            return;
        };
        self.dnd_icon = icon.map(|surface| DndIcon {
            surface,
            offset: (0, 0).into(),
        });
        let grab = DnDGrab::new_pointer(&self.display_handle, start_data, source, seat);
        pointer.set_grab(self, grab, serial, Focus::Keep);
    }
}

impl DndGrabHandler for State {
    fn dropped(
        &mut self,
        _target: Option<DndTarget<'_, Self>>,
        _validated: bool,
        _seat: Seat<Self>,
        _location: Point<f64, Logical>,
    ) {
        self.dnd_icon = None;
        self.needs_redraw = true;
    }

    fn cancelled(&mut self, _seat: Seat<Self>, _location: Point<f64, Logical>) {
        self.dnd_icon = None;
        self.needs_redraw = true;
    }
}

impl XdgDialogHandler for State {
    fn dialog_hint_changed(&mut self, toplevel: ToplevelSurface, _hint: ToplevelDialogHint) {
        let holds_focus = self
            .seat
            .get_keyboard()
            .unwrap()
            .current_focus()
            .is_some_and(|focus| focus == *toplevel.wl_surface());
        let window = self
            .window_for_surface(toplevel.wl_surface())
            .filter(|window| self.shows(window))
            .cloned();
        if let Some(window) = window.filter(|_| holds_focus) {
            self.focus_window(&window, SERIAL_COUNTER.next_serial());
        }
        self.needs_redraw = true;
    }
}

impl OutputHandler for State {}

impl FractionalScaleHandler for State {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let layer_output = self.layer_output(&self.root_surface(&surface));
        let output = layer_output.as_ref().unwrap_or(&self.output);
        let scale = output.current_scale().fractional_scale();
        with_states(&surface, |states| {
            with_fractional_scale(states, |fractional| fractional.set_preferred_scale(scale))
        });
    }
}

impl XdgActivationHandler for State {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.xdg_activation_state
    }

    fn token_created(&mut self, _token: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        self.xdg_activation_state
            .retain_tokens(|_, token| token.timestamp.elapsed() < ACTIVATION_TOKEN_LIFETIME);
        if self.token_holds_focus(&data) || self.token_is_from_pressed_client(&data) {
            data.user_data.insert_if_missing(|| HeldFocus);
        }
        true
    }

    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        self.xdg_activation_state.remove_token(&token);
        let Some(window) = self
            .window_for_surface(&surface)
            .or_else(|| {
                self.minimized
                    .iter()
                    .flat_map(Minimized::windows)
                    .chain(self.hidden.iter().map(|hidden| &hidden.window))
                    .find(|window| window.toplevel().unwrap().wl_surface() == &surface)
            })
            .cloned()
        else {
            return;
        };
        if data.user_data.get::<HeldFocus>().is_none()
            || data.timestamp.elapsed() >= ACTIVATION_TOKEN_LIFETIME
            || self.pressed_since(&data)
            || self.exclusive_surface().is_some()
        {
            self.ask_attention(window);
            return;
        }
        if !window
            .panel()
            .is_some_and(|panel| panel.contains(window_style::Panel::KeyOnlyIfNeeded))
        {
            self.activate_toplevel(&window);
        } else if !self.expansion.open && self.shows(&window) {
            window.set_activated(true);
            send_changed_state(&window);
            self.focus_keys(Some(surface), SERIAL_COUNTER.next_serial());
            self.needs_redraw = true;
        }
    }
}

impl XdgForeignHandler for State {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.xdg_foreign_state
    }
}

impl State {
    fn ask_attention(&mut self, window: Window) {
        let active = self.active_window();
        if window.user_data().get::<Mapped>().is_none()
            || active
                .iter()
                .chain(&self.asking_attention)
                .any(|known| of_app(&window, Some(known)))
        {
            return;
        }
        if let Some(id) = with_text(
            window.toplevel().unwrap().wl_surface(),
            app_id,
            str::to_owned,
        ) {
            let _ = self.shell_calls.send((&ASK_ATTENTION, Some(id)));
            self.asking_attention.push(window);
        }
    }

    fn token_holds_focus(&self, data: &XdgActivationTokenData) -> bool {
        let keyboard = self.seat.get_keyboard().unwrap();
        let (Some((serial, seat)), Some(surface), Some(focus), Some(last_enter)) = (
            &data.serial,
            &data.surface,
            keyboard.current_focus(),
            keyboard.last_enter(),
        ) else {
            return false;
        };
        Seat::from_resource(seat).as_ref() == Some(&self.seat)
            && serial.is_no_older_than(&last_enter)
            && surface.client() == focus.client()
    }

    fn token_is_from_pressed_client(&self, data: &XdgActivationTokenData) -> bool {
        self.pointer_press
            .as_ref()
            .zip(data.serial.as_ref())
            .is_some_and(|((press, surface, at), (serial, seat))| {
                serial == press
                    && at.elapsed() < ACTIVATION_TOKEN_LIFETIME
                    && Seat::from_resource(seat).as_ref() == Some(&self.seat)
                    && surface
                        .client()
                        .is_some_and(|client| data.client_id == Some(client.id()))
            })
    }

    fn pressed_since(&self, data: &XdgActivationTokenData) -> bool {
        data.serial
            .as_ref()
            .zip(self.pointer_press.as_ref())
            .is_some_and(|((token, _), (press, ..))| !token.is_no_older_than(press))
    }
}
