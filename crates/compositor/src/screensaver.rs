use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::channel::{self, Event, Sender};
use zbus::blocking::Connection;
use zbus::fdo;
use zbus::message::Header;
use zbus::names::{BusName, OwnedUniqueName};

use crate::state::State;

pub type Hold = (u32, OwnedUniqueName);

pub enum Request {
    Inhibit(Hold),
    UnInhibit(Hold),
    Left(OwnedUniqueName),
}

#[derive(Clone)]
struct ScreenSaver {
    requests: Sender<Request>,
    next_cookie: Arc<AtomicU32>,
}

impl ScreenSaver {
    fn send(&self, request: Request) -> fdo::Result<()> {
        self.requests
            .send(request)
            .map_err(|error| fdo::Error::Failed(error.to_string()))
    }
}

fn client(header: &Header<'_>) -> fdo::Result<OwnedUniqueName> {
    header
        .sender()
        .map(|sender| sender.to_owned().into())
        .ok_or_else(|| fdo::Error::Failed("the caller has no bus name".to_owned()))
}

#[zbus::interface(name = "org.freedesktop.ScreenSaver")]
impl ScreenSaver {
    async fn inhibit(
        &self,
        _application: &str,
        _reason: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<u32> {
        let cookie = self.next_cookie.fetch_add(1, Ordering::Relaxed);
        let client = client(&header)?;
        self.send(Request::Inhibit((cookie, client.clone())))?;
        let still_here = fdo::DBusProxy::new(bus)
            .await?
            .name_has_owner(client.inner().as_ref().into())
            .await?;
        if !still_here {
            self.send(Request::Left(client))?;
        }
        Ok(cookie)
    }

    fn un_inhibit(&self, cookie: u32, #[zbus(header)] header: Header<'_>) -> fdo::Result<()> {
        self.send(Request::UnInhibit((cookie, client(&header)?)))
    }
}

pub fn serve(handle: &LoopHandle<'static, State>) -> zbus::Result<Connection> {
    let (requests, received) = channel::channel();
    handle
        .insert_source(received, |event, _, state| {
            if let Event::Msg(request) = event {
                state.serve_screensaver(request);
            }
        })
        .map_err(|error| zbus::Error::Failure(error.to_string()))?;
    let screensaver = ScreenSaver {
        requests: requests.clone(),
        next_cookie: Arc::new(AtomicU32::new(1)),
    };
    let connection = zbus::blocking::connection::Builder::session()?
        .name("org.freedesktop.ScreenSaver")?
        .serve_at("/org/freedesktop/ScreenSaver", screensaver.clone())?
        .serve_at("/ScreenSaver", screensaver)?
        .build()?;
    let departures = zbus::blocking::fdo::DBusProxy::new(&connection)?
        .receive_name_owner_changed_with_args(&[(2, "")])?;
    std::thread::spawn(move || {
        for departure in departures {
            if let Ok(departure) = departure.args()
                && let BusName::Unique(client) = departure.name()
            {
                let _ = requests.send(Request::Left(client.to_owned().into()));
            }
        }
    });
    Ok(connection)
}
