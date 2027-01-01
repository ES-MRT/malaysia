use std::any::TypeId;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use config::{Action, Privacy};
use futures_channel::oneshot;
use smithay::backend::input::{
    AbsolutePositionEvent, ButtonState, Event, InputBackend, InputEvent, InputTime, KeyState,
    KeyboardKeyEvent, PointerButtonEvent,
};
use smithay::backend::libei::{EiInput, EiInputEvent, EiRegion, SpecialEvent};
use smithay::input::keyboard::{KeyboardSource, Keycode, Keysym};
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::channel::Sender;
use smithay::reexports::reis::eis;
use smithay::reexports::reis::request::KeyboardKey;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::wayland::text_input::TextInputSeat;
use tools::SETTINGS_APP;
use zbus::fdo;
use zbus::message::Header;
use zbus::zvariant::OwnedFd;

use crate::displays::output_geometry;
use crate::input::KeyAction;
use crate::mouse_buttons::mouse_button_of;
use crate::state::State;
use crate::windows::sheet::asks_the_person;

const NAME: &str = "org.malaysia.AgentInput";
const PATH: &str = "/org/malaysia/AgentInput";
pub const AGENT_KEYS: KeyboardSource = KeyboardSource::Auxiliary(0);
const ESCAPE: Keycode = Keycode::new(9);
const SECOND_ESCAPE: Duration = Duration::from_millis(design::CURSOR_AGENT_RELEASE_MS);
const KEPT_OUT: Duration = Duration::from_secs(5);

static CONTROLLED: AtomicBool = AtomicBool::new(false);

pub enum Request {
    Connect(UnixStream, String, oneshot::Sender<bool>),
    Release,
}

#[derive(Default)]
pub struct Agent {
    pub bus: Option<zbus::blocking::Connection>,
    links: Vec<Link>,
    held_keys: Vec<(u64, Keycode)>,
    held_buttons: Vec<(u64, u32)>,
    next_link: u64,
    pub at: Option<Point<f64, Logical>>,
    escaped_at: Option<Duration>,
    taken_back_at: Option<Duration>,
}

impl Agent {
    pub fn controls(&self) -> bool {
        self.links.iter().any(|link| link.connected)
    }

    pub fn may_not_run(&self, action: &KeyAction) -> bool {
        !self.held_keys.is_empty()
            && matches!(
                action,
                KeyAction::Quit | KeyAction::Shortcut(Action::LogOutNow, _)
            )
    }
}

struct Link {
    id: u64,
    token: RegistrationToken,
    client: String,
    connected: bool,
}

struct AgentInput {
    requests: Sender<Request>,
}

#[zbus::interface(name = "org.malaysia.AgentInput1")]
impl AgentInput {
    #[zbus(name = "ConnectToEIS")]
    async fn connect_to_eis(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<OwnedFd> {
        let client = caller(bus, &header).await.ok_or_else(|| {
            fdo::Error::AccessDenied(
                "only Malaysia's own programs may control the pointer and keyboard".to_owned(),
            )
        })?;
        if !allowed(&Privacy::load(), &client) {
            return Err(fdo::Error::AccessDenied(format!(
                "{client} may not control the pointer and keyboard: turn it on in Settings › Assistant"
            )));
        }
        let (ours, theirs) =
            UnixStream::pair().map_err(|error| fdo::Error::IOError(error.to_string()))?;
        let (admitted, answered) = oneshot::channel();
        self.requests
            .send(Request::Connect(ours, client, admitted))
            .map_err(|error| fdo::Error::Failed(error.to_string()))?;
        if answered.await != Ok(true) {
            return Err(fdo::Error::AccessDenied(
                "the person took the pointer and keyboard back: ask them before acting again"
                    .to_owned(),
            ));
        }
        Ok(std::os::fd::OwnedFd::from(theirs).into())
    }

    fn release(&self) {
        let _ = self.requests.send(Request::Release);
    }

    #[zbus(property)]
    fn controlled(&self) -> bool {
        CONTROLLED.load(Ordering::Relaxed)
    }
}

pub async fn caller(bus: &zbus::Connection, header: &Header<'_>) -> Option<String> {
    let sender = header.sender()?.to_owned();
    let pid = fdo::DBusProxy::new(bus)
        .await
        .ok()?
        .get_connection_unix_process_id(sender.into())
        .await
        .ok()?;
    tools::own_program(pid)
}

fn note_held<T: PartialEq>(held: &mut Vec<T>, input: T, pressed: bool) {
    held.retain(|kept| *kept != input);
    if pressed {
        held.push(input);
    }
}

fn released<T>(held: &mut Vec<(u64, T)>, left: impl Fn(u64) -> bool) -> Vec<T> {
    held.extract_if(.., |(agent, _)| left(*agent))
        .map(|(_, input)| input)
        .collect()
}

fn kept_out(taken_back_at: Option<Duration>, now: Duration) -> bool {
    taken_back_at.is_some_and(|at| now - at < KEPT_OUT)
}

fn allowed(privacy: &Privacy, client: &str) -> bool {
    privacy.agent_control && privacy.input_control_apps.iter().any(|app| app == client)
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, AgentInput { requests })?
        .build()
}

