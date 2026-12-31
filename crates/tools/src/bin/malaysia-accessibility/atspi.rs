use std::time::Duration;

use zbus::Message;
use zbus::blocking::Connection;
use zbus::blocking::fdo::DBusProxy;
use zbus::export::serde::Serialize;
use zbus::names::BusName;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value};

const A11Y_BUS: &str = "org.a11y.Bus";
const A11Y_BUS_PATH: &str = "/org/a11y/bus";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ACTION: &str = "org.a11y.atspi.Action";
const COMPONENT: &str = "org.a11y.atspi.Component";
const TEXT: &str = "org.a11y.atspi.Text";
const EDITABLE_TEXT: &str = "org.a11y.atspi.EditableText";
const WINDOW_COORDINATES: u32 = 1;
const APP_ANSWERS_WITHIN: Duration = Duration::from_secs(5);

pub const ACTIVE: u64 = 1 << 1;
pub const DEFUNCT: u64 = 1 << 6;
pub const EDITABLE: u64 = 1 << 7;
pub const SENSITIVE: u64 = 1 << 24;
pub const SHOWING: u64 = 1 << 25;
const LARGEST_SIDE: i32 = 1 << 15;
const MOST_PARENTS: usize = 1000;

#[derive(Clone, PartialEq)]
pub struct Reference {
    pub bus: String,
    pub path: OwnedObjectPath,
}

pub struct Element {
    pub at: Reference,
    pub role: &'static str,
    pub name: String,
    pub states: u64,
    pub interfaces: Vec<String>,
    pub actions: Vec<String>,
    pub bounds: Option<(i32, i32, i32, i32)>,
}

pub struct Window {
    pub at: Reference,
    pub app: String,
    pub title: String,
    pub active: bool,
}

pub struct Atspi(Connection);

pub fn turn_on(bus: &Connection) {
    let turned_on = bus.call_method(
        Some(A11Y_BUS),
        A11Y_BUS_PATH,
        Some(PROPERTIES),
        "Set",
        &("org.a11y.Status", "IsEnabled", Value::from(true)),
    );
    if let Err(error) = turned_on {
        eprintln!("apps that wait for assistive technology stay unreadable: {error}");
    }
}

impl Reference {
    pub fn id(&self) -> String {
        format!("{}{}", self.bus, self.path.as_str())
    }

    pub fn parse(id: &str) -> Result<Reference, String> {
        let unknown = || format!("{id} is not an element id from ui_tree or find_element");
        let slash = id.find('/').ok_or_else(unknown)?;
        let path = OwnedObjectPath::try_from(&id[slash..]).map_err(|_| unknown())?;
        Ok(Reference {
            bus: id[..slash].to_owned(),
            path,
        })
    }

    fn root(bus: String) -> Reference {
        Reference {
            bus,
            path: OwnedObjectPath::try_from(ROOT).unwrap(),
        }
    }
}

impl Element {
    pub fn placed(&self) -> Option<(i32, i32, i32, i32)> {
        self.bounds.filter(|&(_, _, width, height)| {
            (1..LARGEST_SIDE).contains(&width) && (1..LARGEST_SIDE).contains(&height)
        })
    }

    pub fn offers(&self, interface: &str) -> bool {
        self.interfaces.iter().any(|offered| offered == interface)
    }
}

impl Atspi {
    pub fn open() -> zbus::Result<Atspi> {
        let address = match std::env::var("AT_SPI_BUS_ADDRESS") {
            Ok(address) => address,
            Err(_) => Connection::session()?
                .call_method(
                    Some(A11Y_BUS),
                    A11Y_BUS_PATH,
                    Some(A11Y_BUS),
                    "GetAddress",
                    &(),
                )?
                .body()
                .deserialize()?,
        };
        Ok(Atspi(
            zbus::blocking::connection::Builder::address(address.as_str())?
                .method_timeout(APP_ANSWERS_WITHIN)
                .build()?,
        ))
    }

    fn call<B: Serialize + DynamicType>(
        &self,
        at: &Reference,
        interface: &str,
        method: &str,
        body: &B,
    ) -> zbus::Result<Message> {
        self.0.call_method(
            Some(at.bus.as_str()),
            &at.path,
            Some(interface),
            method,
            body,
        )
    }

    fn property(&self, at: &Reference, interface: &str, name: &str) -> zbus::Result<OwnedValue> {
        self.call(at, PROPERTIES, "Get", &(interface, name))?
            .body()
            .deserialize()
    }

    pub fn children(&self, at: &Reference) -> zbus::Result<Vec<Reference>> {
        let children: Vec<(String, OwnedObjectPath)> = self
            .call(at, ACCESSIBLE, "GetChildren", &())?
            .body()
            .deserialize()?;
        Ok(children
            .into_iter()
            .map(|(bus, path)| Reference { bus, path })
            .collect())
    }

