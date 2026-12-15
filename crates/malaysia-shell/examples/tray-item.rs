use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Structure, Value};
use zbus::{Connection, connection};

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const CASES: &str = "symbolic | colour | pixmap | no-menu | status | blink | twin";
const SYMBOLIC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><path fill="#2e3436" d="M8 1 15 14H1z"/></svg>"##;
const SYMBOLIC_OTHER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><circle fill="#2e3436" cx="8" cy="8" r="6"/></svg>"##;
const COLOUR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect fill="#1e88e5" width="16" height="16" rx="3"/><circle fill="#fdd835" cx="8" cy="8" r="4"/></svg>"##;
const LABELS: [&str; 10] = [
    "",
    "Open Lab Window",
    "",
    "Show in Bar",
    "Unavailable",
    "More",
    "First",
    "Second",
    "",
    "_Quit",
];

type Pixmap = (i32, i32, Vec<u8>);
type LayoutItem = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

struct Item {
    id: String,
    category: String,
    title: String,
    status: String,
    icon_name: String,
    theme_path: String,
    pixmaps: Vec<Pixmap>,
    menu: bool,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> String {
        self.category.clone()
    }

    #[zbus(property)]
    fn id(&self) -> String {
        self.id.clone()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.title.clone()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        self.status.clone()
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        self.icon_name.clone()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        self.pixmaps.clone()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> String {
        self.theme_path.clone()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        self.icon_name.clone()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        (
            String::new(),
            Vec::new(),
            self.title.clone(),
            format!("{} is {}", self.id, self.status),
        )
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(if self.menu { MENU_PATH } else { "/" }).expect("a valid path")
    }

    fn activate(&self, x: i32, y: i32) {
        println!("{}: Activate {x} {y}", self.id);
    }

    fn secondary_activate(&self, x: i32, y: i32) {
        println!("{}: SecondaryActivate {x} {y}", self.id);
    }

    fn context_menu(&self, x: i32, y: i32) {
        println!("{}: ContextMenu {x} {y}", self.id);
    }

    fn scroll(&self, delta: i32, orientation: &str) {
        println!("{}: Scroll {delta} {orientation}", self.id);
    }

    #[zbus(signal)]
    async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn new_status(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

struct Menu {
    id: String,
    revision: u32,
    shown_in_bar: bool,
}

impl Menu {
    fn entry(&self, id: i32) -> LayoutItem {
        let mut properties = HashMap::new();
        let mut set = |key: &str, value: Value<'static>| {
            properties.insert(
                key.to_owned(),
                OwnedValue::try_from(value).expect("ownable"),
            );
        };
        let children: &[i32] = match id {
            0 => &[1, 2, 3, 4, 5, 8, 9],
            5 => &[6, 7],
            _ => &[],
        };
        if let Some(label) = LABELS.get(id as usize).filter(|label| !label.is_empty()) {
            set("label", Value::from(*label));
        }
        match id {
            2 | 8 => set("type", Value::from("separator")),
            3 => {
                set("toggle-type", Value::from("checkmark"));
                set("toggle-state", Value::from(self.shown_in_bar as i32));
            }
            4 => set("enabled", Value::from(false)),
            0 | 5 => set("children-display", Value::from("submenu")),
            _ => {}
        }
        let children = children
            .iter()
            .map(|child| {
                OwnedValue::try_from(Value::from(Structure::from(self.entry(*child))))
                    .expect("a dbusmenu node is ownable")
            })
            .collect();
        (id, properties, children)
    }
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    fn get_layout(
        &self,
        parent_id: i32,
        _recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> (u32, LayoutItem) {
        (self.revision, self.entry(parent_id))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> Vec<(i32, HashMap<String, OwnedValue>)> {
        ids.into_iter().map(|id| (id, self.entry(id).1)).collect()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    async fn event(
        &mut self,
        id: i32,
        event_id: &str,
        _data: OwnedValue,
        _timestamp: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        println!(
            "{}: menu {event_id} {}",
            self.id,
            LABELS.get(id as usize).unwrap_or(&"?")
        );
        if event_id != "clicked" {
            return;
        }
        match id {
            3 => {
                self.shown_in_bar = !self.shown_in_bar;
                self.revision += 1;
                let _ = Self::layout_updated(&emitter, self.revision, 0).await;
            }
            9 => {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_millis(100));
                    std::process::exit(0);
                });
            }
            _ => {}
        }
    }

    #[zbus(signal)]
    async fn layout_updated(
        emitter: &SignalEmitter<'_>,
        revision: u32,
        parent: i32,
    ) -> zbus::Result<()>;
}

fn disc(size: i32, argb: [u8; 4]) -> Pixmap {
    let centre = (size as f32 - 1.0) / 2.0;
    let radius = size as f32 / 2.0 - 1.0;
    let pixels = (0..size * size)
        .flat_map(|index| {
            let (x, y) = ((index % size) as f32, (index / size) as f32);
            let distance = ((x - centre).powi(2) + (y - centre).powi(2)).sqrt();
            let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
            [(argb[0] as f32 * coverage) as u8, argb[1], argb[2], argb[3]]
        })
        .collect();
    (size, size, pixels)
}

fn icons() -> std::io::Result<PathBuf> {
    let directory = std::env::temp_dir().join(format!("malaysia-tray-item-{}", std::process::id()));
    std::fs::create_dir_all(&directory)?;
    for (name, svg) in [
        ("malaysia-lab-symbolic", SYMBOLIC),
        ("malaysia-lab", COLOUR),
        ("malaysia-lab-other-symbolic", SYMBOLIC_OTHER),
        ("malaysia-lab-colour", COLOUR),
    ] {
        std::fs::write(directory.join(format!("{name}.svg")), svg)?;
    }
    Ok(directory)
}

fn flag(arguments: &[String], name: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|index| arguments.get(index + 1).cloned())
}

async fn serve(case: &str, arguments: &[String]) -> zbus::Result<()> {
    let theme_path = icons()?.to_string_lossy().into_owned();
    let twin = case == "twin";
    let id = flag(arguments, "--id").unwrap_or_else(|| match twin {
        true => "nm-applet".to_owned(),
        false => format!("malaysia-lab-{case}"),
    });
    let item = Item {
        title: flag(arguments, "--title").unwrap_or_else(|| format!("Lab {case}")),
        category: flag(arguments, "--category").unwrap_or_else(|| match twin {
            true => "Hardware".to_owned(),
            false => "ApplicationStatus".to_owned(),
        }),
        status: "Active".to_owned(),
        icon_name: match case {
            "colour" => "malaysia-lab-colour",
            "pixmap" => "",
            _ => "malaysia-lab",
        }
        .to_owned(),
        theme_path,
        pixmaps: vec![
            disc(16, [255, 0x43, 0xa0, 0x47]),
            disc(22, [255, 0xe5, 0x39, 0x35]),
        ],
        menu: case != "no-menu",
        id: id.clone(),
    };
    let service = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let bus = connection::Builder::session()?
        .name(service.as_str())?
        .serve_at(ITEM_PATH, item)?
        .serve_at(
            MENU_PATH,
            Menu {
                id: id.clone(),
                revision: 1,
                shown_in_bar: true,
            },
        )?
        .build()
        .await?;
    bus.call_method(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        Some("org.kde.StatusNotifierWatcher"),
        "RegisterStatusNotifierItem",
        &(service.as_str(),),
    )
    .await?;
    println!("{id}: registered as {service}");
    match case {
        "status" => cycle_status(&bus, &id).await,
        "blink" => blink(&bus, &id).await,
        _ => std::future::pending().await,
    }
}

async fn cycle_status(bus: &Connection, id: &str) -> zbus::Result<()> {
    let item = bus.object_server().interface::<_, Item>(ITEM_PATH).await?;
    for status in ["NeedsAttention", "Passive", "Active"].iter().cycle() {
        async_io::Timer::after(Duration::from_secs(4)).await;
        item.get_mut().await.status = (*status).to_owned();
        Item::new_status(item.signal_emitter(), status).await?;
        println!("{id}: NewStatus {status}");
    }
    Ok(())
}

async fn blink(bus: &Connection, id: &str) -> zbus::Result<()> {
    let item = bus.object_server().interface::<_, Item>(ITEM_PATH).await?;
    for (icon, title) in [
        ("malaysia-lab-other", "Lab blink (circle)"),
        ("malaysia-lab", "Lab blink (triangle)"),
    ]
    .iter()
    .cycle()
    {
        async_io::Timer::after(Duration::from_secs(4)).await;
        {
            let mut shown = item.get_mut().await;
            shown.icon_name = (*icon).to_owned();
            shown.title = (*title).to_owned();
        }
        Item::new_icon(item.signal_emitter()).await?;
        Item::new_title(item.signal_emitter()).await?;
        Item::new_tool_tip(item.signal_emitter()).await?;
        println!("{id}: NewIcon {icon}, NewTitle {title}");
    }
    Ok(())
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let case = arguments.first().map(String::as_str).unwrap_or_default();
    if !CASES.split(" | ").any(|known| known == case) {
        eprintln!("usage: tray-item <{CASES}> [--id ID] [--title TITLE] [--category CATEGORY]");
        std::process::exit(2);
    }
    if let Err(error) = async_io::block_on(serve(case, &arguments)) {
        eprintln!("tray-item {case}: {error}");
        std::process::exit(1);
    }
}
