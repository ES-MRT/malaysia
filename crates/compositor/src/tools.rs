use limitless::server::arrange::limitless_arrange_v1::limitless_arrange_v1::Layout;
use serde_json::{Value, json};
use smithay::backend::input::InputTime;
use smithay::output::Output;
use smithay::reexports::calloop::channel::Sender;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Logical, Point, Rectangle, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use tools::{Call, Effect, Provider, Tool, answer, number, switch, text};

use crate::displays::output_geometry;
use crate::protocols::toplevels::listed_windows;
use crate::screenshot::Destination;
use crate::state::State;
use crate::windows::frame::Window;
use crate::windows::hide::app_id_of;
use crate::workspaces::desktops::{move_window, send_changed_state, suspend, wake};
use crate::workspaces::full_screen::{desktop_number, full_screen_window, is_full_screen};

macro_rules! window {
    () => {
        r#""window": {"type": "integer", "description": "The window's id, as list_windows gives it."}"#
    };
}

const LAYOUTS: [(&str, Layout); 11] = [
    ("left", Layout::Left),
    ("right", Layout::Right),
    ("top", Layout::Top),
    ("bottom", Layout::Bottom),
    ("top-left", Layout::TopLeft),
    ("top-right", Layout::TopRight),
    ("bottom-left", Layout::BottomLeft),
    ("bottom-right", Layout::BottomRight),
    ("fill", Layout::Fill),
    ("center", Layout::Center),
    ("restore", Layout::Restore),
];

