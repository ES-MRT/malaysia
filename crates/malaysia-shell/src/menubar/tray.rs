use std::fs::metadata;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use bk::extension::{DbusMenuLayout, LayoutItem, connection};
use bk::menu::MenuItem;
use bk::symbol::{Symbol, TemplateRenderingMode};
use cursetools::bus::{Feed, Properties, SETTLE, get};
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::future::{Either, select};
use futures_util::{StreamExt, stream};
use zbus::fdo::DBusProxy;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, MatchRule, MessageStream};

use super::bus::within;
use super::items::app_menu;
use super::status::Glyph;
use crate::apps::themed_icon;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const DBUSMENU: &str = "com.canonical.dbusmenu";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const TEMPLATE_SUFFIXES: [&str; 2] = ["-symbolic", "-panel"];
const MAX_ICON_BYTES: u64 = 1 << 20;
pub(crate) const MAX_PICTURE_BYTES: u64 = 32 << 20;
const MAX_PIXMAP_PIXELS: u64 = 256 * 256;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Twin {
    Wifi,
    Bluetooth,
}

#[derive(Clone, PartialEq)]
pub(super) struct TrayItem {
    pub(super) key: String,
    pub(super) service: String,
    pub(super) path: String,
    pub(super) title: String,
    pub(super) glyph: Glyph,
    pub(super) twin: Option<Twin>,
    pub(super) menu_path: Option<String>,
    pub(super) menu: Vec<MenuItem>,
}

struct Watcher(UnboundedSender<(String, String)>);

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let sender = header
            .sender()
            .map(|sender| sender.to_string())
            .unwrap_or_default();
        let (name, path) = match service.starts_with('/') {
            true => (sender, service.to_owned()),
            false => (service.to_owned(), ITEM_PATH.to_owned()),
        };
        let _ = Self::status_notifier_item_registered(&emitter, &format!("{name}{path}")).await;
        let _ = self.0.unbounded_send((name, path));
    }

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

type Hosted = (
    Vec<UnboundedSender<Feed<Vec<TrayItem>>>>,
    Option<Feed<Vec<TrayItem>>>,
);

static HOSTED: Mutex<Hosted> = Mutex::new((Vec::new(), None));

pub(super) fn watch(sender: UnboundedSender<Feed<Vec<TrayItem>>>) {
    static HOSTING: AtomicBool = AtomicBool::new(false);
    {
        let mut hosted = HOSTED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(last) = hosted.1.clone() {
            let _ = sender.unbounded_send(last);
        }
        hosted.0.push(sender);
    }
    if HOSTING.swap(true, Ordering::SeqCst) {
        return;
    }
    async_io::block_on(async {
        if let Err(error) = host().await {
            eprintln!("the tray is not served: {error}");
            share(Feed::Missing);
        }
    });
}

fn share(feed: Feed<Vec<TrayItem>>) {
    let mut hosted = HOSTED.lock().unwrap_or_else(PoisonError::into_inner);
    hosted
        .0
        .retain(|listener| listener.unbounded_send(feed.clone()).is_ok());
    hosted.1 = Some(feed);
}

