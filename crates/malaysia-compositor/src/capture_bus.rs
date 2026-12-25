use std::path::Path;
use std::sync::Mutex;

use futures_channel::oneshot;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Point, Rectangle};
use zbus::fdo;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::agent::caller;
use crate::screenshot::{Destination, destination, new_recording};
use crate::state::State;

const NAME: &str = "org.malaysia.Capture";
const PATH: &str = "/org/malaysia/Capture";
const INTERFACE: &str = "org.malaysia.Capture1";

type Frame = (u32, i32, i32, i32, i32);

static CAPTURING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub enum Request {
    Screen {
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
    Windows(String, oneshot::Sender<Vec<Frame>>),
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
        copy: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::Screen { copy }, header, bus).await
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

    async fn windows(
        &self,
        display: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<Vec<Frame>> {
        let (reply, listed) = oneshot::channel();
        self.ask(Request::Windows(display, reply), header, bus)
            .await?;
        Ok(listed.await.unwrap_or_default())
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
            Request::Screen { copy } => {
                let destination = self.asked_destination(copy);
                self.take_screenshot(destination, None)
            }
            Request::Area {
                display,
                area,
                copy,
            } => {
                let origin = self.display_origin(&display).to_f64();
                let destination = self.asked_destination(copy);
                if area.size.w >= 1.0 && area.size.h >= 1.0 {
                    self.take_screenshot(
                        destination,
                        Some(Rectangle::new(area.loc + origin, area.size)),
                    );
                }
            }
            Request::Window {
                window,
                shadowed,
                copy,
            } => {
                let listed = self.desktops[self.current_desktop]
                    .elements()
                    .find(|listed| listed.id() as u32 == window)
                    .cloned();
                let destination = self.asked_destination(copy);
                if let Some(window) = listed {
                    self.shoot_window(destination, &window, shadowed);
                }
            }
            Request::Windows(display, reply) => {
                let origin = self.display_origin(&display);
                let desktop = &self.desktops[self.current_desktop];
                let frames = desktop.elements().rev().filter_map(|window| {
                    let frame = desktop.element_geometry(window)?;
                    let at = frame.loc - origin;
                    Some((window.id() as u32, at.x, at.y, frame.size.w, frame.size.h))
                });
                let _ = reply.send(frames.collect());
            }
            Request::Cancel => self.portal_shot = None,
            Request::Stop => self.stop_captures(),
        }
    }

    fn display_origin(&self, display: &str) -> Point<i32, Logical> {
        let named = self.output_named(display).unwrap_or(&self.output);
        named.current_location()
    }

    fn asked_destination(&mut self, copy: bool) -> Destination {
        let asked = self.portal_shot.take();
        asked.map_or_else(|| destination(copy), |(_, portal)| portal)
    }

    pub fn publish_capturing(&mut self) {
        let capturing: Vec<String> = self
            .captures
            .iter()
            .map(|capture| capture.program(&self.display_handle))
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