impl State {
    pub fn serve_agent(&mut self, request: Request) {
        match request {
            Request::Connect(stream, client, admitted) => {
                let admit = !kept_out(self.agent.taken_back_at, self.start_time.elapsed());
                let _ = admitted.send(admit);
                if admit {
                    self.link_agent(stream, client);
                }
            }
            Request::Release => self.release_agent(),
        }
    }

    fn link_agent(&mut self, stream: UnixStream, client: String) {
        let context = match eis::Context::new(stream) {
            Ok(context) => context,
            Err(error) => return tracing::warn!(%error, "an agent's input was not accepted"),
        };
        let id = self.agent.next_link;
        self.agent.next_link += 1;
        let regions: Vec<EiRegion> = self
            .frames
            .iter()
            .map(|frames| EiRegion {
                rect: output_geometry(&frames.output),
                scale: frames.output.current_scale().fractional_scale() as f32,
                mapping_id: Some(frames.output.name()),
            })
            .collect();
        let inserted = self.loop_handle.insert_source(
            EiInput::new(context),
            move |event, connection, state| match event {
                EiInputEvent::Connected => {
                    let seat = connection.add_seat("agent");
                    seat.add_pointer_absolute("agent absolute pointer", &regions);
                    seat.add_text("agent text");
                    state.connect_agent(id);
                }
                EiInputEvent::Disconnected => state.unlink_agent(id),
                EiInputEvent::Event(event) => state.agent_input(id, event),
            },
        );
        match inserted {
            Ok(token) => self.agent.links.push(Link {
                id,
                token,
                client,
                connected: false,
            }),
            Err(error) => tracing::warn!(%error, "an agent's input was not followed"),
        }
    }

    fn connect_agent(&mut self, id: u64) {
        if let Some(link) = self.agent.links.iter_mut().find(|link| link.id == id) {
            tracing::info!(link.client, "an agent controls the pointer and keyboard");
            link.connected = true;
            self.publish_control();
        }
    }

    fn unlink_agent(&mut self, id: u64) {
        self.agent.links.retain(|link| link.id != id);
        self.let_agent_go();
        self.publish_control();
    }

    fn let_agent_go(&mut self) {
        let time = InputTime::now();
        let links = &self.agent.links;
        let left = |id: u64| !links.iter().any(|link| link.id == id);
        let keys = released(&mut self.agent.held_keys, left);
        let buttons = released(&mut self.agent.held_buttons, left);
        for keycode in keys {
            self.press_key(AGENT_KEYS, keycode, KeyState::Released, time);
        }
        for code in buttons {
            self.press_button(mouse_button_of(code), code, ButtonState::Released, time);
        }
    }

    pub fn release_agent(&mut self) {
        self.drop_agents(|_| true);
    }

    pub fn forbid_agents(&mut self) {
        let privacy = Privacy::load();
        self.drop_agents(|link| !allowed(&privacy, &link.client));
    }

    fn drop_agents(&mut self, dropped: impl Fn(&Link) -> bool) {
        let (dropped, kept): (Vec<Link>, Vec<Link>) = std::mem::take(&mut self.agent.links)
            .into_iter()
            .partition(dropped);
        self.agent.links = kept;
        if !dropped.is_empty() {
            self.let_agent_go();
        }
        for link in dropped {
            self.loop_handle.remove(link.token);
        }
        self.publish_control();
    }

    fn publish_control(&mut self) {
        let controlled = self.agent.controls();
        if !controlled {
            self.agent.at = None;
        }
        self.needs_redraw = true;
        if CONTROLLED.swap(controlled, Ordering::Relaxed) == controlled {
            return;
        }
        let Some(bus) = &self.agent.bus else {
            return;
        };
        let Ok(input) = bus.object_server().interface::<_, AgentInput>(PATH) else {
            return;
        };
        if let Err(error) = zbus::block_on(input.get().controlled_changed(input.signal_emitter())) {
            tracing::warn!(%error, "the agent indicator was not told");
        }
    }

