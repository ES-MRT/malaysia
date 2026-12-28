use std::sync::mpsc::channel;

use serde_json::{Value, json};
use tools::{COMPOSITOR, Effect, INTERFACE, SETTINGS_APP, Tool, number, text};

use crate::atspi::{Atspi, DEFUNCT, Element, Reference, Window};
use crate::input::Gesture;
use crate::keys;
use crate::tree::{self, Walk};
use crate::{Agent, failed};

macro_rules! place_fields {
    () => {
        r#""app": {"type": "string", "description": "Part of the app's name, as AT-SPI reports it (case is ignored)."}, "window": {"type": "string", "description": "Part of the window's title (case is ignored)."}"#
    };
}

macro_rules! element_field {
    () => {
        r#""element": {"type": "string", "description": "An element id from ui_tree or find_element (the text after id=)."}"#
    };
}

macro_rules! point_fields {
    () => {
        r#""x": {"type": "number", "description": "Horizontal position in logical pixels of the whole desktop, the space list_windows and list_displays use; with window, from that window's left edge."}, "y": {"type": "number", "description": "Vertical position, like x."}, "window": {"type": "integer", "description": "A window id from list_windows: x and y are then relative to its top-left corner."}, "element": {"type": "string", "description": "An element id from ui_tree or find_element: its centre is used instead of x and y."}"#
    };
}

