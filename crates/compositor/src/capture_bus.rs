use std::path::Path;
use std::sync::Mutex;

use futures_channel::oneshot;
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Rectangle};
use zbus::fdo;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::agent::caller;
use crate::displays::output_geometry;
use crate::screenshot::{Destination, destination, new_recording};
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::mosaic::concealed;
use crate::windows::sheet::{frame_with_sheets, sheet_root};

const NAME: &str = "org.malaysia.Capture";
const PATH: &str = "/org/malaysia/Capture";
const INTERFACE: &str = "org.malaysia.Capture1";

type Frame = (u32, i32, i32, i32, i32);
type Listing = (String, (i32, i32), Vec<Frame>);

static CAPTURING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub enum Request {
    Screen {
        display: String,
        copy: bool,
    },
    Area {
        display: String,
        area: Rectangle<f64, Logical>,
        copy: bool,
    },
    Window {
        window: u32,
        shadowed: bool,
        copy: bool,
    },
    OfferWindow(u32, oneshot::Sender<String>),
    Windows(String, oneshot::Sender<Listing>),
    FocusedDisplay(oneshot::Sender<String>),
    GameFigures(String),
    Cancel,
    Stop,
}

struct Service {
    requests: Sender<Request>,
}

impl Service {
    async fn ask(
        &self,
        request: Request,
        header: Header<'_>,
        bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        ours(bus, &header).await?;
        self.requests
            .send(request)
            .map_err(|error| fdo::Error::Failed(error.to_string()))
    }
}

async fn ours(bus: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
    caller(bus, header).await.map(drop).ok_or_else(|| {
        fdo::Error::AccessDenied("only Malaysia's own programs may capture the screen".to_owned())
    })
}