    fn agent_input(&mut self, agent: u64, event: InputEvent<EiInput>) {
        if self.person_must_answer() || self.aims_at_settings(&event) || self.swaps_a_menu(&event) {
            self.loop_handle.insert_idle(|state| state.release_agent());
            return;
        }
        match event {
            InputEvent::PointerMotionAbsolute { event } => {
                self.move_pointer((event.x(), event.y()).into(), event.time());
            }
            InputEvent::Special(SpecialEvent::TextUtf8(typed)) => {
                let text_input = self.seat.text_input();
                text_input.with_active_text_input(|input, _| {
                    input.commit_string(Some(typed.text.clone()));
                });
                text_input.done(false);
            }
            InputEvent::Special(SpecialEvent::TextKeysym(typed)) => {
                let keyboard = self.seat.get_keyboard().unwrap();
                let Some(keycode) = keyboard.keycode_for_keysym(Keysym::new(typed.keysym)) else {
                    return tracing::warn!(
                        keysym = typed.keysym,
                        "the agent pressed a key the keymap lacks"
                    );
                };
                let event = KeyboardKey {
                    device: typed.device,
                    time: typed.time,
                    key: keycode.raw() - 8,
                    state: typed.state,
                };
                let pressed = event.state() == KeyState::Pressed;
                note_held(&mut self.agent.held_keys, (agent, keycode), pressed);
                self.process_input_event(InputEvent::<EiInput>::Keyboard { event });
            }
            InputEvent::PointerButton { event } => {
                let pressed = event.state() == ButtonState::Pressed;
                let button = (agent, event.button_code());
                note_held(&mut self.agent.held_buttons, button, pressed);
                self.process_input_event(InputEvent::<EiInput>::PointerButton { event });
            }
            event => self.process_input_event(event),
        }
        self.agent.at = Some(self.seat.get_pointer().unwrap().current_location());
    }

    fn aimed(&self, event: &InputEvent<EiInput>) -> Option<WlSurface> {
        match event {
            InputEvent::PointerButton { .. } | InputEvent::PointerAxis { .. } => {
                self.seat.get_pointer().unwrap().current_focus()
            }
            InputEvent::Keyboard { .. } | InputEvent::Special(_) => {
                self.seat.get_keyboard().unwrap().current_focus()
            }
            _ => None,
        }
    }

    fn swaps_a_menu(&self, event: &InputEvent<EiInput>) -> bool {
        self.seat.get_keyboard().unwrap().modifier_state().alt
            && self.aimed(event).is_some_and(|surface| {
                let root = self.root_surface(&surface);
                root != surface && self.shell_layer(&root).is_some()
            })
    }

    fn aims_at_settings(&self, event: &InputEvent<EiInput>) -> bool {
        let client = self.aimed(event).and_then(|surface| surface.client());
        client.is_some()
            && self.by_surface.keys().any(|toplevel| {
                toplevel.client() == client
                    && with_states(toplevel, |states| {
                        states
                            .data_map
                            .get::<XdgToplevelSurfaceData>()
                            .and_then(|role| role.lock().ok())
                            .is_some_and(|role| role.app_id.as_deref() == Some(SETTINGS_APP))
                    })
            })
    }

    pub fn person_must_answer(&self) -> bool {
        self.lock.locked()
            || self
                .desktops
                .iter()
                .any(|desktop| desktop.elements().any(asks_the_person))
    }

    pub fn takes_control_back<I: InputBackend + 'static>(&mut self, event: &InputEvent<I>) -> bool {
        if TypeId::of::<I>() == TypeId::of::<EiInput>() {
            return false;
        }
        let now = self.start_time.elapsed();
        let taken = !self.agent.links.is_empty()
            && match event {
                InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } => true,
                InputEvent::Keyboard { event }
                    if event.key_code() == ESCAPE && event.state() == KeyState::Pressed =>
                {
                    let twice = self
                        .agent
                        .escaped_at
                        .is_some_and(|before| now - before < SECOND_ESCAPE);
                    self.agent.escaped_at = Some(now);
                    twice
                }
                _ => false,
            };
        if taken || kept_out(self.agent.taken_back_at, now) {
            self.agent.taken_back_at = Some(now);
        }
        taken
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_stays_out_for_a_while_after_the_person_takes_control_back_and_not_before() {
        let taken_back_at = Some(Duration::from_secs(60));
        assert!(!kept_out(None, Duration::from_secs(60)));
        assert!(kept_out(taken_back_at, Duration::from_secs(60)));
        assert!(kept_out(
            taken_back_at,
            Duration::from_secs(60) + KEPT_OUT - Duration::from_millis(1)
        ));
        assert!(!kept_out(taken_back_at, Duration::from_secs(60) + KEPT_OUT));
    }

    #[test]
    fn an_agent_that_leaves_lets_go_only_what_it_held() {
        let mut held = Vec::new();
        for (input, pressed) in [((1, "Shift"), true), ((2, "A"), true), ((2, "A"), false)] {
            note_held(&mut held, input, pressed);
        }
        note_held(&mut held, (2, "B"), true);
        assert_eq!(released(&mut held, |agent| agent == 2), ["B"]);
        assert_eq!(held, [(1, "Shift")]);
    }

    #[test]
    fn while_an_agent_holds_a_key_nothing_ends_the_session_without_asking() {
        let mut agent = Agent::default();
        let log_out_now = KeyAction::Shortcut(Action::LogOutNow, false);
        assert!(!agent.may_not_run(&KeyAction::Quit));
        assert!(!agent.may_not_run(&log_out_now));
        note_held(&mut agent.held_keys, (1, ESCAPE), true);
        assert!(agent.may_not_run(&KeyAction::Quit));
        assert!(agent.may_not_run(&log_out_now));
        assert!(!agent.may_not_run(&KeyAction::Shortcut(Action::LogOut, false)));
    }
}
