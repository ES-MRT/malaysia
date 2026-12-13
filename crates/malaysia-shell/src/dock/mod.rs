use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use async_io::Async;
use bk::modifiers::ViewModifiers;
use bk::platform::RunError;
use bk::style::continuous_corner;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctappearance::watch::AppearanceWatch;
use ctappearance::xdg;
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Alignment, Direction, Gaps, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::{App as DesktopApp, FUSHI, place_icon};
use crate::layer::{self, Followed, Strip, StripHandle};
use crate::localize::tr;
use crate::toplevels::Toplevel;

use ctdesign::{
    DOCK_DOT as DOT, DOCK_EDGE_GAP as EDGE_GAP, DOCK_END_PADDING as END_PADDING,
    DOCK_HEIGHT as HEIGHT, DOCK_ICON as ICON, DOCK_RADIUS as RADIUS,
    DOCK_SEPARATOR_LENGTH as SEPARATOR_LENGTH, DOCK_SEPARATOR_SLOT as SEPARATOR_SLOT,
    DOCK_TILE_SIZE as TILE,
};

pub fn run() -> Result<(), RunError> {
    let mut kept = malaysia_config::Dock::load().persistent_apps;
    kept.retain(|id| DesktopApp::find(id).is_some());
    let strip = Strip {
        namespace: "dock",
        anchor: Anchor::Bottom,
        size: size(kept.len()),
        exclusive_zone: (HEIGHT + EDGE_GAP) as i32,
        keyboard: KeyboardInteractivity::None,
        plate: Some((RADIUS as u32, HEIGHT as u32)),
    };
    layer::run(strip, |Followed { toplevels, .. }, strip| {
        AppComponent::new(Dock {
            kept,
            toplevels,
            strip,
        })
    })
}

fn size(apps: usize) -> (u32, u32) {
    let width = 2.0 * END_PADDING + (apps + 1) as f32 * TILE + SEPARATOR_SLOT;
    (width as u32, (HEIGHT + EDGE_GAP) as u32)
}

fn separator(apps: usize) -> [i32; 4] {
    let x = END_PADDING + apps as f32 * TILE + ((SEPARATOR_SLOT - 1.0) / 2.0).floor();
    let y = ((HEIGHT - SEPARATOR_LENGTH) / 2.0).floor();
    [x as i32, y as i32, 1, SEPARATOR_LENGTH as i32]
}

fn slot(apps: usize, index: usize) -> [i32; 4] {
    let x = END_PADDING + (apps + index) as f32 * TILE + SEPARATOR_SLOT + (TILE - ICON) / 2.0;
    let y = (HEIGHT - 2.0 * DOT - ICON) / 2.0;
    [x as i32, y as i32, ICON as i32, ICON as i32]
}

fn shown_apps<'a>(kept: &'a [String], running: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut apps: Vec<&str> = kept.iter().map(String::as_str).collect();
    for id in running {
        if !id.is_empty() && !apps.contains(&id) {
            apps.push(id);
        }
    }
    apps
}

struct Dock {
    kept: Vec<String>,
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
}

impl App for Dock {
    fn render(&self) -> impl IntoElement {
        let toplevels = self.toplevels.read();
        let running = toplevels.iter().map(|toplevel| toplevel.app_id.as_str());
        let apps = shown_apps(&self.kept, running);
        let minimized: Vec<Toplevel> = toplevels
            .iter()
            .filter(|toplevel| toplevel.minimized)
            .cloned()
            .collect();
        let strip = self.strip.clone();
        use_side_effect_with_deps(
            &(apps.len(), minimized.clone()),
            move |(apps, minimized)| {
                strip.resize(size(apps + minimized.len()), &[separator(*apps)]);
                for (index, toplevel) in minimized.iter().enumerate() {
                    toplevel.set_slot(&strip.surface, slot(*apps, index));
                }
            },
        );
        let resolved = resolved();
        let palette = resolved.shell;
        let separator_fill = match resolved.reduce_transparency {
            true => ctdesign::Rgba::TRANSPARENT,
            false => palette.tile,
        };
        let tiles = apps.into_iter().map(|id| {
            AppTile {
                id: id.to_owned(),
                toplevels: self.toplevels,
                strip: self.strip.clone(),
            }
            .into_element()
        });
        rect()
            .a11y_role(AccessibilityRole::Toolbar)
            .width(Size::fill())
            .height(Size::px(HEIGHT))
            .padding(Gaps::new_symmetric(0.0, END_PADDING))
            .corner_radius(continuous_corner(RADIUS))
            .background(color(palette.dock))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .children(tiles)
            .child(
                rect()
                    .width(Size::px(SEPARATOR_SLOT))
                    .height(Size::fill())
                    .center()
                    .child(
                        rect()
                            .width(Size::px(1.0))
                            .height(Size::px(SEPARATOR_LENGTH))
                            .background(color(separator_fill)),
                    ),
            )
            .children(minimized.into_iter().map(|toplevel| {
                MinimizedTile {
                    title: toplevel.title(),
                    toplevel,
                    strip: self.strip.clone(),
                }
                .into_element()
            }))
            .child(TrashTile)
    }
}