async fn host() -> zbus::Result<()> {
    let bus = connection().await?;
    let _ = CLICKS.set(bus.clone());
    let (registered, mut registrations) = unbounded();
    bus.object_server()
        .at(WATCHER_PATH, Watcher(registered))
        .await?;
    bus.request_name(WATCHER).await?;
    let emitter = SignalEmitter::new(&bus, WATCHER_PATH)?;
    let _ = Watcher::status_notifier_host_registered(&emitter).await;
    let dbus = DBusProxy::new(&bus).await?;
    let mut owners = dbus.receive_name_owner_changed().await?;
    let mut signals = forwarded_signals(&bus).await?;
    let mut registered: Vec<(String, (String, String, String))> = Vec::new();
    loop {
        let mut items = Vec::new();
        for (key, (service, path, _)) in &registered {
            if let Some(item) = read(&bus, key, service, path).await {
                items.push(item);
            }
        }
        share(Feed::Ready(items));
        let mut changed = false;
        while !changed {
            let next = select(registrations.next(), select(owners.next(), signals.next())).await;
            match next {
                Either::Left((Some((service, path)), _)) => {
                    let owner = match zbus::names::BusName::try_from(service.as_str()) {
                        Ok(name) => dbus.get_name_owner(name).await.ok(),
                        Err(_) => None,
                    };
                    if let Some(owner) = owner.map(|owner| owner.to_string()) {
                        changed = register(&mut registered, service, path, owner);
                    }
                }
                Either::Left((None, _)) => return Ok(()),
                Either::Right((Either::Left((Some(change), _)), _)) => {
                    let Ok(args) = change.args() else { continue };
                    if args.new_owner().is_none() {
                        let gone = args.name().to_string();
                        let before = registered.len();
                        registered
                            .retain(|(_, (service, _, owner))| *service != gone && *owner != gone);
                        changed = registered.len() != before;
                    }
                }
                Either::Right((Either::Right((Some(sender), _)), _)) => {
                    changed = registered.iter().any(|(_, (_, _, owner))| *owner == sender);
                }
                _ => return Ok(()),
            }
        }
        async_io::Timer::after(SETTLE).await;
        while signals.try_recv().is_ok() {}
    }
}

async fn forwarded_signals(bus: &Connection) -> zbus::Result<UnboundedReceiver<String>> {
    let mut signals = stream::select(
        item_signals(bus, ITEM).await?,
        item_signals(bus, DBUSMENU).await?,
    );
    let (senders, received) = unbounded();
    std::thread::spawn(move || {
        async_io::block_on(async {
            while let Some(signal) = signals.next().await {
                let sender = signal
                    .ok()
                    .and_then(|signal| signal.header().sender().map(|sender| sender.to_string()));
                if let Some(sender) = sender
                    && senders.unbounded_send(sender).is_err()
                {
                    return;
                }
            }
        })
    });
    Ok(received)
}

async fn item_signals(bus: &Connection, interface: &'static str) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(interface)?
        .build();
    MessageStream::for_match_rule(rule, bus, None).await
}

fn register(
    registered: &mut Vec<(String, (String, String, String))>,
    service: String,
    path: String,
    owner: String,
) -> bool {
    let key = format!("{service}{path}");
    match registered.iter_mut().find(|(known, _)| *known == key) {
        Some((_, (_, _, known_owner))) => *known_owner = owner,
        None => registered.insert(0, (key, (service, path, owner))),
    }
    true
}

async fn read(bus: &Connection, key: &str, service: &str, path: &str) -> Option<TrayItem> {
    let properties: Properties =
        within(bus.call_method(Some(service), path, Some(PROPERTIES), "GetAll", &(ITEM,)))
            .await
            .ok()?
            .body()
            .deserialize()
            .ok()?;
    if get::<String>(&properties, "Status").as_deref() == Some("Passive") {
        return None;
    }
    let menu_path = get::<OwnedObjectPath>(&properties, "Menu")
        .map(|path| path.to_string())
        .filter(|path| path != "/");
    let menu = match &menu_path {
        Some(menu_path) => menu(bus, service, menu_path).await,
        None => Vec::new(),
    };
    Some(TrayItem {
        key: key.to_owned(),
        service: service.to_owned(),
        path: path.to_owned(),
        title: get(&properties, "Title").unwrap_or_default(),
        glyph: glyph(&properties).unwrap_or(Glyph::Symbol(Symbol::EllipsisCircle)),
        twin: twin(
            &get::<String>(&properties, "Id").unwrap_or_default(),
            &get::<String>(&properties, "Category").unwrap_or_default(),
        ),
        menu_path,
        menu,
    })
}