const PRESSING: [&str; 5] = ["press", "click", "activate", "toggle", "select"];
const DEFAULT_NODES: u64 = 300;
const FOUND_AT_MOST: usize = 30;

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "ui_tree",
        title: "Read a window's elements",
        description: "Returns the accessibility tree of one app window: one line per visible element, indented under its parent, as role \"name\" [states] actions: … at x,y WIDTHxHEIGHT id=…. Positions are in logical pixels of the whole desktop, like list_windows. Only elements with a name, an action or editable text are listed; empty containers are folded into their parent. Without app or window it reads the focused window; if none matches, the error lists every window that can be read. Works for GTK, Qt, Electron and Chromium (when started with accessibility on) and Malaysia's own apps; it reads, it changes nothing. Read this before any click: do_action, set_text and focus_element act on these ids without moving the pointer.",
        properties: concat!(
            "{",
            place_fields!(),
            r#", "max_nodes": {"type": "integer", "minimum": 1, "description": "Most elements to list, 300 by default. The answer says truncated when more were left out; narrow it with find_element."}"#,
            "}"
        ),
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "find_element",
        title: "Find elements in a window",
        description: "Searches one app window (the focused one, or the one app and window name) for visible elements that match every criterion given: role (exact AT-SPI role name such as push button, check box, text, entry, menu item, toggle button, combo box, link, label), name (part of its accessible name or label) and text (part of the text it holds). Returns up to 30 lines in the ui_tree format, with the id do_action, set_text, get_text and focus_element take. It reads, it changes nothing.",
        properties: concat!(
            "{",
            r#""role": {"type": "string"}, "name": {"type": "string"}, "text": {"type": "string"}, "#,
            place_fields!(),
            "}"
        ),
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "do_action",
        title: "Press, toggle or activate an element",
        description: "Runs one of an element's accessibility actions, the ones ui_tree lists after actions:, exactly as the app does when the person uses it: press a button, toggle a check box or switch, activate a menu item or link, expand a row. It does not move the pointer or need the window in front. action is the action's name (case is ignored); press, click, activate, toggle and select run the element's first action, its default, when none has that name: apps translate action names (GTK says Pulsar in Spanish). Without action the first action runs. Returns the element's line after the action, so check its states. The side effects are whatever that control does in its app.",
        properties: concat!(
            "{",
            element_field!(),
            r#", "action": {"type": "string"}"#,
            "}"
        ),
        required: &["element"],
        effect: Effect::Acts,
    },
    Tool {
        name: "set_text",
        title: "Replace the text of a field",
        description: "Replaces the whole text of an editable element (a text field, search field or text view; its line in ui_tree says editable) with text, the way pasting over a selection does, without the keyboard. The app sees the change as an edit and may act on it (a search runs, a document becomes unsaved). Returns the text the element holds afterwards. Fails on elements without editable text; then focus the field and use type_text.",
        properties: concat!(
            "{",
            element_field!(),
            r#", "text": {"type": "string"}"#,
            "}"
        ),
        required: &["element", "text"],
        effect: Effect::Sets,
    },
    Tool {
        name: "get_text",
        title: "Read the text of an element",
        description: "Returns all the text an element holds: the contents of a field, text view, label or document, which ui_tree shortens to its name. Elements without text give their name. It reads, it changes nothing.",
        properties: concat!("{", element_field!(), "}"),
        required: &["element"],
        effect: Effect::Reads,
    },
    Tool {
        name: "focus_element",
        title: "Give an element the keyboard",
        description: "Moves the keyboard focus to an element, so type_text and press_keys reach it. It asks the app first; toolkits that refuse (GTK 4 does) get a click on the element's centre instead, which moves the pointer and needs agent control of input (see click). Returns the element's line afterwards: it should say focused.",
        properties: concat!("{", element_field!(), "}"),
        required: &["element"],
        effect: Effect::Acts,
    },
    Tool {
        name: "pointer_move",
        title: "Move the pointer",
        description: "Moves the mouse pointer to a point, as the person's mouse would: the app under it sees hover. Low-level synthetic input: use it only when ui_tree has no element for what you need, such as a hover-only menu or a canvas. It needs Settings › Assistant › Click and Type in Other Apps; while it works the menu bar shows that an agent controls the pointer and a halo marks where it acts. If the person moves the mouse or presses Esc twice, control returns to them and the call fails: stop and ask them.",
        properties: concat!("{", point_fields!(), "}"),
        required: &[],
        effect: Effect::Acts,
    },
    Tool {
        name: "click",
        title: "Click at a point",
        description: "Moves the pointer to a point and clicks (button left, right or middle; count 2 for a double click), exactly like the person's mouse, so it does whatever a click there does, in whatever window is on top at that point. Low-level synthetic input: prefer do_action, which needs no position and cannot hit the wrong window; use click only when ui_tree has no element for the target. Same permission, indicator and take-back rules as pointer_move.",
        properties: concat!(
            "{",
            point_fields!(),
            r#", "button": {"type": "string", "enum": ["left", "right", "middle"]}, "count": {"type": "integer", "minimum": 1, "maximum": 3}"#,
            "}"
        ),
        required: &[],
        effect: Effect::Acts,
    },
    Tool {
        name: "scroll",
        title: "Scroll at a point",
        description: "Moves the pointer to a point and turns the scroll wheel: down notches (negative scrolls up) and right notches (negative scrolls left); one notch is one wheel click, about three lines of text. Low-level synthetic input for views ui_tree cannot page; same permission, indicator and take-back rules as pointer_move.",
        properties: concat!(
            "{",
            point_fields!(),
            r#", "down": {"type": "integer"}, "right": {"type": "integer"}"#,
            "}"
        ),
        required: &[],
        effect: Effect::Acts,
    },
    Tool {
        name: "type_text",
        title: "Type text",
        description: "Types text into whatever has the keyboard focus, as an input method commits it, so any language, accents and emoji work. Focus the field first with focus_element; to replace a field's whole text, set_text needs no focus. Apps without text-input support (X11 apps, some terminals) get nothing: use press_keys there. Same permission, indicator and take-back rules as pointer_move.",
        properties: r#"{"text": {"type": "string"}}"#,
        required: &["text"],
        effect: Effect::Acts,
    },
    Tool {
        name: "press_keys",
        title: "Press keys and shortcuts",
        description: "Presses key chords in order on the focused window, like the person's keyboard: each chord is keys joined by + and held together, then released, such as ctrl+l, ctrl+shift+t, super+space, Return, Escape, Tab, Down, F5. Modifiers are ctrl, shift, alt (option) and super (cmd); other keys are names (Return, Tab, Escape, BackSpace, Delete, space, plus, Up, Down, Left, Right, Home, End, PageUp, PageDown, Insert, F1–F24) or one character, found on the current keyboard layout; add shift yourself for capitals. Shortcuts do what they do in the app or on the desktop. Same permission, indicator and take-back rules as pointer_move.",
        properties: r#"{"keys": {"type": "array", "items": {"type": "string"}, "minItems": 1}}"#,
        required: &["keys"],
        effect: Effect::Acts,
    },
];

