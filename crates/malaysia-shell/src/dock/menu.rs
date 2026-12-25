use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use bk::menu::{CheckState, MenuIcon, MenuItem, MenuView};
use bk::platform::{
    PopoverShape, PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupId, PopupSpec, Popups,
};
use bk::symbol::Symbol;
use bk::theme::{color, over_glass, popover_palette, resolved};
use bk::trash::{trash_directory, trash_item};
use ctappearance::desktop_entry::DesktopAction;
use ctdesign::{MenuPalette, POPOVER};
use cursetools::login_items::{open_at_login, opens_at_login};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use malaysia_config::{
    Dock as Settings, KeptFolder, MinimizeEffect, Orientation, StackDisplay, StackSort, StackView,
};
use malaysia_design::{
    DOCK_MENU_GAP, DOCK_MENU_LEADING_COLUMN, DOCK_MENU_MIN_WIDTH, DOCK_MENU_RADIUS,
};
use serde::de::DeserializeOwned;
use torin::prelude::{Area, Gaps};
use wayland_client::protocol::wl_seat::WlSeat;

use super::arrange::{self, Landing, Load};
use super::geometry::Placed;
use super::motion::{Bounces, remembered};
use super::stack::Opened;
use super::{Item, stored_folder};
use crate::apps::{APPS, App as DesktopApp, FUSHI};
use crate::haibara::ask_fushi;
use crate::haibara::views::recent_files;
use crate::layer::StripHandle;
use crate::localize::tr;
use crate::menubar::settings_pane;
use crate::toplevels::{Toplevel, app_windows, hide_app, hide_others};

pub fn open_item(
    item: &Item,
    toplevels: &[Toplevel],
    seat: &WlSeat,
    settings: &Settings,
    mut bounces: State<Bounces>,
) {
    match item {
        Item::App(id) => {
            let latest = app_windows(toplevels, id).max_by_key(|toplevel| toplevel.last_active);
            match (latest, DesktopApp::find(id)) {
                (Some(toplevel), _) => toplevel.activate(seat),
                (None, _) if bounces.peek().launching(id) => {}
                (None, Some(app)) => {
                    let (ended, opened) = (bounces.peek().ended(), id.clone());
                    app.open_then(&[], move || ended.lock().unwrap().push(opened));
                    if settings.launchanim && id != APPS {
                        bounces.peek().start(id, Instant::now());
                        bounces.write();
                    }
                    remember(settings, id);
                }
                (None, None) => {}
            }
        }
        Item::Minimized(toplevel) => toplevel.activate(seat),
        Item::Trash => open_trash(),
        Item::Folder(_) | Item::Separator | Item::Gap => {}
    }
}

pub fn drop_files(
    paths: Vec<PathBuf>,
    main: f32,
    items: &[Item],
    rest: &[Placed],
    settings: &Settings,
) {
    let kept = &settings.persistent_apps;
    let load = Load::of(&paths, settings);
    match arrange::landing(items, rest, kept, load, main) {
        Some(Landing::Gap(at)) => {
            keep_apps(&paths, arrange::app_place(at, kept), settings);
            keep_folders(&paths, arrange::folder_place(at, items), settings);
        }
        Some(Landing::Onto(at)) => {
            let files = paths
                .into_iter()
                .filter(|path| !arrange::is_installed_app(path))
                .collect();
            put_into(&items[at], files);
        }
        None => {}
    }
}

fn put_into(item: &Item, files: Vec<PathBuf>) {
    match item {
        Item::App(id) => {
            if let Some(app) = DesktopApp::find(id) {
                app.open(&files);
            }
        }
        Item::Folder(folder) => {
            let folder = folder.clone();
            std::thread::spawn(move || move_into(&folder, files));
        }
        Item::Trash => {
            for path in files {
                if let Err(error) = trash_item(&path) {
                    eprintln!("{} is not moved to the Trash: {error}", path.display());
                }
            }
        }
        _ => {}
    }
}