async fn menu(bus: &Connection, service: &str, path: &str) -> Vec<MenuItem> {
    let _ =
        within(bus.call_method(Some(service), path, Some(DBUSMENU), "AboutToShow", &(0i32,))).await;
    let layout: zbus::Result<DbusMenuLayout> = async {
        within(bus.call_method(
            Some(service),
            path,
            Some(DBUSMENU),
            "GetLayout",
            &(0i32, -1i32, Vec::<String>::new()),
        ))
        .await?
        .body()
        .deserialize()
    }
    .await;
    layout
        .ok()
        .and_then(|(_, root): (u32, LayoutItem)| app_menu(root))
        .map(|menu| menu.items)
        .unwrap_or_default()
}

pub(super) fn twin(id: &str, category: &str) -> Option<Twin> {
    if category != "SystemServices" && category != "Hardware" {
        return None;
    }
    match id {
        "nm-applet" => Some(Twin::Wifi),
        "blueman" => Some(Twin::Bluetooth),
        _ => None,
    }
}

pub(crate) fn file_within(path: &Path, largest: u64) -> bool {
    metadata(path).is_ok_and(|file| file.is_file() && (1..=largest).contains(&file.len()))
}

fn glyph(properties: &Properties) -> Option<Glyph> {
    let name: String = get(properties, "IconName").unwrap_or_default();
    let theme_path: String = get(properties, "IconThemePath").unwrap_or_default();
    let rooted = |text: &str| {
        !Path::new(text)
            .components()
            .any(|component| matches!(component, Component::ParentDir))
    };
    let own = |file: &str| {
        ["svg", "png"]
            .iter()
            .filter_map(|extension| {
                let named = format!("{file}.{extension}");
                let icon = Path::new(&named);
                (rooted(&theme_path)
                    && !theme_path.is_empty()
                    && icon.is_relative()
                    && rooted(&named))
                .then(|| Path::new(&theme_path).join(named))
            })
            .find(|path| file_within(path, MAX_ICON_BYTES))
    };
    let named = (!name.is_empty())
        .then(|| {
            icon_candidates(&name)
                .into_iter()
                .find_map(|file| own(&file).or_else(|| themed_icon(&file)))
        })
        .flatten()
        .and_then(|path| {
            let mode = match is_template(&path) {
                true => TemplateRenderingMode::Template,
                false => TemplateRenderingMode::Original,
            };
            Some(Glyph::Owned(std::fs::read(path).ok()?.into(), mode))
        });
    named.or_else(|| pixmap(properties))
}

fn icon_candidates(name: &str) -> Vec<String> {
    TEMPLATE_SUFFIXES
        .iter()
        .map(|suffix| format!("{name}{suffix}"))
        .chain([name.to_owned()])
        .collect()
}

fn is_template(path: &Path) -> bool {
    path.file_stem().is_some_and(|stem| {
        let stem = stem.to_string_lossy();
        TEMPLATE_SUFFIXES
            .iter()
            .any(|suffix| stem.ends_with(suffix))
    })
}

fn pixmap(properties: &Properties) -> Option<Glyph> {
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = get(properties, "IconPixmap")?;
    let fits = |(width, height, argb): &(i32, i32, Vec<u8>)| {
        let (Ok(width), Ok(height)) = (u32::try_from(*width), u32::try_from(*height)) else {
            return false;
        };
        let pixels = u64::from(width) * u64::from(height);
        pixels <= MAX_PIXMAP_PIXELS && argb.len() as u64 == pixels * 4
    };
    let (width, height, argb) = pixmaps
        .into_iter()
        .filter(fits)
        .max_by_key(|(width, ..)| *width)?;
    let rgba: Vec<u8> = argb
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|[alpha, red, green, blue]| [*red, *green, *blue, *alpha])
        .collect();
    Some(Glyph::Pixels(
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        rgba.into(),
    ))
}

static CLICKS: OnceLock<Connection> = OnceLock::new();

pub(super) fn click(item: &TrayItem, id: &str) {
    let (Some(menu_path), Ok(id)) = (item.menu_path.clone(), id.parse::<i32>()) else {
        return;
    };
    let service = item.service.clone();
    call(move |bus| async move {
        bus.call_method(
            Some(service.as_str()),
            menu_path.as_str(),
            Some(DBUSMENU),
            "Event",
            &(id, "clicked", OwnedValue::from(0i32), 0u32),
        )
        .await
        .map(drop)
    });
}