fn includes(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

impl Agent {
    pub fn call(&mut self, tool: &str, arguments: &Value) -> Result<Value, String> {
        match tool {
            "pointer_move" => {
                let at = self.point(arguments)?;
                self.gesture(Gesture::Move(at.0, at.1))?;
                Ok(json!({"x": at.0, "y": at.1}))
            }
            "click" => {
                let at = self.point(arguments)?;
                let button = match arguments["button"].as_str().unwrap_or("left") {
                    "left" => 0,
                    "right" => 1,
                    "middle" => 2,
                    other => return Err(format!("{other} is not a button: left, right or middle")),
                };
                let count = arguments["count"].as_u64().unwrap_or(1).clamp(1, 3) as u32;
                self.gesture(Gesture::Click { at, button, count })?;
                Ok(json!({"x": at.0, "y": at.1}))
            }
            "scroll" => {
                let at = self.point(arguments)?;
                let notches = |key: &str| {
                    arguments[key]
                        .as_i64()
                        .unwrap_or(0)
                        .clamp(i32::MIN.into(), i32::MAX.into()) as i32
                };
                self.gesture(Gesture::Scroll {
                    at,
                    notches: (notches("right"), notches("down")),
                })?;
                Ok(json!({"x": at.0, "y": at.1}))
            }
            "type_text" => {
                self.gesture(Gesture::Type(text(arguments, "text")?.to_owned()))?;
                Ok(json!({"typed": true}))
            }
            "press_keys" => {
                let chords = arguments["keys"]
                    .as_array()
                    .ok_or("keys must be a list of chords such as ctrl+l")?;
                for chord in chords {
                    let chord = chord.as_str().ok_or("each chord must be a string")?;
                    self.gesture(Gesture::Keys(keys::chord(chord)?))?;
                }
                Ok(json!({"pressed": chords}))
            }
            "ui_tree" | "find_element" | "get_text" => {
                let read = self.accessible(tool, arguments)?;
                compositor_tool(&self.bus, "list_windows", &json!({}))?;
                Ok(read)
            }
            _ => self.accessible(tool, arguments),
        }
    }

    fn gesture(&self, gesture: Gesture) -> Result<(), String> {
        compositor_tool(&self.bus, "list_windows", &json!({}))?;
        let (reply, done) = channel();
        self.input
            .send((gesture, reply))
            .map_err(|_| "synthetic input stopped".to_owned())?;
        done.recv()
            .map_err(|_| "synthetic input stopped".to_owned())?
    }

    fn atspi(&mut self) -> Result<&Atspi, String> {
        if self.atspi.is_none() {
            self.atspi = Some(Atspi::open().map_err(|error| {
                format!("the accessibility bus is not reachable ({error}); the session must run at-spi2-core")
            })?);
        }
        Ok(self.atspi.as_ref().unwrap())
    }

    fn accessible(&mut self, tool: &str, arguments: &Value) -> Result<Value, String> {
        let bus = self.bus.clone();
        let open = compositor_tool(&bus, "list_windows", &json!({}))?;
        let atspi = self.atspi()?;
        match tool {
            "ui_tree" | "find_element" => {
                let window = target(atspi, arguments)?;
                let origin = listed_window(&bus, atspi, &window.at)
                    .ok()
                    .and_then(|listed| listed.1);
                let criteria = |element: &Element| matches(atspi, element, arguments);
                let mut walk = match tool {
                    "ui_tree" => {
                        let limit = arguments["max_nodes"].as_u64().unwrap_or(DEFAULT_NODES);
                        Walk::new(atspi, origin, &tree::worth_showing, true, limit as usize)
                    }
                    _ => Walk::new(atspi, origin, &criteria, false, FOUND_AT_MOST),
                };
                walk.from(&window.at, 0, "");
                Ok(json!({
                    "app": window.app,
                    "window": window.title,
                    "elements": walk.lines,
                    "found": walk.kept,
                    "truncated": walk.truncated,
                }))
            }
            _ => {
                let element = element(atspi, arguments)?;
                if tool != "get_text" && of_settings(&open, atspi.pid(&element.at).map_err(failed)?)
                {
                    return Err(
                        "System Settings is the person's alone: read it, and ask them to act in it"
                            .to_owned(),
                    );
                }
                let listed = atspi
                    .window_of(&element.at)
                    .ok()
                    .and_then(|window| listed_window(&bus, atspi, &window).ok());
                let origin = listed.as_ref().and_then(|listed| listed.1);
                match tool {
                    "do_action" => {
                        let index = chosen_action(&element, arguments["action"].as_str())?;
                        let done = atspi.act(&element, index as i32).map_err(failed)?;
                        Ok(
                            json!({"done": done, "action": element.actions[index], "element": now(atspi, &element, origin)}),
                        )
                    }
                    "set_text" => {
                        atspi.set_text(&element, text(arguments, "text")?)?;
                        Ok(json!({"text": atspi.text(&element).map_err(failed)?}))
                    }
                    "get_text" => Ok(json!({"text": atspi.text(&element).map_err(failed)?})),
                    "focus_element" => {
                        if let Some((listed, _)) = &listed {
                            compositor_tool(
                                &bus,
                                "focus_window",
                                &json!({"window": listed["window"]}),
                            )?;
                        }
                        if !atspi.grab_focus(&element) {
                            let at = centre(&element, origin)?;
                            self.gesture(Gesture::Click {
                                at,
                                button: 0,
                                count: 1,
                            })?;
                        }
                        let atspi = self.atspi()?;
                        Ok(json!({"element": now(atspi, &element, origin)}))
                    }
                    _ => Err(format!("there is no tool named {tool}")),
                }
            }
        }
    }

    fn point(&mut self, arguments: &Value) -> Result<(f32, f32), String> {
        if arguments["element"].is_string() {
            let bus = self.bus.clone();
            let atspi = self.atspi()?;
            let element = element(atspi, arguments)?;
            let window = atspi.window_of(&element.at).map_err(failed)?;
            let (listed, origin) = listed_window(&bus, atspi, &window)?;
            let at = centre(&element, origin)?;
            compositor_tool(&bus, "focus_window", &json!({"window": listed["window"]}))?;
            return Ok(at);
        }
        let (mut x, mut y) = (number(arguments, "x")?, number(arguments, "y")?);
        if let Some(id) = arguments["window"].as_u64() {
            let listed = compositor_tool(&self.bus, "list_windows", &json!({}))?;
            let window = listed["windows"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|window| window["window"].as_u64() == Some(id))
                .ok_or_else(|| format!("there is no window {id}; list_windows gives the ids"))?;
            x += window["x"].as_f64().ok_or("that window is not on screen")?;
            y += window["y"].as_f64().ok_or("that window is not on screen")?;
        }
        Ok((x as f32, y as f32))
    }
}

fn target(atspi: &Atspi, arguments: &Value) -> Result<Window, String> {
    let windows = atspi.windows().map_err(failed)?;
    let (app, title) = (arguments["app"].as_str(), arguments["window"].as_str());
    let wanted = |window: &Window| match (app, title) {
        (None, None) => window.active,
        _ => {
            app.is_none_or(|app| includes(&window.app, app))
                && title.is_none_or(|title| includes(&window.title, title))
        }
    };
    let listing = windows
        .iter()
        .map(|window| format!("{} — {}", window.app, window.title))
        .collect::<Vec<_>>()
        .join("; ");
    windows
        .into_iter()
        .find(wanted)
        .ok_or_else(|| match listing.is_empty() {
            true => "no app exposes its windows to accessibility".to_owned(),
            false => format!("no window matches; the readable windows are: {listing}"),
        })
}

fn element(atspi: &Atspi, arguments: &Value) -> Result<Element, String> {
    let at = Reference::parse(text(arguments, "element")?)?;
    let element = atspi
        .describe(&at)
        .map_err(|_| "that element is gone: read the window again with ui_tree".to_owned())?;
    match element.states & DEFUNCT {
        0 => Ok(element),
        _ => Err("that element is gone: read the window again with ui_tree".to_owned()),
    }
}

fn matches(atspi: &Atspi, element: &Element, arguments: &Value) -> bool {
    arguments["role"]
        .as_str()
        .is_none_or(|role| element.role.eq_ignore_ascii_case(role))
        && arguments["name"]
            .as_str()
            .is_none_or(|name| includes(&element.name, name))
        && arguments["text"].as_str().is_none_or(|wanted| {
            atspi
                .text(element)
                .is_ok_and(|held| includes(&held, wanted))
        })
}

fn of_settings(open: &Value, pid: u32) -> bool {
    open["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|window| {
            window["pid"].as_u64() == Some(pid.into()) && window["app_id"] == SETTINGS_APP
        })
}

