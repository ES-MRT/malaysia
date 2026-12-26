use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Seek};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use cursetools::cups;
use futures_channel::oneshot;
use zbus::fdo;
use zbus::message::Header;
use zbus::names::WellKnownName;
use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue, Value};

const NAME: &str = "org.freedesktop.impl.portal.desktop.malaysia.print";
const PATH: &str = "/org/freedesktop/portal/desktop";
const FRONTEND: WellKnownName<'static> =
    WellKnownName::from_static_str_unchecked("org.freedesktop.portal.Desktop");
const SUCCESS: u32 = 0;
const FAILED: u32 = 2;
const MARGIN: f64 = 6.35;
const FALLBACK_PAPER: &str = "iso_a4_210x297mm";
const PRIVATE: u32 = 0o600;

type Details = HashMap<String, OwnedValue>;
type Dialog = Arc<Mutex<Option<ChildStdin>>>;

static PRINTS: AtomicU32 = AtomicU32::new(1);

struct Portal;

struct Interaction(Dialog);

async fn from_the_frontend(bus: &zbus::Connection, header: &Header<'_>) -> fdo::Result<()> {
    let frontend = fdo::DBusProxy::new(bus)
        .await?
        .get_name_owner(FRONTEND.into())
        .await?;
    match header.sender() == Some(frontend.inner()) {
        true => Ok(()),
        false => Err(fdo::Error::AccessDenied(
            "only the desktop portal may ask".to_owned(),
        )),
    }
}

async fn on_a_thread<R: Send + 'static>(job: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    let (answer, answered) = oneshot::channel();
    std::thread::spawn(move || answer.send(job()));
    answered.await.ok()
}

fn told<'a>(
    details: impl IntoIterator<Item = (&'a str, Value<'static>)>,
) -> HashMap<String, OwnedValue> {
    details
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), value.try_to_owned().ok()?)))
        .collect()
}

fn usual_paper() -> Option<String> {
    let installed = cups::printers().ok()?;
    let queue =
        cups::default_printer(&installed).or_else(|| Some(installed.first()?.queue.clone()))?;
    cups::default_paper(&queue).or_else(|| {
        let offered = cups::offered(&queue).ok()?;
        offered.text("media-default").map(str::to_owned)
    })
}

fn page_setup(paper: &str) -> Details {
    let Some(size) = cups::paper(paper) else {
        return Details::new();
    };
    let name = paper.rsplit_once('_').map_or(paper, |(name, _)| name);
    told([
        ("Name", Value::from(name.to_owned())),
        ("DisplayName", Value::from(size.name)),
        ("Width", Value::from(f64::from(size.width))),
        ("Height", Value::from(f64::from(size.height))),
        ("MarginTop", Value::from(MARGIN)),
        ("MarginBottom", Value::from(MARGIN)),
        ("MarginLeft", Value::from(MARGIN)),
        ("MarginRight", Value::from(MARGIN)),
        ("Orientation", Value::from("portrait")),
    ])
}

fn folder() -> Option<PathBuf> {
    Some(ctappearance::xdg::cache_home()?.join("malaysia/print"))
}

fn keep(document: OwnedFd) -> io::Result<PathBuf> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&folder)?;
    let number = PRINTS.fetch_add(1, Ordering::Relaxed);
    let path = folder.join(format!("{}-{number}", std::process::id()));
    let mut document = File::from(std::os::fd::OwnedFd::from(document));
    let _ = document.rewind();
    let mut kept = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE)
        .open(&path)?;
    io::copy(&mut document, &mut kept)
        .inspect_err(|_| {
            let _ = fs::remove_file(&path);
        })
        .map(|_| path)
}

fn ask(file: &Path, title: &str, dialog: &Dialog) -> io::Result<u32> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("print")
        .args([file.as_os_str(), title.as_ref()])
        .stdin(Stdio::piped())
        .spawn()?;
    *dialog.lock().unwrap_or_else(PoisonError::into_inner) = child.stdin.take();
    let exit = child.wait()?;
    Ok(exit.code().map_or(FAILED, |code| code.unsigned_abs()))
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl Interaction {
    async fn close(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<()> {
        from_the_frontend(bus, &header).await?;
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        Ok(())
    }
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Print")]
impl Portal {
    #[allow(clippy::too_many_arguments)]
    async fn prepare_print(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        _handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        _title: &str,
        settings: Details,
        setup: Details,
        _options: Details,
    ) -> fdo::Result<(u32, Details)> {
        from_the_frontend(bus, &header).await?;
        let setup = match setup.contains_key("Width") {
            true => setup,
            false => {
                let paper = on_a_thread(usual_paper).await.flatten();
                page_setup(paper.as_deref().unwrap_or(FALLBACK_PAPER))
            }
        };
        let mut whole = settings;
        whole.extend(told(
            [
                ("n-copies", "1"),
                ("print-pages", "all"),
                ("page-set", "all"),
                ("number-up", "1"),
                ("scale", "100"),
                ("reverse", "false"),
            ]
            .map(|(name, value)| (name, Value::from(value))),
        ));
        Ok((
            SUCCESS,
            told([
                ("settings", Value::from(whole)),
                ("page-setup", Value::from(setup)),
                ("token", Value::from(PRINTS.fetch_add(1, Ordering::Relaxed))),
            ]),
        ))
    }

    #[allow(clippy::too_many_arguments)]
    async fn print(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
        handle: OwnedObjectPath,
        _app_id: &str,
        _parent_window: &str,
        title: String,
        document: OwnedFd,
        _options: Details,
    ) -> fdo::Result<(u32, Details)> {
        from_the_frontend(bus, &header).await?;
        let dialog = Dialog::default();
        let server = bus.object_server();
        let served = server.at(&handle, Interaction(dialog.clone())).await;
        let answer = on_a_thread(move || {
            let file = keep(document)?;
            let answer = ask(&file, &title, &dialog);
            fs::remove_file(&file).and(answer)
        })
        .await;
        if let Ok(true) = served {
            let _ = server.remove::<Interaction, _>(&handle).await;
        }
        let answer = match answer {
            Some(Ok(answer)) => answer,
            Some(Err(error)) => {
                eprintln!("the print dialog did not open: {error}");
                FAILED
            }
            None => FAILED,
        };
        crate::menubar::printing::look_again();
        Ok((answer, Details::new()))
    }
}

fn serve() -> zbus::Result<zbus::blocking::Connection> {
    let bus = zbus::blocking::Connection::session()?;
    bus.request_name(NAME)?;
    if let Some(folder) = folder() {
        let _ = fs::remove_dir_all(folder);
    }
    bus.object_server().at(PATH, Portal)?;
    Ok(bus)
}

pub fn start() {
    std::thread::spawn(|| match serve() {
        Ok(_connection) => loop {
            std::thread::park();
        },
        Err(error) => eprintln!("apps cannot open the print dialog: {error}"),
    });
}