pub(super) fn activate(item: &TrayItem) {
    let (service, path) = (item.service.clone(), item.path.clone());
    call(move |bus| async move {
        bus.call_method(
            Some(service.as_str()),
            path.as_str(),
            Some(ITEM),
            "Activate",
            &(0i32, 0i32),
        )
        .await
        .map(drop)
    });
}

fn call<F: Future<Output = zbus::Result<()>> + Send>(
    job: impl FnOnce(Connection) -> F + Send + 'static,
) {
    let Some(bus) = CLICKS.get().cloned() else {
        return;
    };
    std::thread::spawn(move || {
        if let Err(error) = async_io::block_on(job(bus)) {
            eprintln!("the tray item did not answer: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use zbus::zvariant::{OwnedValue, Value};

    use super::{
        Glyph, MAX_PICTURE_BYTES, Properties, Twin, file_within, icon_candidates, is_template,
        pixmap, register, twin,
    };

    #[test]
    fn a_file_that_reports_no_length_is_not_taken_as_a_picture() {
        assert!(!file_within(
            Path::new("/proc/self/status"),
            MAX_PICTURE_BYTES
        ));
        assert!(file_within(&std::env::current_exe().unwrap(), u64::MAX));
    }

    #[test]
    fn a_pixmap_whose_bytes_do_not_match_its_size_is_passed_over() {
        let pixmaps = vec![
            (2i32, 2i32, vec![0u8; 8]),
            (3, 3, vec![0u8; 40]),
            (1, 1, vec![1, 2, 3, 4]),
        ];
        let properties = Properties::from([(
            "IconPixmap".to_owned(),
            OwnedValue::try_from(Value::from(pixmaps)).unwrap(),
        )]);
        assert!(pixmap(&properties) == Some(Glyph::Pixels(1, 1, vec![2, 3, 4, 1].into())));
    }

    #[test]
    fn a_tray_icon_takes_its_symbolic_then_panel_variant_before_the_coloured_one() {
        assert_eq!(
            icon_candidates("syncthing"),
            ["syncthing-symbolic", "syncthing-panel", "syncthing"]
        );
        assert!(is_template(Path::new("/a/caffeine-cup-full-symbolic.svg")));
        assert!(is_template(Path::new("/a/copyq-panel.png")));
        assert!(!is_template(Path::new("/a/copyq.svg")));
    }

    #[test]
    fn network_and_bluetooth_applets_twin_the_system_wifi_and_bluetooth_items_by_id_and_category() {
        assert_eq!(twin("nm-applet", "SystemServices"), Some(Twin::Wifi));
        assert_eq!(twin("nm-applet", "Hardware"), Some(Twin::Wifi));
        assert_eq!(twin("blueman", "Hardware"), Some(Twin::Bluetooth));
        assert_eq!(twin("nm-applet", "ApplicationStatus"), None);
        assert_eq!(twin("copyq", "ApplicationStatus"), None);
        assert_eq!(twin("syncthing", "SystemServices"), None);
    }

    #[test]
    fn a_new_item_goes_left_of_older_ones_and_registering_again_keeps_its_place() {
        let mut registered = Vec::new();
        let mut add = |service: &str, owner: &str| {
            register(
                &mut registered,
                service.to_owned(),
                "/StatusNotifierItem".to_owned(),
                owner.to_owned(),
            );
            registered
                .iter()
                .map(|(_, (service, _, owner))| format!("{service}={owner}"))
                .collect::<Vec<_>>()
        };
        add("copyq", ":1.1");
        assert_eq!(add("udiskie", ":1.2"), ["udiskie=:1.2", "copyq=:1.1"]);
        assert_eq!(add("copyq", ":1.3"), ["udiskie=:1.2", "copyq=:1.3"]);
    }
}