#[zbus::interface(name = "org.malaysia.Capture1")]
impl Service {
    async fn take_screen(
        &self,
        display: String,
        copy: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::Screen { display, copy }, header, bus)
            .await
    }

    async fn take_area(
        &self,
        display: String,
        area: (f64, f64, f64, f64),
        copy: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        let area = Rectangle::new((area.0, area.1).into(), (area.2, area.3).into());
        let request = Request::Area {
            display,
            area,
            copy,
        };
        self.ask(request, header, bus).await
    }

    async fn take_window(
        &self,
        window: u32,
        shadowed: bool,
        copy: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        let request = Request::Window {
            window,
            shadowed,
            copy,
        };
        self.ask(request, header, bus).await
    }

    async fn offer_window(
        &self,
        window: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<String> {
        let (reply, offered) = oneshot::channel();
        self.ask(Request::OfferWindow(window, reply), header, bus)
            .await?;
        offered.await.map_err(|_| {
            fdo::Error::Failed("the window is not shown or the screen is locked".to_owned())
        })
    }

    async fn windows(
        &self,
        display: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<Listing> {
        let (reply, listed) = oneshot::channel();
        self.ask(Request::Windows(display, reply), header, bus)
            .await?;
        listed.await.map_err(|_| {
            fdo::Error::Failed("there is no such display or the screen is locked".to_owned())
        })
    }

    async fn focused_display(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<String> {
        let (reply, named) = oneshot::channel();
        self.ask(Request::FocusedDisplay(reply), header, bus)
            .await?;
        named
            .await
            .map_err(|_| fdo::Error::Failed("the screen is locked".to_owned()))
    }

    async fn new_recording(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<String> {
        ours(bus, &header).await?;
        let path = new_recording().map_err(|error| fdo::Error::IOError(error.to_string()))?;
        Ok(path.to_string_lossy().into_owned())
    }

    async fn show_game_figures(
        &self,
        figures: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::GameFigures(figures), header, bus).await
    }

    async fn cancel(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::Cancel, header, bus).await
    }

    async fn stop(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::Stop, header, bus).await
    }

    #[zbus(property)]
    fn capturing(&self) -> Vec<String> {
        CAPTURING
            .lock()
            .map(|programs| programs.clone())
            .unwrap_or_default()
    }

    #[zbus(signal)]
    async fn saved(emitter: &SignalEmitter<'_>, path: &str) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn stopped(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, Service { requests })?
        .build()
}

pub fn announce(bus: Option<&zbus::blocking::Connection>, path: &Path) {
    let Some(bus) = bus else {
        return;
    };
    let saved = path.to_string_lossy();
    if let Err(error) = bus.emit_signal(None::<&str>, PATH, INTERFACE, "Saved", &(&*saved,)) {
        tracing::warn!(%error, "the screenshot's thumbnail was not asked for");
    }
}

impl State {
    pub fn serve_capture(&mut self, request: Request) {
        if self.lock.locked() {
            return;
        }
        match request {
            Request::Screen { display, copy } => {
                let destination = self.asked_destination(copy);
                if let Some(output) = self.asked_output(&display) {
                    self.take_screenshot(destination, Some((output, None)));
                }
            }
            Request::Area {
                display,
                area,
                copy,
            } => {
                let destination = self.asked_destination(copy);
                if area.size.w >= 1.0
                    && area.size.h >= 1.0
                    && let Some(output) = self.asked_output(&display)
                {
                    self.take_screenshot(destination, Some((output, Some(area))));
                }
            }
            Request::Window {
                window,
                shadowed,
                copy,
            } => {
                let listed = self.listed_window(window);
                let destination = self.asked_destination(copy);
                if let Some(window) = listed {
                    self.shoot_window(destination, &window, shadowed);
                }
            }
            Request::OfferWindow(window, reply) => {
                if let Some(window) = self.listed_window(window) {
                    let _ = reply.send(self.offer_to_record(window));
                }
            }
            Request::Windows(display, reply) => {
                let output = match display.is_empty() {
                    true => Some(self.pointed_output().clone()),
                    false => self.asked_output(&display),
                };
                let Some(output) = output else {
                    return;
                };
                let screen = output_geometry(&output);
                let desktop = &self.desktops[self.current_on(&output)];
                let listed = desktop
                    .elements()
                    .rev()
                    .filter(|window| !concealed(window) && sheet_root(desktop, window) == *window)
                    .filter(|window| self.on_display(window, &output));
                let frames = listed.filter_map(|window| {
                    let frame = frame_with_sheets(desktop, window)?;
                    let at = frame.loc - screen.loc;
                    Some((window.id() as u32, at.x, at.y, frame.size.w, frame.size.h))
                });
                let _ = reply.send((output.name(), screen.size.into(), frames.collect()));
            }
            Request::FocusedDisplay(reply) => {
                let _ = reply.send(self.active_output().name());
            }
            Request::GameFigures(figures) => self.show_computer_figures(figures),
            Request::Cancel => self.portal_shot = None,
            Request::Stop => {
                self.announce_stop();
                self.stop_captures();
            }
        }
    }

    fn announce_stop(&self) {
        let Some(bus) = &self.capture_bus else {
            return;
        };
        if let Err(error) = bus.emit_signal(None::<&str>, PATH, INTERFACE, "Stopped", &()) {
            tracing::warn!(%error, "the shell was not told that the person stopped the captures");
        }
    }

    fn listed_window(&self, id: u32) -> Option<Window> {
        self.shown_windows()
            .find(|listed| listed.id() as u32 == id)
            .cloned()
    }

    fn asked_output(&self, display: &str) -> Option<Output> {
        self.output_named(display)
            .inspect_err(|error| tracing::warn!(error, "a capture was refused"))
            .ok()
            .cloned()
    }

    fn asked_destination(&mut self, copy: bool) -> Destination {
        let asked = self.portal_shot.take();
        asked.map_or_else(|| destination(copy), |(_, portal)| portal)
    }

    pub fn publish_capturing(&mut self) {
        let capturing: Vec<String> = self
            .captures
            .iter()
            .map(|capture| capture.program())
            .collect();
        let Some(bus) = &self.capture_bus else {
            return;
        };
        let Ok(capture) = bus.object_server().interface::<_, Service>(PATH) else {
            return;
        };
        match CAPTURING.lock() {
            Ok(mut published) if *published != capturing => *published = capturing,
            _ => return,
        }
        let told = zbus::block_on(capture.get().capturing_changed(capture.signal_emitter()));
        if let Err(error) = told {
            tracing::warn!(%error, "the capture indicator was not told");
        }
    }
}
