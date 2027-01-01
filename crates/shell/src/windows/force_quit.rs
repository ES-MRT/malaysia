use std::collections::BTreeMap;

use bk::app::{Launch, Shortcut};
use bk::menu::format_shortcut;
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::styles::{ButtonStyle, TableStyle};
use bk::theme::color;
use config::{Action, Keyboard};
use ctdesign::FOOTNOTE;
use design::{
    FORCE_QUIT_GAP, FORCE_QUIT_HEIGHT, FORCE_QUIT_ICON, FORCE_QUIT_PADDING, FORCE_QUIT_ROW_HEIGHT,
    FORCE_QUIT_WIDTH,
};
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use torin::prelude::Content;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};

use crate::localize::tr;
use crate::shared::base::apps::{self, App as DesktopApp, FUSHI};
use crate::shared::orders::notify;

const APP_ID: &str = "org.malaysia.ForceQuit";

pub fn run() -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    let size = (FORCE_QUIT_WIDTH, FORCE_QUIT_HEIGHT);
    Application::new(APP_ID)
        .window(tr!("force-quit-title"), force_quit_view)
        .options(move |window| window.size(size).min_size(Some(size)))
        .run()
}

struct Watch {
    app_ids: BTreeMap<u32, String>,
    running: UnboundedSender<Vec<String>>,
}

impl Watch {
    fn send(&self) {
        let _ = self
            .running
            .unbounded_send(running_apps(self.app_ids.values()));
    }
}

fn running_apps<'a>(app_ids: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut apps: Vec<String> = app_ids.filter(|id| !id.is_empty()).cloned().collect();
    apps.sort();
    apps.dedup();
    apps
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Watch {
    fn event(
        _: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        _: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(Watch, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Watch {
    fn event(
        watch: &mut Self,
        handle: &ZwlrForeignToplevelHandleV1,
        event: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let key = handle.id().protocol_id();
        match event {
            zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
                watch.app_ids.insert(key, app_id);
            }
            zwlr_foreign_toplevel_handle_v1::Event::Done => watch.send(),
            zwlr_foreign_toplevel_handle_v1::Event::Closed => {
                watch.app_ids.remove(&key);
                handle.destroy();
                watch.send();
            }
            _ => {}
        }
    }
}

fn watch_running(running: UnboundedSender<Vec<String>>) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut queue) = wayland_client::globals::registry_queue_init::<Watch>(&connection)?;
    let _manager: ZwlrForeignToplevelManagerV1 = globals.bind(&queue.handle(), 1..=1, ())?;
    let mut watch = Watch {
        app_ids: BTreeMap::new(),
        running,
    };
    loop {
        queue.blocking_dispatch(&mut watch)?;
    }
}

