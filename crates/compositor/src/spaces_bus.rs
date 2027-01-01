use std::hash::{DefaultHasher, Hash, Hasher};

use config::{SpaceLayout, Tiling};
use futures_channel::oneshot;
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::utils::{Logical, Point};
use zbus::fdo;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

use crate::agent::caller;
use crate::displays::identity;
use crate::protocols::toplevels::listed_windows;
use crate::state::State;
use crate::tools::title_of;
use crate::windows::hide::{app_id_of, command_of};
use crate::windows::stage::Deed;
use crate::workspaces::full_screen::desktop_of;

const NAME: &str = "org.malaysia.Spaces";
const PATH: &str = "/org/malaysia/Spaces";
const INTERFACE: &str = "org.malaysia.Spaces1";

type Shown = (String, String, u32, String, String, bool);
type Open = (String, String, Vec<String>);

pub enum Request {
    Current(oneshot::Sender<Vec<Shown>>),
    Windows(oneshot::Sender<Vec<Open>>),
    SeparateTab(oneshot::Sender<()>),
    MergeWindows(oneshot::Sender<()>),
    Reload(oneshot::Sender<()>),
    Preview(Option<(String, u32, SpaceLayout)>, oneshot::Sender<()>),
    Pile(u32, Deed, oneshot::Sender<()>),
}

#[derive(Default)]
pub struct Spaces {
    pub bus: Option<zbus::blocking::Connection>,
    seen: u64,
    told: Vec<Shown>,
}

struct Service {
    requests: Sender<Request>,
}

impl Service {
    async fn ask<T>(
        &self,
        request: impl FnOnce(oneshot::Sender<T>) -> Request,
        header: Header<'_>,
        bus: &zbus::Connection,
    ) -> fdo::Result<T> {
        ours(bus, &header).await?;
        let (reply, answer) = oneshot::channel();
        let failed = |error: &dyn ToString| fdo::Error::Failed(error.to_string());
        self.requests
            .send(request(reply))
            .map_err(|error| failed(&error))?;
        answer.await.map_err(|error| failed(&error))
    }
}

async fn ours(bus: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
    caller(bus, header).await.map(drop).ok_or_else(|| {
        fdo::Error::AccessDenied("only Malaysia's own programs may arrange the windows".to_owned())
    })
}

#[zbus::interface(name = "org.malaysia.Spaces1")]
impl Service {
    async fn current(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<Vec<Shown>> {
        self.ask(Request::Current, header, bus).await
    }

    async fn set_layout(
        &self,
        display: String,
        desktop: u32,
        layout: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        ours(bus, &header).await?;
        let layout = SpaceLayout::from_key(&layout)
            .filter(|_| desktop > 0)
            .ok_or_else(|| {
                fdo::Error::InvalidArgs(format!("desktop {desktop} cannot take {layout:?}"))
            })?;
        Tiling::load()
            .choose(&display, desktop, layout)
            .map_err(|error| fdo::Error::IOError(error.to_string()))?;
        self.ask(Request::Reload, header, bus).await
    }

    async fn preview_layout(
        &self,
        display: String,
        desktop: u32,
        layout: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        let layout = SpaceLayout::from_key(&layout).map(|layout| (display, desktop, layout));
        self.ask(|reply| Request::Preview(layout, reply), header, bus)
            .await
    }

    async fn windows(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<Vec<Open>> {
        self.ask(Request::Windows, header, bus).await
    }

    async fn separate_tab(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::SeparateTab, header, bus).await
    }

    async fn merge_windows(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        self.ask(Request::MergeWindows, header, bus).await
    }

    async fn arrange_pile(
        &self,
        set: u32,
        deed: String,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        let deed = Deed::from_key(&deed)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("no pile is arranged by {deed:?}")))?;
        self.ask(|reply| Request::Pile(set, deed, reply), header, bus)
            .await
    }

    #[zbus(signal)]
    async fn pile_menu(
        emitter: &SignalEmitter<'_>,
        connector: &str,
        set: u32,
        app: &str,
        x: i32,
        y: i32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn layout_menu(
        emitter: &SignalEmitter<'_>,
        connector: &str,
        desktop: u32,
        x: i32,
        y: i32,
    ) -> zbus::Result<()>;
}