fn keep_apps(paths: &[PathBuf], at: usize, settings: &Settings) {
    let mut new: Vec<String> = Vec::new();
    for id in paths
        .iter()
        .filter_map(|path| arrange::new_app(path, settings))
    {
        if !new.contains(&id) {
            new.push(id);
        }
    }
    if new.is_empty() {
        return;
    }
    let mut kept = settings.persistent_apps.clone();
    kept.splice(at..at, new);
    if let Err(error) = Settings::store("persistent-apps", kept) {
        eprintln!("the Dock's apps are not saved: {error}");
    }
}

pub fn keep_folders(paths: &[PathBuf], at: usize, settings: &Settings) {
    let new: Vec<KeptFolder> = paths
        .iter()
        .filter(|path| arrange::is_new_folder(path, settings))
        .map(|path| KeptFolder {
            path: stored_folder(path),
            ..KeptFolder::default()
        })
        .collect();
    if new.is_empty() {
        return;
    }
    let mut kept = settings.persistent_others.clone();
    let at = at.min(kept.len());
    kept.splice(at..at, new);
    if let Err(error) = Settings::store_folders(kept) {
        eprintln!("the Dock's folders are not saved: {error}");
    }
}

fn move_into(folder: &Path, paths: Vec<PathBuf>) {
    for path in paths {
        let Some(name) = path.file_name() else {
            continue;
        };
        let target = folder.join(name);
        if path.parent() == Some(folder) || path == folder || folder.starts_with(&path) {
            continue;
        }
        if target.exists() {
            eprintln!("{} is not replaced", target.display());
            continue;
        }
        let moved = match std::fs::rename(&path, &target) {
            Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
                copy_tree(&path, &target)
            }
            moved => moved,
        };
        if let Err(error) = moved {
            eprintln!(
                "{} is not moved into {}: {error}",
                path.display(),
                folder.display()
            );
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    if !kind.is_dir() {
        return std::fs::copy(from, to).map(drop);
    }
    std::fs::create_dir(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        copy_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn remember(settings: &Settings, id: &str) {
    if settings.persistent_apps.iter().any(|kept| kept == id) {
        return;
    }
    if let Err(error) = Settings::store("recent-apps", remembered(&settings.recent_apps, id)) {
        eprintln!("the Dock's recent apps are not saved: {error}");
    }
}

fn open_trash() {
    if let Some((fushi, trash)) = DesktopApp::find(FUSHI).zip(trash_directory()) {
        fushi.open(&[trash]);
    }
}

fn empty_trash() {
    if let Some(fushi) = DesktopApp::find(FUSHI) {
        fushi.open_action(&DesktopAction {
            id: "empty-trash".to_owned(),
            ..DesktopAction::default()
        });
    }
}

fn apps_items(kept: bool) -> Vec<MenuItem> {
    let keep = match kept {
        true => tr!("remove-from-dock"),
        false => tr!("keep-in-dock"),
    };
    vec![
        MenuItem::action("keep", keep),
        MenuItem::Separator,
        MenuItem::action("open", tr!("show-apps")),
    ]
}

fn app_items(id: &str, toplevels: &[Toplevel], settings: &Settings) -> Vec<MenuItem> {
    let kept = settings.persistent_apps.iter().any(|kept| kept == id);
    if id == APPS {
        return apps_items(kept);
    }
    let app = DesktopApp::find(id);
    let windows: Vec<MenuItem> = app_windows(toplevels, id)
        .enumerate()
        .map(|(index, toplevel)| {
            let check = match (toplevel.minimized, toplevel.active) {
                (true, _) => CheckState::Minimized,
                (false, true) => CheckState::Checkbox(true),
                (false, false) => CheckState::None,
            };
            MenuItem::action(format!("window:{index}"), toplevel.title()).with_check(check)
        })
        .collect();
    let program = app
        .as_ref()
        .and_then(|app| app.entry.program())
        .and_then(|program| {
            Path::new(&program)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
    let mut recents: Vec<PathBuf> = program
        .map(|program| recent_files(Some(&program), ""))
        .unwrap_or_default()
        .into_iter()
        .take(DOCK_RECENTS)
        .collect();
    if id == FUSHI {
        recents.sort_by_key(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_lowercase())
        });
    }
    let actions = app.map(|app| app.entry.actions).unwrap_or_default();
    app_menu(
        windows,
        &actions,
        &recents,
        kept,
        opens_at_login(id),
        id == FUSHI,
    )
}

fn app_menu(
    windows: Vec<MenuItem>,
    actions: &[DesktopAction],
    recents: &[PathBuf],
    kept: bool,
    at_login: bool,
    fushi: bool,
) -> Vec<MenuItem> {
    let running = fushi || !windows.is_empty();
    let actions = actions
        .iter()
        .filter(|_| running)
        .map(|action| MenuItem::action(format!("action:{}", action.id), action.name.clone()))
        .collect();
    let recents = recents
        .iter()
        .map(|path| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            MenuItem::action(
                format!("recent:{}", path.display()),
                name.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let keep = match kept && !running {
        true => MenuItem::action("keep", tr!("remove-from-dock")),
        false => {
            MenuItem::action("keep", tr!("keep-in-dock")).with_check(CheckState::Checkbox(kept))
        }
    };
    let options = match fushi {
        true => Vec::new(),
        false => vec![MenuItem::submenu(
            tr!("options"),
            vec![
                keep,
                MenuItem::action("login", tr!("open-at-login"))
                    .with_check(CheckState::Checkbox(at_login)),
                MenuItem::action("show", tr!("show-in-fushi")),
            ],
        )],
    };
    let hide = [
        MenuItem::action("all-windows", tr!("show-all-windows")),
        MenuItem::action("hide", tr!("hide")),
        MenuItem::action("hide-others", tr!("hide-others")).with_alternate(true),
    ];
    let quit = [
        MenuItem::action("quit", tr!("quit")),
        MenuItem::action("force-quit", tr!("force-quit")).with_alternate(true),
    ];
    let commands = match (running, fushi) {
        (false, _) => vec![MenuItem::action("open", tr!("open"))],
        (true, true) => hide.into(),
        (true, false) => hide.into_iter().chain(quit).collect(),
    };
    [windows, actions, recents, options, commands]
        .into_iter()
        .filter(|section| !section.is_empty())
        .collect::<Vec<_>>()
        .join(&MenuItem::Separator)
}

fn separator_items(settings: &Settings) -> Vec<MenuItem> {
    let positions = [
        (Orientation::Left, "orientation:left", tr!("left")),
        (
            Orientation::Bottom,
            "orientation:bottom",
            tr!("position-bottom"),
        ),
        (Orientation::Right, "orientation:right", tr!("right")),
    ]
    .map(|(orientation, id, label)| {
        MenuItem::action(id, label)
            .with_check(CheckState::Checkbox(settings.orientation == orientation))
    });
    let effects = [
        (
            MinimizeEffect::Genie,
            "mineffect:genie",
            tr!("genie-effect"),
        ),
        (
            MinimizeEffect::Scale,
            "mineffect:scale",
            tr!("scale-effect"),
        ),
    ]
    .map(|(effect, id, label)| {
        MenuItem::action(id, label)
            .with_check(CheckState::Checkbox(settings.minimize_effect == effect))
    });
    vec![
        MenuItem::action(
            "autohide",
            match settings.autohide {
                true => tr!("turn-hiding-off"),
                false => tr!("turn-hiding-on"),
            },
        ),
        MenuItem::action(
            "magnification",
            match settings.magnification {
                true => tr!("turn-magnification-off"),
                false => tr!("turn-magnification-on"),
            },
        ),
        MenuItem::submenu(tr!("position-on-screen"), positions.into()),
        MenuItem::submenu(tr!("minimize-using"), effects.into()),
        MenuItem::Separator,
        MenuItem::action(DOCK_SETTINGS, tr!("dock-settings")),
    ]
}

pub fn pop_up(
    item: &Item,
    area: Area,
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
    mut open_menu: State<Option<PopupId>>,
) {
    let settings = Settings::load();
    let items = match item {
        Item::App(id) => app_items(id, &toplevels.peek(), &settings),
        Item::Trash => vec![
            MenuItem::action("open", tr!("open")),
            MenuItem::Separator,
            MenuItem::action("empty-trash", tr!("empty-trash")),
        ],
        Item::Folder(folder) => folder_items(folder, &settings),
        Item::Minimized(_) => vec![MenuItem::action("close", tr!("close"))],
        Item::Separator => separator_items(&settings),
        Item::Gap => return,
    };
    let item = item.clone();
    strip.take_keys(true);
    let menu = pop_up_beside(
        items,
        area,
        settings.orientation,
        move |choice: String| choose(&item, &choice, &toplevels.peek(), &strip),
        move || {
            let mut open_menu = open_menu;
            if let Some(mut open) = open_menu.try_write() {
                *open = None;
            }
        },
    );
    open_menu.set(Some(menu));
}

fn pop_up_beside(
    items: Vec<MenuItem>,
    mut area: Area,
    orientation: Orientation,
    on_activate: impl Fn(String) + 'static,
    did_close: impl Fn() + 'static,
) -> PopupId {
    let side = match orientation {
        Orientation::Bottom => {
            area.origin.y -= DOCK_MENU_GAP;
            area.size.height += DOCK_MENU_GAP;
            PopupAnchor::Top
        }
        Orientation::Left => {
            area.size.width += DOCK_MENU_GAP;
            PopupAnchor::Right
        }
        Orientation::Right => {
            area.origin.x -= DOCK_MENU_GAP;
            area.size.width += DOCK_MENU_GAP;
            PopupAnchor::Left
        }
    };
    pop_up_pointing(items, area, side, on_activate, did_close)
}

fn pop_up_pointing(
    items: Vec<MenuItem>,
    control: Area,
    side: PopupAnchor,
    on_activate: impl Into<Callback<String, ()>>,
    did_close: impl Fn() + 'static,
) -> PopupId {
    let on_activate = on_activate.into();
    let palette = dock_metrics(popover_palette(&resolved()));
    let tail = POPOVER.arrow_height;
    let inset = -(DOCK_MENU_RADIUS + POPOVER.arrow_width / 2.0).round() as i32;
    let (band, gravity, offset) = match side {
        PopupAnchor::Top => (
            Gaps::new(0.0, 0.0, tail, 0.0),
            PopupGravity::TopRight,
            (inset, 0),
        ),
        PopupAnchor::Left => (
            Gaps::new(0.0, tail, 0.0, 0.0),
            PopupGravity::BottomLeft,
            (0, inset),
        ),
        PopupAnchor::Right => (
            Gaps::new(0.0, 0.0, 0.0, tail),
            PopupGravity::BottomRight,
            (0, inset),
        ),
        _ => (
            Gaps::new(tail, 0.0, 0.0, 0.0),
            PopupGravity::BottomRight,
            (inset, 0),
        ),
    };
    let size = MenuView::preferred_size(&items, palette);
    let popups = Popups::get();
    let root = Rc::new(Cell::new(None));
    let close_root = {
        let (popups, root) = (popups.clone(), root.clone());
        move || {
            if let Some(id) = root.get() {
                popups.close(id);
            }
        }
    };
    let menu = MenuView::new(items, move |id| on_activate.call(id), close_root)
        .with_popover_metrics()
        .style(dock_metrics);
    let spec = PopupSpec {
        anchor_rect: (
            control.origin.x.round() as i32,
            control.origin.y.round() as i32,
            control.size.width.round() as u32,
            control.size.height.round() as u32,
        ),
        anchor: side,
        gravity,
        offset,
        size: (
            (size.0 + band.horizontal()).ceil() as u32,
            (size.1 + band.vertical()).ceil() as u32,
        ),
        constraint_adjustment: PopupConstraintAdjustment {
            slide_x: true,
            slide_y: true,
            resize_y: true,
            ..PopupConstraintAdjustment::default()
        },
        grab: true,
        sheet: false,
        control_center: false,
        search_suggestions: false,
        on_dismissed: Some(Rc::new(did_close)),
        turn: 0.0,
    };
    let tailed = Tailed {
        band,
        fill: palette.bg,
        menu: AppComponent::new(menu),
    };
    let id = popups.open_popover(
        spec,
        AppComponent::new(tailed),
        PopoverShape::Menu,
        super::popover_metrics(PopoverShape::Menu),
    );
    root.set(Some(id));
    id
}

fn dock_metrics(palette: MenuPalette) -> MenuPalette {
    MenuPalette {
        min_width: DOCK_MENU_MIN_WIDTH,
        leading_width: DOCK_MENU_LEADING_COLUMN,
        ..over_glass(palette)
    }
}

struct Tailed {
    band: Gaps,
    fill: ctdesign::Rgba,
    menu: AppComponent,
}

impl App for Tailed {
    fn render(&self) -> impl IntoElement {
        rect()
            .expanded()
            .background(color(self.fill))
            .padding(self.band)
            .child(self.menu.clone())
    }
}

fn folder_items(folder: &Path, settings: &Settings) -> Vec<MenuItem> {
    let (kept_sort, kept_display, kept_view) = super::folder_options(settings, folder);
    let sorts = [
        (StackSort::Name, "sort:name", tr!("sort-name")),
        (StackSort::Added, "sort:added", tr!("sort-added")),
        (StackSort::Modified, "sort:modified", tr!("sort-modified")),
        (StackSort::Created, "sort:created", tr!("sort-created")),
        (StackSort::Kind, "sort:kind", tr!("sort-kind")),
    ]
    .map(|(sort, id, label)| {
        MenuItem::action(id, label).with_check(CheckState::Checkbox(kept_sort == sort))
    });
    let views = [
        (StackView::Fan, "view:fan", tr!("view-fan")),
        (StackView::Grid, "view:grid", tr!("view-grid")),
        (StackView::List, "view:list", tr!("view-list")),
        (
            StackView::Automatic,
            "view:automatic",
            tr!("view-automatic"),
        ),
    ]
    .map(|(view, id, label)| {
        MenuItem::action(id, label).with_check(CheckState::Checkbox(kept_view == view))
    });
    let displays = [
        (
            StackDisplay::Folder,
            "display:folder",
            tr!("display-folder"),
        ),
        (StackDisplay::Stack, "display:stack", tr!("display-stack")),
    ]
    .map(|(display, id, label)| {
        MenuItem::action(id, label).with_check(CheckState::Checkbox(kept_display == display))
    });
    let options = vec![
        MenuItem::action("remove", tr!("remove-from-dock")),
        MenuItem::action("show", tr!("show-in-fushi")),
    ];
    let name = folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    let section = |title: &'static str, choices: &[MenuItem]| {
        [&[MenuItem::header(title)], choices, &[MenuItem::Separator]].concat()
    };
    [
        section(tr!("sort-by"), &sorts),
        section(tr!("display-as"), &displays),
        section(tr!("view-content-as"), &views),
        vec![
            MenuItem::submenu(tr!("options"), options),
            MenuItem::Separator,
            MenuItem::action(OPEN_FOLDER, tr!("open-named", name = name)),
        ],
    ]
    .concat()
}

fn chosen<T: DeserializeOwned + Default>(name: &str) -> T {
    serde_json::from_value(name.into()).unwrap_or_default()
}

fn choose_for_folder(folder: &Path, choice: &str, settings: &Settings) {
    let mut folders = settings.persistent_others.clone();
    let Some(at) = folders.iter().position(|kept| arrange::is_at(kept, folder)) else {
        return;
    };
    match choice.split_once(':') {
        Some(("sort", sort)) => folders[at].sort = chosen(sort),
        Some(("display", display)) => folders[at].display_as = chosen(display),
        Some(("view", view)) => folders[at].view = chosen(view),
        None if choice == "remove" => drop(folders.remove(at)),
        _ => return,
    }
    if let Err(error) = Settings::store_folders(folders) {
        eprintln!("the Dock's folders are not saved: {error}");
    }
}

fn choose(item: &Item, choice: &str, toplevels: &[Toplevel], strip: &StripHandle) {
    let settings = Settings::load();
    match (item, choice) {
        (Item::Trash, "open") => open_trash(),
        (Item::Trash, "empty-trash") => empty_trash(),
        (Item::Minimized(toplevel), "close") => toplevel.close(),
        (Item::App(id), choice) => choose_for_app(id, choice, toplevels, strip, &settings),
        (Item::Folder(folder), OPEN_FOLDER) => open_from_stack(folder, folder),
        (Item::Folder(folder), "show") => ask_fushi("ShowItems", folder),
        (Item::Folder(folder), choice) => choose_for_folder(folder, choice, &settings),
        (Item::Separator, DOCK_SETTINGS) => settings_pane("desktop-dock"),
        (Item::Separator, choice) => {
            let stored = match choice.split_once(':') {
                Some((key, value)) => Settings::store(key, value),
                None if choice == "autohide" => Settings::store(choice, !settings.autohide),
                None => Settings::store(choice, !settings.magnification),
            };
            if let Err(error) = stored {
                eprintln!("the Dock's settings are not saved: {error}");
            }
        }
        _ => {}
    }
}

fn choose_for_app(
    id: &str,
    choice: &str,
    toplevels: &[Toplevel],
    strip: &StripHandle,
    settings: &Settings,
) {
    let app = DesktopApp::find(id);
    match choice {
        "keep" => {
            let mut kept = settings.persistent_apps.clone();
            match kept.iter().position(|kept| kept == id) {
                Some(index) => {
                    kept.remove(index);
                }
                None => kept.push(id.to_owned()),
            }
            if let Err(error) = Settings::store("persistent-apps", kept) {
                eprintln!("the Dock's apps are not saved: {error}");
            }
        }
        "login" => {
            if let Some(Err(error)) =
                app.map(|app| open_at_login(&app.id, &app.entry.path, !opens_at_login(id)))
            {
                eprintln!("the login items are not saved: {error}");
            }
        }
        "show" => {
            if let (Some(fushi), Some(app)) = (DesktopApp::find(FUSHI), app) {
                fushi.open(&[app.entry.path]);
            }
        }
        "open" => {
            if let Some(app) = app {
                app.open(&[]);
            }
        }
        "all-windows" => match &strip.expansion {
            Some(expansion) => expansion.show_app_windows(id.to_owned()),
            None => app_windows(toplevels, id).for_each(|toplevel| toplevel.activate(&strip.seat)),
        },
        "hide" => hide_app(toplevels, strip.expansion.as_ref(), id),
        "hide-others" => hide_others(toplevels, strip.expansion.as_ref(), id),
        "quit" => app_windows(toplevels, id).for_each(Toplevel::close),
        "force-quit" => {
            if let Some(app) = app {
                app.force_quit();
            }
        }
        choice if choice.starts_with("action:") => {
            let action = app.as_ref().and_then(|app| {
                app.entry
                    .actions
                    .iter()
                    .find(|action| choice.strip_prefix("action:") == Some(action.id.as_str()))
            });
            if let (Some(app), Some(action)) = (&app, action) {
                app.open_action(action);
            }
        }
        choice if choice.starts_with("recent:") => {
            if let (Some(app), Some(path)) = (&app, choice.strip_prefix("recent:")) {
                app.open(&[PathBuf::from(path)]);
            }
        }
        window => {
            let index = window
                .strip_prefix("window:")
                .and_then(|index| index.parse::<usize>().ok());
            if let Some(toplevel) = index.and_then(|index| app_windows(toplevels, id).nth(index)) {
                toplevel.activate(&strip.seat);
            }
        }
    }
}

fn stack_item(path: &Path, sort: StackSort, nested: bool) -> MenuItem {
    let symbol = match path.is_dir() {
        true => Symbol::Folder,
        false => Symbol::Document,
    };
    let icon = super::stack::icon_bytes(path, 32).map_or(MenuIcon::System(symbol), |bytes| {
        MenuIcon::Image(bytes.into())
    });
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    match path.is_dir() && !nested {
        true => MenuItem::submenu(
            name,
            super::stack::entries(path, sort)
                .iter()
                .map(|inner| stack_item(inner, sort, true))
                .collect(),
        ),
        false => MenuItem::action(path.to_string_lossy(), name),
    }
    .with_icon(icon)
}

pub fn open_stack(
    Opened {
        folder,
        entries,
        sort,
        ..
    }: &Opened,
    area: Area,
    strip: StripHandle,
    mut open_menu: State<Option<PopupId>>,
) {
    let mut items: Vec<MenuItem> = entries
        .iter()
        .map(|path| stack_item(path, *sort, false))
        .collect();
    if !items.is_empty() {
        items.push(MenuItem::Separator);
    }
    items.push(
        MenuItem::action(OPEN_FOLDER, tr!("open-in-fushi"))
            .with_icon(MenuIcon::System(Symbol::ArrowshapeTurnUpRightFill)),
    );
    let folder = folder.to_owned();
    strip.take_keys(true);
    let menu = pop_up_beside(
        items,
        area,
        Settings::load().orientation,
        move |choice: String| match choice.as_str() {
            OPEN_FOLDER => open_from_stack(&folder, &folder),
            path => open_from_stack(&folder, Path::new(path)),
        },
        move || {
            let mut open_menu = open_menu;
            if let Some(mut open) = open_menu.try_write() {
                *open = None;
            }
        },
    );
    open_menu.set(Some(menu));
}

const DOCK_RECENTS: usize = 10;
const OPEN_FOLDER: &str = "open-folder";
const DOCK_SETTINGS: &str = "dock-settings";

pub fn open_from_stack(folder: &Path, chosen: &Path) {
    let chosen = folder.join(chosen);
    if let Some(app) = super::stack::launcher(&chosen) {
        return app.open(&[]);
    }
    match (chosen.is_dir(), DesktopApp::find(FUSHI)) {
        (true, Some(fushi)) => fushi.open(&[chosen]),
        (true, None) => {}
        (false, _) => {
            spawn(bk::portal::open_file(chosen, false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[MenuItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                MenuItem::Action { id, .. } => id.clone(),
                MenuItem::Submenu { items, .. } => format!("[{}]", ids(items).join(" ")),
                _ => "-".to_owned(),
            })
            .collect()
    }

    #[test]
    fn a_folder_lists_its_choices_in_sections_of_one_menu_as_macos() {
        let menu = folder_items(Path::new("/a"), &Settings::default());
        assert_eq!(
            ids(&menu),
            [
                "-",
                "sort:name",
                "sort:added",
                "sort:modified",
                "sort:created",
                "sort:kind",
                "-",
                "-",
                "display:folder",
                "display:stack",
                "-",
                "-",
                "view:fan",
                "view:grid",
                "view:list",
                "view:automatic",
                "-",
                "[remove show]",
                "-",
                "open-folder"
            ]
        );
        assert_eq!(chosen::<StackSort>("modified"), StackSort::Modified);
    }

    fn window() -> MenuItem {
        MenuItem::action("window:0", "Window")
    }

    #[test]
    fn a_running_app_lists_windows_actions_recents_options_then_hide_and_quit_with_their_option_variants()
     {
        let actions = [DesktopAction {
            id: "new".into(),
            name: "New Window".into(),
            exec: "app --new".into(),
        }];
        let menu = app_menu(
            vec![window()],
            &actions,
            &[PathBuf::from("/a.txt")],
            true,
            true,
            false,
        );
        assert_eq!(
            ids(&menu),
            [
                "window:0",
                "-",
                "action:new",
                "-",
                "recent:/a.txt",
                "-",
                "[keep login show]",
                "-",
                "all-windows",
                "hide",
                "hide-others",
                "quit",
                "force-quit"
            ]
        );
    }

    #[test]
    fn a_kept_app_that_is_not_running_offers_options_recents_and_open_but_not_its_actions() {
        let actions = [DesktopAction::default()];
        let menu = app_menu(
            Vec::new(),
            &actions,
            &[PathBuf::from("/a")],
            true,
            false,
            false,
        );
        assert_eq!(
            ids(&menu),
            ["recent:/a", "-", "[keep login show]", "-", "open"]
        );
        let MenuItem::Submenu { items, .. } = &menu[2] else {
            panic!("Options is a submenu");
        };
        assert_eq!(items[0].label(), Some(tr!("remove-from-dock")));
        let recent = app_menu(Vec::new(), &[], &[], false, true, false);
        let MenuItem::Submenu { items, .. } = &recent[0] else {
            panic!("Options is a submenu");
        };
        assert_eq!(items[0].label(), Some(tr!("keep-in-dock")));
        assert!(matches!(
            items[1],
            MenuItem::Action {
                check: CheckState::Checkbox(true),
                ..
            }
        ));
    }

    #[test]
    fn fushi_has_no_options_and_no_quit_and_runs_without_windows_as_finder() {
        let menu = app_menu(Vec::new(), &[], &[], true, false, true);
        assert_eq!(ids(&menu), ["all-windows", "hide", "hide-others"]);
    }
}