    pub fn name(&self, at: &Reference) -> zbus::Result<String> {
        Ok(String::try_from(self.property(at, ACCESSIBLE, "Name")?)?)
    }

    pub fn parent(&self, at: &Reference) -> zbus::Result<Reference> {
        let (bus, path) =
            <(String, OwnedObjectPath)>::try_from(self.property(at, ACCESSIBLE, "Parent")?)?;
        Ok(Reference { bus, path })
    }

    pub fn states(&self, at: &Reference) -> zbus::Result<u64> {
        let words: Vec<u32> = self
            .call(at, ACCESSIBLE, "GetState", &())?
            .body()
            .deserialize()?;
        Ok(words
            .iter()
            .take(2)
            .enumerate()
            .fold(0, |states, (index, word)| {
                states | u64::from(*word) << (32 * index)
            }))
    }

    pub fn describe(&self, at: &Reference) -> zbus::Result<Element> {
        let interfaces: Vec<String> = self
            .call(at, ACCESSIBLE, "GetInterfaces", &())?
            .body()
            .deserialize()?;
        let offers = |interface: &str| interfaces.iter().any(|offered| offered == interface);
        let actions = match offers(ACTION) {
            true => {
                let actions: Vec<(String, String, String)> = self
                    .call(at, ACTION, "GetActions", &())?
                    .body()
                    .deserialize()?;
                actions.into_iter().map(|(name, ..)| name).collect()
            }
            false => Vec::new(),
        };
        let bounds = match offers(COMPONENT) {
            true => Some(
                self.call(at, COMPONENT, "GetExtents", &WINDOW_COORDINATES)?
                    .body()
                    .deserialize()?,
            ),
            false => None,
        };
        Ok(Element {
            at: at.clone(),
            role: self
                .call(at, ACCESSIBLE, "GetRole", &())?
                .body()
                .deserialize::<atspi_common::Role>()?
                .name(),
            name: self.name(at)?,
            states: self.states(at)?,
            interfaces,
            actions,
            bounds,
        })
    }

    pub fn windows(&self) -> zbus::Result<Vec<Window>> {
        let mut windows = Vec::new();
        for app in self.children(&Reference::root(REGISTRY.to_owned()))? {
            let Ok(app_name) = self.name(&app) else {
                continue;
            };
            for window in self.children(&app).unwrap_or_default() {
                let (Ok(title), Ok(states)) = (self.name(&window), self.states(&window)) else {
                    continue;
                };
                windows.push(Window {
                    at: window,
                    app: app_name.clone(),
                    title,
                    active: states & ACTIVE != 0,
                });
            }
        }
        Ok(windows)
    }

    pub fn window_of(&self, at: &Reference) -> zbus::Result<Reference> {
        let mut child = at.clone();
        for _ in 0..MOST_PARENTS {
            let parent = self.parent(&child)?;
            if parent.path.as_str() == ROOT || parent.path.as_str() == "/org/a11y/atspi/null" {
                return Ok(child);
            }
            child = parent;
        }
        Err(zbus::Error::Failure(
            "the elements of this app lead to no window".to_owned(),
        ))
    }

    pub fn pid(&self, at: &Reference) -> zbus::Result<u32> {
        let bus = BusName::try_from(at.bus.as_str())?;
        Ok(DBusProxy::new(&self.0)?.get_connection_unix_process_id(bus)?)
    }

    pub fn act(&self, element: &Element, index: i32) -> zbus::Result<bool> {
        self.call(&element.at, ACTION, "DoAction", &index)?
            .body()
            .deserialize()
    }

    pub fn text(&self, element: &Element) -> zbus::Result<String> {
        match element.offers(TEXT) {
            true => self
                .call(&element.at, TEXT, "GetText", &(0i32, -1i32))?
                .body()
                .deserialize(),
            false => Ok(element.name.clone()),
        }
    }

    pub fn set_text(&self, element: &Element, text: &str) -> Result<bool, String> {
        if !element.offers(EDITABLE_TEXT) {
            return Err(format!(
                "this {} has no editable text: focus it and use type_text",
                element.role
            ));
        }
        self.call(&element.at, EDITABLE_TEXT, "SetTextContents", &text)
            .and_then(|reply| reply.body().deserialize())
            .map_err(|error| error.to_string())
    }

    pub fn grab_focus(&self, element: &Element) -> bool {
        element.offers(COMPONENT)
            && self
                .call(&element.at, COMPONENT, "GrabFocus", &())
                .and_then(|reply| reply.body().deserialize())
                .unwrap_or(false)
    }
}