const TOOLS: &[Tool] = &[
    Tool {
        name: "list_windows",
        title: "List windows",
        description: "Lists every app window open on the Malaysia desktop, on all displays and Spaces (virtual desktops), including minimized and hidden ones. Each window has: window (its id, for the other window tools; valid while the window stays open), app_id (the app's desktop entry id, such as org.gnome.TextEditor), title, pid, display (the connector name of the display it is on, as list_displays gives it), space (the index of its Space, as list_spaces gives it), focused (it has the keyboard), minimized (in the Dock), hidden (its app was hidden), full_screen, and x, y, width, height of its frame in logical pixels of the whole desktop. Start here instead of taking a screenshot.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "focus_window",
        title: "Bring a window to the front",
        description: "Brings a window to the front and gives it the keyboard, the way clicking it does: it is restored from the Dock if minimized, shown if its app was hidden, and the desktop switches to its Space if it is on another one. Returns the window as list_windows describes it.",
        properties: concat!("{", window!(), "}"),
        required: &["window"],
        effect: Effect::Sets,
    },
    Tool {
        name: "close_window",
        title: "Close a window",
        description: "Asks a window to close, exactly like its close button: the app decides, and may first ask the person on screen to save, so the window can stay open. Nothing is killed. Unsaved work in an app that does not ask is lost.",
        properties: concat!("{", window!(), "}"),
        required: &["window"],
        effect: Effect::Destroys,
    },
    Tool {
        name: "minimize_window",
        title: "Minimize a window",
        description: "Minimizes a window into the Dock. focus_window brings it back. Full-screen windows and sheets cannot be minimized. Returns the window as list_windows describes it.",
        properties: concat!("{", window!(), "}"),
        required: &["window"],
        effect: Effect::Sets,
    },
    Tool {
        name: "zoom_window",
        title: "Zoom a window",
        description: "Brings a window to the front and toggles its zoom, like the green button with Option held: the first call grows it to fill the display above the Dock and below the menu bar, the second gives it back its size and place. The app redraws asynchronously: call list_windows a moment later to see the new frame.",
        properties: concat!("{", window!(), "}"),
        required: &["window"],
        effect: Effect::Acts,
    },
    Tool {
        name: "fullscreen_window",
        title: "Enter or leave full screen",
        description: "Brings a window to the front and puts it in full screen (full_screen true) or takes it out (false). A full-screen window gets a Space of its own, after the desktops. The app agrees asynchronously: call list_windows a moment later to see the result.",
        properties: concat!(
            "{",
            window!(),
            ", ",
            r#""full_screen": {"type": "boolean"}}"#
        ),
        required: &["window", "full_screen"],
        effect: Effect::Sets,
    },
    Tool {
        name: "tile_window",
        title: "Tile a window",
        description: "Brings a window to the front and moves and resizes it to a part of its display's free area (the display minus the menu bar and the Dock), like Window ▸ Move & Resize: left or right half, top or bottom half, a quarter (top-left, top-right, bottom-left, bottom-right), fill, center (keeps its size), or restore (gives back the size and place it had before it was tiled). Apps with a fixed width keep it. The app redraws at its new size asynchronously: call list_windows a moment later to see the new frame.",
        properties: concat!(
            "{",
            window!(),
            ", ",
            r#""layout": {"type": "string", "enum": ["left", "right", "top", "bottom", "top-left", "top-right", "bottom-left", "bottom-right", "fill", "center", "restore"]}}"#
        ),
        required: &["window", "layout"],
        effect: Effect::Sets,
    },
    Tool {
        name: "move_window",
        title: "Move a window to a display or Space",
        description: "Moves a window to another display (display, a connector name from list_displays; it lands centred in that display's free area) or to another desktop Space (space, an index from list_spaces that is a desktop, not a full-screen app's Space). Give one of the two. A full-screen window must leave full screen first. Returns the window as list_windows describes it.",
        properties: concat!(
            "{",
            window!(),
            ", ",
            r#""display": {"type": "string"}, "space": {"type": "integer", "minimum": 0}}"#
        ),
        required: &["window"],
        effect: Effect::Sets,
    },
    Tool {
        name: "list_displays",
        title: "List displays",
        description: "Lists the displays (monitors) connected to the computer: name (the connector, such as eDP-1 or HDMI-A-1), make, model, x, y, width and height of its area in logical pixels of the whole desktop, pixel_width, pixel_height and refresh_hz of its mode, scale (logical to physical pixels), main (the display with the menu bar), and mirrors (the display it mirrors, if any). Display settings themselves are changed with the Settings tools.",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "list_spaces",
        title: "List Spaces",
        description: "Lists the Spaces (virtual desktops) left to right, as Mission Control shows them. Each has: space (its index, used by switch_space and move_window; indexes shift when Spaces are added or removed), kind (desktop, or full_screen for an app window that has a Space of its own), desktop_number (Desktop 1, 2… for desktops), app_id (for full_screen Spaces), windows (how many windows it holds) and current (the Space on screen).",
        properties: "{}",
        required: &[],
        effect: Effect::Reads,
    },
    Tool {
        name: "switch_space",
        title: "Switch to a Space",
        description: "Slides the screen to another Space (virtual desktop), like Control-Left/Right, and focuses its front window. Returns the Spaces as list_spaces describes them.",
        properties: r#"{"space": {"type": "integer", "minimum": 0, "description": "The Space's index, as list_spaces gives it."}}"#,
        required: &["space"],
        effect: Effect::Sets,
    },
    Tool {
        name: "show_expansion",
        title: "Open or close Mission Control",
        description: "Opens (open true) or closes (false) Expansion, Malaysia's Mission Control: an overview of every window of the current Space, with the Spaces in a strip at the top. The person on screen then picks a window; nothing else changes.",
        properties: r#"{"open": {"type": "boolean"}}"#,
        required: &["open"],
        effect: Effect::Sets,
    },
    Tool {
        name: "show_desktop",
        title: "Show or hide the desktop",
        description: "Pushes every window aside to show the desktop (shown true), like Show Desktop on macOS, or brings them back (false). No window is minimized or closed.",
        properties: r#"{"shown": {"type": "boolean"}}"#,
        required: &["shown"],
        effect: Effect::Sets,
    },
    Tool {
        name: "take_screenshot",
        title: "Take a screenshot",
        description: "Returns a PNG picture of one window (window, an id from list_windows; it must be on the current Space and not minimized, and other windows over it show too) or of a whole display (display, a connector name from list_displays; the main display if neither is given). It is costly and its pixels are hard to act on: use it as the last resort, after list_windows, list_spaces and the other tools that answer in text. Nothing is saved and the person on screen sees no flash.",
        properties: concat!("{", window!(), ", ", r#""display": {"type": "string"}}"#),
        required: &[],
        effect: Effect::Reads,
    },
];

pub fn serve(calls: Sender<Call>) -> zbus::Result<zbus::blocking::Connection> {
    let provider = Provider::new("org.malaysia.Expansion", TOOLS, move |call| {
        let _ = calls.send(call);
    });
    zbus::blocking::connection::Builder::session()?
        .name(tools::COMPOSITOR)?
        .serve_at(tools::PATH, provider)?
        .build()
}

fn title_of(window: &Window) -> String {
    let toplevel = window.toplevel().unwrap();
    with_states(toplevel.wl_surface(), |states| {
        states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .and_then(|role| role.lock().ok()?.title.clone())
    })
    .unwrap_or_default()
}

impl State {
    pub fn serve_tool(&mut self, call: Call) {
        let result = match call.tool {
            _ if self.lock.locked() => Err("the screen is locked".into()),
            _ if self.person_must_answer() => Err(
                "a system window is waiting for the person: ask them to answer it, then try again"
                    .into(),
            ),
            "take_screenshot" => match self.screenshot_area(&call.arguments) {
                Ok(shown) => {
                    return self.take_screenshot(Destination::Tool(call.answer), Some(shown));
                }
                Err(error) => Err(error),
            },
            name => self.tool(name, &call.arguments),
        };
        let _ = call.answer.send(answer(result));
    }

    fn tool(&mut self, name: &str, arguments: &Value) -> Result<Value, String> {
        match name {
            "list_windows" => Ok(json!({"windows": self.listed_windows()})),
            "list_displays" => Ok(json!({"displays": self.listed_displays()})),
            "list_spaces" => Ok(json!({"spaces": self.listed_spaces()})),
            "switch_space" => self.switch_space(arguments),
            "show_expansion" => switch(arguments, "open").map(|open| {
                let time = InputTime::now();
                match open {
                    true if !self.expansion.open => self.open_expansion(None, time),
                    false if self.expansion.open => self.close_expansion(None, time),
                    _ => {}
                }
                json!({"open": open})
            }),
            "show_desktop" => switch(arguments, "shown").map(|shown| {
                if self.expansion.revealed != shown {
                    self.toggle_reveal();
                }
                json!({"shown": self.expansion.revealed})
            }),
            _ => self.window_tool(name, arguments),
        }
    }

    fn window_tool(&mut self, name: &str, arguments: &Value) -> Result<Value, String> {
        let window = self.window_argument(arguments)?;
        match name {
            "focus_window" => self.bring_forward(&window),
            "close_window" => {
                window.toplevel().unwrap().send_close();
                return Ok(json!({"asked_to_close": true}));
            }
            "minimize_window" => self.minimize(&window),
            "zoom_window" => {
                self.bring_to_arrange(&window)?;
                self.arrange(Layout::Zoom);
            }
            "fullscreen_window" => {
                let wanted = switch(arguments, "full_screen")?;
                self.bring_forward(&window);
                let toplevel = window.toplevel().unwrap();
                match (wanted, is_full_screen(&window)) {
                    (true, false) => self.request_full_screen(toplevel),
                    (false, true) => self.request_leave_full_screen(toplevel),
                    _ => {}
                }
            }
            "tile_window" => {
                let layout = text(arguments, "layout")?;
                let (_, layout) = LAYOUTS
                    .iter()
                    .find(|(name, _)| *name == layout)
                    .ok_or_else(|| format!("there is no layout named {layout}"))?;
                self.bring_to_arrange(&window)?;
                self.arrange(*layout);
            }
            "move_window" => self.move_window_to(&window, arguments)?,
            _ => return Err(format!("there is no tool named {name}")),
        }
        Ok(self
            .listed_windows()
            .into_iter()
            .find(|listed| listed["window"] == window.id())
            .unwrap_or_else(|| json!({"window": window.id(), "closed": true})))
    }

    fn window_argument(&self, arguments: &Value) -> Result<Window, String> {
        let id = number(arguments, "window")?;
        listed_windows(&self.desktops, &self.minimized, &self.hidden)
            .find(|(_, window, _)| window.id() as f64 == id)
            .map(|(_, window, _)| window.clone())
            .ok_or_else(|| format!("there is no open window {id}; list_windows gives the ids"))
    }

    fn bring_forward(&mut self, window: &Window) {
        let time = InputTime::now();
        if self.expansion.open {
            self.close_expansion(None, time);
        }
        if self.is_minimized(window) {
            return self.restore(window);
        }
        self.unhide(window);
        if let Some(entry) = self.entry_holding(window) {
            self.go_to_desktop_on(&self.window_output(window), entry, time);
            self.focus_window(window, SERIAL_COUNTER.next_serial());
        }
    }

    fn bring_to_arrange(&mut self, window: &Window) -> Result<(), String> {
        self.bring_forward(window);
        if self.is_minimized(window) {
            return Err("the window is leaving the Dock; ask again once it is shown".into());
        }
        Ok(())
    }

    fn listed_windows(&self) -> Vec<Value> {
        let focused = self
            .seat
            .get_keyboard()
            .unwrap()
            .current_focus()
            .map(|surface| self.root_surface(&surface));
        listed_windows(&self.desktops, &self.minimized, &self.hidden)
            .map(|(entry, window, minimized)| {
                let surface = window.toplevel().unwrap().wl_surface();
                let frame = self.desktops[entry].element_geometry(window);
                let size = frame.map_or(window.geometry().size, |frame| frame.size);
                let at = frame.map(|frame| frame.loc);
                let display = frame.and_then(|frame| {
                    self.output_at(frame.loc.to_f64() + frame.size.to_f64().downscale(2.0))
                });
                let pid = surface
                    .client()
                    .and_then(|client| client.get_credentials(&self.display_handle).ok())
                    .map(|credentials| credentials.pid);
                json!({
                    "window": window.id(),
                    "app_id": app_id_of(window),
                    "title": title_of(window),
                    "pid": pid,
                    "display": display.map(Output::name),
                    "space": entry,
                    "focused": focused.as_ref() == Some(surface),
                    "minimized": minimized && !self.restoring(window),
                    "hidden": self.hidden.iter().any(|hidden| hidden.window == *window),
                    "full_screen": is_full_screen(window),
                    "x": at.map(|at| at.x),
                    "y": at.map(|at| at.y),
                    "width": size.w,
                    "height": size.h,
                })
            })
            .collect()
    }

    fn restoring(&self, window: &Window) -> bool {
        self.minimized
            .iter()
            .any(|minimized| minimized.window == *window && minimized.restoring)
    }

    fn listed_displays(&self) -> Vec<Value> {
        self.outputs()
            .map(|output| {
                let area = output_geometry(output);
                let mode = output.current_mode();
                let physical = output.physical_properties();
                json!({
                    "name": output.name(),
                    "make": physical.make,
                    "model": physical.model,
                    "x": area.loc.x,
                    "y": area.loc.y,
                    "width": area.size.w,
                    "height": area.size.h,
                    "pixel_width": mode.map(|mode| mode.size.w),
                    "pixel_height": mode.map(|mode| mode.size.h),
                    "refresh_hz": mode.map(|mode| f64::from(mode.refresh) / 1000.0),
                    "scale": output.current_scale().fractional_scale(),
                    "main": *output == self.output,
                    "mirrors": self.mirror_source(output).map(Output::name),
                })
            })
            .collect()
    }

    fn listed_spaces(&self) -> Vec<Value> {
        (0..self.desktops.len())
            .map(|space| {
                let full_screen = full_screen_window(&self.desktops[space]);
                json!({
                    "space": space,
                    "kind": if full_screen.is_some() { "full_screen" } else { "desktop" },
                    "desktop_number": full_screen
                        .is_none()
                        .then(|| desktop_number(space, |other| self.is_desktop(other))),
                    "app_id": full_screen.and_then(app_id_of),
                    "windows": self.desktops[space].elements().count(),
                    "current": self.shown(space),
                })
            })
            .collect()
    }

    fn space_argument(&self, arguments: &Value) -> Result<usize, String> {
        let space = number(arguments, "space")?;
        (space >= 0.0 && space < self.desktops.len() as f64)
            .then_some(space as usize)
            .ok_or_else(|| format!("there is no Space {space}; list_spaces gives the indexes"))
    }

    fn switch_space(&mut self, arguments: &Value) -> Result<Value, String> {
        let space = self.space_argument(arguments)?;
        if self.expansion.app.is_some() {
            return Err("Spaces cannot be switched while one app's windows are spread".into());
        }
        self.go_to_desktop(space, InputTime::now());
        Ok(json!({"spaces": self.listed_spaces()}))
    }

    fn screenshot_area(
        &self,
        arguments: &Value,
    ) -> Result<(Output, Option<Rectangle<f64, Logical>>), String> {
        if arguments.get("window").is_some() {
            let window = self.window_argument(arguments)?;
            let output = self.window_output(&window);
            return self
                .shown_desktop_of(&window)
                .and_then(|desktop| desktop.element_geometry(&window))
                .map(|frame| Rectangle::new(frame.loc - output.current_location(), frame.size))
                .map(|frame| (output, Some(frame.to_f64())))
                .ok_or_else(|| "the window is not on the current Space or is minimized".into());
        }
        let output = match arguments.get("display") {
            Some(_) => self.output_named(text(arguments, "display")?)?,
            None => &self.output,
        };
        Ok((output.clone(), None))
    }

    pub fn output_named(&self, name: &str) -> Result<&Output, String> {
        self.outputs()
            .find(|output| output.name() == name)
            .ok_or_else(|| format!("there is no display {name}; list_displays gives the names"))
    }

    fn move_window_to(&mut self, window: &Window, arguments: &Value) -> Result<(), String> {
        if is_full_screen(window) {
            return Err("the window is in full screen; leave full screen first".into());
        }
        let from = self
            .entry_holding(window)
            .ok_or("the window is minimized or hidden; focus it first")?;
        if arguments.get("display").is_some() {
            let output = self.output_named(text(arguments, "display")?)?.clone();
            let free = self
                .work_area_of(&output)
                .unwrap_or_else(|| output_geometry(&output));
            let size = self.desktops[from]
                .element_geometry(window)
                .map_or(window.geometry().size, |frame| frame.size);
            let margin =
                Point::from(((free.size.w - size.w).max(0), (free.size.h - size.h).max(0)));
            let at = free.loc + margin.downscale(2) - window.geometry().loc;
            self.desktops[from].map_element(window.clone(), at, true);
            self.follow_display(window);
            self.needs_redraw = true;
            return Ok(());
        }
        let to = self.space_argument(arguments)?;
        if !self.is_desktop(to) {
            return Err("that Space belongs to a full-screen app".into());
        }
        if to == from {
            return Ok(());
        }
        window.set_activated(false);
        send_changed_state(window);
        let [source, target] = self.desktops.get_disjoint_mut([from, to]).unwrap();
        move_window(window, source, target);
        match self.shows(window) {
            true => wake(&mut self.desktops[to], &self.frames),
            false => suspend(window, &self.output),
        }
        if self.shown(from) {
            self.focus_top_window(SERIAL_COUNTER.next_serial());
        }
        self.toplevels_changed = true;
        self.rearrange_expansion();
        self.needs_redraw = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_name_mcp_accepts_and_a_schema_with_its_required_arguments() {
        assert!(TOOLS.iter().all(Tool::valid));
    }
}