pub fn serve(requests: Sender<Request>) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, Service { requests })?
        .build()
}

impl State {
    pub fn serve_spaces(&mut self, request: Request) {
        match request {
            Request::Current(reply) => {
                let _ = reply.send(self.shown_layouts());
            }
            Request::Windows(reply) => {
                let listed = listed_windows(&self.desktops, &self.minimized, &self.hidden);
                let open = listed.map(|(_, window, _)| {
                    let app_id = app_id_of(window).unwrap_or_default();
                    (title_of(window), app_id, command_of(window))
                });
                let _ = reply.send(open.collect());
            }
            Request::SeparateTab(reply) => {
                self.separate_tab();
                let _ = reply.send(());
            }
            Request::MergeWindows(reply) => {
                self.merge_windows();
                let _ = reply.send(());
            }
            Request::Reload(reply) => {
                self.reload_tiling();
                let _ = reply.send(());
            }
            Request::Pile(set, deed, reply) => {
                self.arrange_pile(set, deed);
                let _ = reply.send(());
            }
            Request::Preview(layout, reply) => {
                self.preview_layout(layout);
                let _ = reply.send(());
            }
        }
    }

    fn shown_desktops(&self) -> impl Iterator<Item = (&Output, u32)> {
        let shown = self
            .outputs()
            .filter(|output| self.mirror_source(output).is_none());
        shown.map(|output| {
            let number = desktop_of(&self.desktops, self.current_on(output));
            (output, number.unwrap_or(0))
        })
    }

    fn shown_layouts(&self) -> Vec<Shown> {
        let settings = self.mosaic.settings();
        let shown = self.shown_desktops().map(|(output, desktop)| {
            let display = identity(output);
            let layout = settings.layout_of(&display, desktop);
            let own = settings.own_layout(&display, desktop).is_some();
            let [layout, general] =
                [layout, settings.general()].map(|layout| layout.key().to_owned());
            (output.name(), display, desktop, layout, general, own)
        });
        shown.collect()
    }

    pub fn tell_layouts(&mut self) {
        let Some(bus) = &self.spaces.bus else {
            return;
        };
        let mut seen = DefaultHasher::new();
        self.mosaic.readings().hash(&mut seen);
        self.shown_desktops()
            .for_each(|shown| shown.hash(&mut seen));
        let seen = seen.finish();
        if seen == self.spaces.seen {
            return;
        }
        let layouts = self.shown_layouts();
        if layouts != self.spaces.told
            && let Err(error) = bus.emit_signal(None::<&str>, PATH, INTERFACE, "Changed", &())
        {
            tracing::warn!(%error, "the menu bar was not told of the new layout");
        }
        self.spaces.told = layouts;
        self.spaces.seen = seen;
    }

    pub fn ask_pile_menu(&self, output: &Output, set: u32, app: &str, at: Point<i32, Logical>) {
        let Some(bus) = &self.spaces.bus else {
            return;
        };
        let menu = (output.name(), set, app, at.x, at.y);
        if let Err(error) = bus.emit_signal(None::<&str>, PATH, INTERFACE, "PileMenu", &menu) {
            tracing::warn!(%error, "the menu of the thumbnail was not asked for");
        }
    }

    pub fn ask_layout_menu(&self, output: &Output, desktop: u32, at: Point<i32, Logical>) {
        let Some(bus) = &self.spaces.bus else {
            return;
        };
        let menu = (output.name(), desktop, at.x, at.y);
        if let Err(error) = bus.emit_signal(None::<&str>, PATH, INTERFACE, "LayoutMenu", &menu) {
            tracing::warn!(%error, "the menu of layouts was not asked for");
        }
    }
}