fn chosen_action(element: &Element, wanted: Option<&str>) -> Result<usize, String> {
    let pressing = |name: &str| {
        PRESSING
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    };
    let index = match wanted {
        None => (!element.actions.is_empty()).then_some(0),
        Some(wanted) => element
            .actions
            .iter()
            .position(|action| action.eq_ignore_ascii_case(wanted))
            .or_else(|| (pressing(wanted) && !element.actions.is_empty()).then_some(0)),
    };
    index.ok_or_else(|| match element.actions.is_empty() {
        true => format!("this {} has no actions", element.role),
        false => format!("its actions are: {}", element.actions.join(", ")),
    })
}

fn now(atspi: &Atspi, element: &Element, origin: Option<(i32, i32)>) -> String {
    atspi
        .describe(&element.at)
        .map_or_else(|_| "gone".to_owned(), |after| tree::line(&after, origin))
}

fn centre(element: &Element, origin: Option<(i32, i32)>) -> Result<(f32, f32), String> {
    let (x, y, width, height) = element
        .placed()
        .ok_or("that element has no place on screen: use do_action")?;
    let (left, top) = origin.ok_or("the element's window is not on screen")?;
    Ok((
        (left + x) as f32 + width as f32 / 2.0,
        (top + y) as f32 + height as f32 / 2.0,
    ))
}