impl
    Dispatch<
        wayland_client::protocol::wl_registry::WlRegistry,
        wayland_client::globals::GlobalListContents,
    > for Watch
{
    fn event(
        _: &mut Self,
        _: &wayland_client::protocol::wl_registry::WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &wayland_client::globals::GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn rows_of_the_same_apps(before: &[String], now: &[String], rows: &[usize]) -> Vec<usize> {
    rows.iter()
        .filter_map(|row| before.get(*row))
        .filter_map(|app| now.iter().position(|other| other == app))
        .collect()
}

fn use_running_apps(mut selected: State<Vec<usize>>) -> State<Vec<String>> {
    let mut apps = use_state(Vec::new);
    use_hook(move || {
        let (running, mut changed) = unbounded();
        std::thread::spawn(move || {
            if let Err(error) = watch_running(running) {
                eprintln!("Force Quit does not see the running apps: {error}");
            }
        });
        spawn(async move {
            while let Some(running) = changed.next().await {
                let shown: Vec<String> = listed(&running).into_iter().map(|app| app.id).collect();
                let rows = rows_of_the_same_apps(&apps.peek(), &shown, &selected.peek());
                selected.set_if_modified(rows);
                apps.set_if_modified(shown);
            }
        });
    });
    apps
}

fn close() {
    WindowControls::get().close();
}

fn force_quit(app_id: &str) {
    apps::force_quit(app_id, notify);
    if app_id == FUSHI
        && let Some(app) = DesktopApp::find(app_id)
    {
        app.open(&[]);
    }
}

struct Running {
    id: String,
    name: String,
    icon: Option<std::path::PathBuf>,
}

fn listed(apps: &[String]) -> Vec<Running> {
    let mut listed: Vec<Running> = apps
        .iter()
        .map(|id| {
            let app = DesktopApp::find(id);
            Running {
                id: id.clone(),
                name: app
                    .as_ref()
                    .map_or_else(|| id.clone(), |app| app.name.clone()),
                icon: app.and_then(|app| app.icon_document().or_else(|| app.icon())),
            }
        })
        .collect();
    listed.sort_by_cached_key(|app| app.name.to_lowercase());
    listed
}

fn force_quit_view() -> impl IntoElement {
    let selected = use_state(Vec::<usize>::new);
    let running = use_running_apps(selected);
    let listed = std::rc::Rc::new(listed(&running.read()));
    let chosen = selected
        .read()
        .first()
        .and_then(|row| listed.get(*row))
        .map(|app| app.id.clone());
    let relaunch = chosen.as_deref() == Some(FUSHI);
    let palette = Palette::current();
    let hint = use_hook(|| {
        let keyboard = Keyboard::load();
        let keys = keyboard.keys_of(Action::ForceQuit).map(format_shortcut);
        keys.map(|keys| tr!("force-quit-hint", keys = keys))
    });
    let names = listed.iter().map(|app| app.name.clone()).collect();
    VStack::new()
        .padding(FORCE_QUIT_PADDING)
        .spacing(FORCE_QUIT_GAP)
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::flex())
        .on_global_key_down(move |event: Event<KeyboardEventData>| {
            let command = event.modifiers.intersects(Modifiers::META);
            match &event.key {
                Key::Named(NamedKey::Escape) => close(),
                Key::Character(letter) if command && letter.eq_ignore_ascii_case("w") => close(),
                _ => {}
            }
        })
        .child(
            text(tr!("force-quit-body"), BODY, palette.label)
                .max_lines(2)
                .width(Size::px(FORCE_QUIT_WIDTH as f32 - 2.0 * FORCE_QUIT_PADDING)),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .background(color(palette.content_background))
                .border(
                    Border::new()
                        .width(ctdesign::HAIRLINE)
                        .fill(color(palette.separator)),
                )
                .child(
                    List::new(tr!("force-quit-title"), names)
                        .row(move |row| {
                            let app = &listed[row];
                            HStack::new()
                                .spacing(SPACE_2)
                                .cross_align(Alignment::Center)
                                .maybe_child(app.icon.clone().map(|path| {
                                    Image::contents_of_file(path)
                                        .size(FORCE_QUIT_ICON)
                                        .app_icon()
                                }))
                                .child(Text::new(app.name.clone()))
                        })
                        .selection(selected)
                        .style(|style| TableStyle {
                            row_height: FORCE_QUIT_ROW_HEIGHT,
                            ..style
                        })
                        .width(Size::fill())
                        .height(Size::fill()),
                ),
        )
        .child(
            HStack::new()
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .main_align(Alignment::SpaceBetween)
                .child(text(
                    hint.unwrap_or_default(),
                    FOOTNOTE,
                    palette.secondary_label,
                ))
                .child(
                    Button::new(match relaunch {
                        true => tr!("relaunch"),
                        false => tr!("force-quit"),
                    })
                    .style(ButtonStyle::bordered_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .disabled(chosen.is_none())
                    .on_press(move |_| {
                        if let Some(app_id) = &chosen {
                            force_quit(app_id);
                        }
                    }),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_running_app_is_listed_once() {
        let ids = ["org.malaysia.Fushi", "foot", "", "foot", "app.Notes"].map(String::from);
        assert_eq!(
            running_apps(ids.iter()),
            ["app.Notes", "foot", "org.malaysia.Fushi"]
        );
    }

    #[test]
    fn the_chosen_row_follows_its_app_and_is_dropped_when_the_app_is_gone() {
        let apps = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let before = apps(&["files", "foot", "notes"]);
        let with_one_more = apps(&["calc", "files", "foot", "notes"]);
        assert_eq!(rows_of_the_same_apps(&before, &with_one_more, &[2]), [3]);
        assert!(rows_of_the_same_apps(&before, &apps(&["files", "foot"]), &[2]).is_empty());
    }
}