#[derive(PartialEq)]
struct AppTile {
    id: String,
    toplevels: State<Vec<Toplevel>>,
    strip: StripHandle,
}

impl Component for AppTile {
    fn render(&self) -> impl IntoElement {
        let (app, icon) = use_hook(|| {
            let app = DesktopApp::find(&self.id);
            let icon = app.as_ref().and_then(|app| {
                app.icon_document()
                    .map(Image::contents_of_file)
                    .or_else(|| app.icon().map(Image::data))
            });
            (Rc::new(app), icon)
        });
        let name = app
            .as_ref()
            .as_ref()
            .map_or(&self.id, |app| &app.name)
            .clone();
        let icon = match icon {
            Some(icon) => icon.size(ICON).app_icon(),
            None => Image::system(Symbol::QuestionMark).size(ICON / 2.0),
        };
        let running = self.id == FUSHI
            || self
                .toplevels
                .read()
                .iter()
                .any(|toplevel| toplevel.app_id == self.id);
        let (id, toplevels, seat) = (self.id.clone(), self.toplevels, self.strip.seat.clone());
        tile(name, icon, running).on_press(move |_| {
            let toplevels = toplevels.peek();
            let latest = toplevels
                .iter()
                .filter(|toplevel| toplevel.app_id == id)
                .max_by_key(|toplevel| toplevel.last_active);
            match (latest, app.as_ref()) {
                (Some(toplevel), _) => toplevel.activate(&seat),
                (None, Some(app)) => app.open(&[]),
                (None, None) => {}
            }
        })
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.id)
    }
}

#[derive(PartialEq)]
struct MinimizedTile {
    title: String,
    toplevel: Toplevel,
    strip: StripHandle,
}

impl Component for MinimizedTile {
    fn render(&self) -> impl IntoElement {
        let picture = rect().width(Size::px(ICON)).height(Size::px(ICON));
        let (toplevel, seat) = (self.toplevel.clone(), self.strip.seat.clone());
        tile(self.title.clone(), picture, false).on_press(move |_| toplevel.activate(&seat))
    }
}

#[derive(PartialEq)]
struct TrashTile;

impl Component for TrashTile {
    fn render(&self) -> impl IntoElement {
        let trash = xdg::data_home().map(|data| data.join("Trash/files"));
        let full = use_state(|| trash.as_deref().is_some_and(has_files));
        let icons = use_hook(|| Rc::new([place_icon("user-trash"), place_icon("user-trash-full")]));
        use_hook(|| {
            if let Some(trash) = trash.clone() {
                spawn(async move {
                    if let Err(error) = follow_trash(trash, full).await {
                        eprintln!("the Trash is not followed: {error}");
                    }
                });
            }
        });
        let icon = match &icons[*full.read() as usize] {
            Some(path) => Image::contents_of_file(path).size(ICON),
            None => Image::system(Symbol::Trash)
                .size(ICON / 2.0)
                .color(resolved().shell.text),
        };
        tile(tr!("trash").to_owned(), icon, false).on_press(move |_| {
            if let Some((fushi, trash)) = DesktopApp::find(FUSHI).zip(trash.clone()) {
                fushi.open(&[trash]);
            }
        })
    }
}

fn has_files(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

async fn follow_trash(trash: PathBuf, mut full: State<bool>) -> io::Result<()> {
    let mut watch = AppearanceWatch::new()?;
    watch.watch_app_folder(&trash)?;
    let changes = Async::new(watch.as_fd().try_clone_to_owned()?)?;
    loop {
        changes.readable().await?;
        watch.drain()?;
        full.set_if_modified(has_files(&trash));
    }
}

fn tile(name: String, icon: impl IntoElement, running: bool) -> Rect {
    let dot = rect()
        .width(Size::px(DOT))
        .height(Size::px(DOT))
        .corner_radius(DOT / 2.0);
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(name.clone())
        .width(Size::px(TILE))
        .height(Size::fill())
        .cross_align(Alignment::Center)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(HEIGHT - 2.0 * DOT))
                .center()
                .child(icon),
        )
        .child(if running {
            dot.background(color(resolved().shell.text))
        } else {
            dot
        })
        .help(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_apps_keep_their_place_and_each_other_running_app_follows_once() {
        let kept = ["files".to_owned(), "terminal".to_owned()];
        let running = ["mail", "terminal", "", "mail"];
        assert_eq!(
            shown_apps(&kept, running.into_iter()),
            ["files", "terminal", "mail"]
        );
    }
}
