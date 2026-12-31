use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bk::extension::export;
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;

use super::bus::Request;

use crate::shared::base::toplevels::MenuAddress;

const REGISTRAR: &str = "com.canonical.AppMenu.Registrar";
const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";

struct Window {
    id: u32,
    sender: String,
    path: OwnedObjectPath,
    pid: u32,
}

#[derive(Clone, Default)]
pub struct Windows(Arc<Mutex<Vec<Window>>>);

impl Windows {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Window>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, window: Window) {
        self.remove(&window.sender, window.id);
        self.lock().push(window);
    }

    fn remove(&self, sender: &str, id: u32) {
        self.lock()
            .retain(|window| window.id != id || window.sender != sender);
    }

    pub fn of_process(&self, pid: u32) -> Option<MenuAddress> {
        let windows = self.lock();
        let window = windows
            .iter()
            .rev()
            .find(|window| pid != 0 && window.pid == pid)?;
        Some(MenuAddress {
            service: window.sender.clone(),
            path: window.path.to_string(),
        })
    }
}

#[derive(Clone, Default)]
struct Listeners(Arc<Mutex<Vec<UnboundedSender<Request>>>>);

impl Listeners {
    fn notify(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|listener| listener.unbounded_send(Request::Registered).is_ok());
    }
}

struct Registrar {
    windows: Windows,
    changed: Listeners,
}

#[zbus::interface(name = "com.canonical.AppMenu.Registrar")]
impl Registrar {
    async fn register_window(
        &self,
        window_id: u32,
        menu_object_path: OwnedObjectPath,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let Some(sender) = header.sender().map(|sender| sender.to_string()) else {
            return;
        };
        let pid = process_of(connection, &sender).await;
        self.windows.add(Window {
            id: window_id,
            sender: sender.clone(),
            path: menu_object_path.clone(),
            pid,
        });
        self.changed.notify();
        let _ = Self::window_registered(&emitter, window_id, &sender, menu_object_path).await;
    }

    async fn unregister_window(
        &self,
        window_id: u32,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let Some(sender) = header.sender() else {
            return;
        };
        self.windows.remove(sender, window_id);
        self.changed.notify();
        let _ = Self::window_unregistered(&emitter, window_id).await;
    }

    fn get_menu_for_window(&self, window_id: u32) -> zbus::fdo::Result<(String, OwnedObjectPath)> {
        self.windows
            .lock()
            .iter()
            .rev()
            .find(|window| window.id == window_id)
            .map(|window| (window.sender.clone(), window.path.clone()))
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("no menu for window {window_id}")))
    }

    fn get_menus(&self) -> Vec<(u32, String, OwnedObjectPath)> {
        self.windows
            .lock()
            .iter()
            .map(|window| (window.id, window.sender.clone(), window.path.clone()))
            .collect()
    }

    #[zbus(signal)]
    async fn window_registered(
        emitter: &SignalEmitter<'_>,
        window_id: u32,
        service: &str,
        path: OwnedObjectPath,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn window_unregistered(emitter: &SignalEmitter<'_>, window_id: u32) -> zbus::Result<()>;
}

async fn process_of(connection: &zbus::Connection, sender: &str) -> u32 {
    let Ok(bus) = zbus::fdo::DBusProxy::new(connection).await else {
        return 0;
    };
    match sender.try_into() {
        Ok(name) => bus.get_connection_unix_process_id(name).await.unwrap_or(0),
        Err(_) => 0,
    }
}

async fn forget(connection: &zbus::Connection, windows: &Windows, gone: &str) {
    let mut ids = Vec::new();
    windows.lock().retain(|window| {
        let stays = window.sender != gone;
        if !stays {
            ids.push(window.id);
        }
        stays
    });
    let Ok(emitter) = SignalEmitter::new(connection, REGISTRAR_PATH) else {
        return;
    };
    for id in ids {
        let _ = Registrar::window_unregistered(&emitter, id).await;
    }
}

pub async fn serve(
    connection: &zbus::Connection,
    changed: UnboundedSender<Request>,
) -> zbus::Result<Windows> {
    static SERVED: OnceLock<(Windows, Listeners)> = OnceLock::new();
    static SERVING: AtomicBool = AtomicBool::new(false);
    let (windows, listeners) = SERVED.get_or_init(Default::default).clone();
    listeners
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(changed);
    if SERVING.swap(true, Ordering::SeqCst) {
        return Ok(windows);
    }
    let registrar = Registrar {
        windows: windows.clone(),
        changed: listeners.clone(),
    };
    if export(connection, REGISTRAR_PATH, registrar).await {
        connection.request_name(REGISTRAR).await?;
    }
    let bus = zbus::fdo::DBusProxy::new(connection).await?;
    let mut owners = bus.receive_name_owner_changed().await?;
    let forgotten = windows.clone();
    let connection = connection.clone();
    connection
        .clone()
        .executor()
        .spawn(
            async move {
                while let Some(change) = owners.next().await {
                    let Ok(args) = change.args() else { continue };
                    if args.new_owner().is_none() {
                        forget(&connection, &forgotten, args.name()).await;
                        listeners.notify();
                    }
                }
            },
            "menubar-registrar",
        )
        .detach();
    Ok(windows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_apps_that_give_their_windows_the_same_number_keep_their_own_menus() {
        let windows = Windows::default();
        let window = |sender: &str, path: &str, pid| Window {
            id: 1,
            sender: sender.to_owned(),
            path: path.try_into().unwrap(),
            pid,
        };
        let path = |pid| windows.of_process(pid).map(|menu| menu.path);
        windows.add(window(":1.5", "/first", 50));
        windows.add(window(":1.6", "/second", 60));
        assert_eq!(path(50).as_deref(), Some("/first"));
        windows.add(window(":1.5", "/changed", 50));
        windows.remove(":1.6", 1);
        assert_eq!(path(50).as_deref(), Some("/changed"));
        assert_eq!(path(60), None);
        assert_eq!(windows.lock().len(), 1);
    }
}