fn compositor_tool(
    bus: &zbus::blocking::Connection,
    tool: &str,
    arguments: &Value,
) -> Result<Value, String> {
    let unavailable = |error: zbus::Error| {
        format!(
            "Malaysia's desktop did not answer ({}): the person must be logged in to Malaysia on this computer",
            tools::said(&error)
        )
    };
    let reply: String = bus
        .call_method(
            Some(COMPOSITOR),
            tools::PATH,
            Some(INTERFACE),
            "CallTool",
            &(tool, arguments.to_string()),
        )
        .map_err(unavailable)?
        .body()
        .deserialize()
        .map_err(unavailable)?;
    let reply: Value = serde_json::from_str(&reply).map_err(failed)?;
    match reply["isError"].as_bool() {
        Some(true) => Err(reply["content"][0]["text"]
            .as_str()
            .unwrap_or(tool)
            .to_owned()),
        _ => Ok(reply["structuredContent"].clone()),
    }
}

fn listed_window(
    bus: &zbus::blocking::Connection,
    atspi: &Atspi,
    window: &Reference,
) -> Result<(Value, Option<(i32, i32)>), String> {
    let pid = u64::from(atspi.pid(window).map_err(failed)?);
    let title = atspi.name(window).map_err(failed)?;
    let listed = compositor_tool(bus, "list_windows", &json!({}))?;
    let own: Vec<&Value> = listed["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|listed| listed["pid"].as_u64() == Some(pid))
        .collect();
    let chosen = own
        .iter()
        .find(|listed| listed["title"].as_str() == Some(title.as_str()))
        .or_else(|| own.first().filter(|_| own.len() == 1))
        .ok_or("the element's window is not among the compositor's windows")?;
    let content = atspi.describe(window).ok().and_then(|window| window.bounds);
    Ok(((*chosen).clone(), content_origin(chosen, content)))
}

fn content_origin(listed: &Value, content: Option<(i32, i32, i32, i32)>) -> Option<(i32, i32)> {
    let (x, y) = (listed["x"].as_i64()?, listed["y"].as_i64()?);
    let title_bar = content.map_or(0, |(.., height)| {
        (listed["height"].as_i64().unwrap_or(0) - i64::from(height)).max(0)
    });
    Some((x as i32, (y + title_bar) as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_element_is_out_of_reach_only_when_its_app_is_system_settings() {
        let open = json!({"windows": [
            {"pid": 7, "app_id": SETTINGS_APP},
            {"pid": 8, "app_id": "org.gnome.TextEditor"},
        ]});
        assert!(of_settings(&open, 7));
        assert!(!of_settings(&open, 8));
        assert!(!of_settings(&open, 9));
    }
}
