mod arrange;
mod bound;
mod gallery;
mod handles;
mod pages;
mod plan;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::Rc;

use bk::gesture::{DragGesture, DragValue, Point};
use bk::platform::RunError;
use bk::prelude::*;
use config::{
    LockCustom, LockDisplay, LockScreen, Wallpaper, Widget, display_identity, lock_displays,
};
use freya_core::integration::AppComponent;
use services::lock_layout::{Placed, PlacedPlayer};
use torin::prelude::{Area, Point2D, Vector2D};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer as Shelf;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use self::arrange::Bar;
use self::gallery::Gallery;
use self::handles::{Handles, Piece};
use super::Glass;
use super::scene::{Edited, Scene};

use crate::shared::base::account;
use crate::shared::base::layer::{self, Strip, StripHandle};
use crate::shared::edit::App as WidgetsApp;

pub(crate) fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "lock-editor",
        layer: Shelf::Overlay,
        anchor: Anchor::all(),
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
        glass: true,
    };
    let folder = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    let only_one = File::create(PathBuf::from(folder).join("malaysia-lock-editor"))?;
    if only_one.try_lock().is_err() {
        return Ok(());
    }
    let account = account::own().name;
    let shared = OnceCell::new();
    layer::run_on_every_output(strip, move |_, strip| {
        AppComponent::new(Screen {
            desk: *shared.get_or_init(Desk::open),
            display: display_identity(&strip.display),
            account: account.clone(),
            strip,
        })
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Clock,
    Wallpaper,
    Shown,
    Widgets,
    Song,
    All,
    Of(WidgetsApp),
}

struct Held {
    custom: LockCustom,
    placed: Placed,
    player: Option<PlacedPlayer>,
}

#[derive(Clone)]
enum Grab {
    Free,
    Held(Rc<Held>),
    Cancelled,
}

#[derive(Clone, Copy, PartialEq)]
struct Lifted {
    widget: Widget,
    start: Point2D,
    by: Vector2D,
}

#[derive(Clone, Copy, PartialEq)]
struct Desk {
    opened: State<LockScreen>,
    same_wallpaper: State<bool>,
    draft: State<LockScreen>,
    failed: State<bool>,
    grab: State<Grab>,
    held: State<Option<usize>>,
    chosen: State<Option<Piece>>,
    page: State<Page>,
    query: State<String>,
    fonts: State<Vec<String>>,
    lowered: State<bool>,
    away: State<(f32, f32)>,
    screens: State<BTreeMap<String, Size2D>>,
    unplugged: State<BTreeSet<String>>,
}

impl Desk {
    fn open() -> Desk {
        let opened = LockScreen::load();
        let draft = LockScreen {
            customized: true,
            ..opened.clone()
        };
        Desk {
            opened: State::create_global(opened),
            same_wallpaper: State::create_global(!Wallpaper::has_own_on_lock()),
            draft: State::create_global(draft),
            failed: State::create_global(false),
            grab: State::create_global(Grab::Free),
            held: State::create_global(None),
            chosen: State::create_global(None),
            page: State::create_global(Page::All),
            query: State::create_global(String::new()),
            fonts: State::create_global(Vec::new()),
            lowered: State::create_global(false),
            away: State::create_global((0.0, 0.0)),
            screens: State::create_global(BTreeMap::new()),
            unplugged: State::create_global(BTreeSet::new()),
        }
    }

    fn change(mut self, edit: impl FnOnce(&mut LockScreen)) {
        edit(&mut self.draft.write());
    }

    fn customize(self, edit: impl FnOnce(&mut LockCustom)) {
        self.change(|draft| edit(&mut draft.custom));
    }

    fn is_held(self) -> bool {
        matches!(*self.grab.read(), Grab::Held(_))
    }

    fn save(mut self) -> bool {
        let own = !*self.same_wallpaper.peek();
        let wallpaper = match own == Wallpaper::has_own_on_lock() {
            true => Ok(()),
            false => Wallpaper::store_own_on_lock(own),
        };
        let saved = wallpaper.and_then(|()| self.draft.peek().store_look(&self.opened.peek()));
        if let Err(error) = &saved {
            eprintln!("the lock screen was not saved: {error}");
        }
        self.failed.set_if_modified(saved.is_err());
        saved.is_ok()
    }

    fn finish(self) {
        if self.save() {
            std::process::exit(0);
        }
    }

    fn cancel(self) {
        std::process::exit(0);
    }

    fn escape(mut self) {
        let grab = self.grab.peek().clone();
        let searching = !self.query.peek().is_empty();
        match grab {
            Grab::Held(held) => {
                self.customize(|custom| *custom = held.custom.clone());
                self.held.set(None);
                self.grab.set(Grab::Cancelled);
            }
            _ if searching => self.query.set(String::new()),
            _ => self.cancel(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Stage {
    desk: Desk,
    screen: State<Size2D>,
    placed: State<Placed>,
    player: State<Option<PlacedPlayer>>,
    covered: State<[Area; 2]>,
    lifted: State<Option<Lifted>>,
    guides: State<[Option<f32>; 2]>,
    span: State<Vec<String>>,
    index: usize,
    has_gallery: bool,
}

impl Deref for Stage {
    type Target = Desk;

    fn deref(&self) -> &Desk {
        &self.desk
    }
}

impl Stage {
    fn snapshot(self) -> Held {
        Held {
            custom: self.draft.peek().custom.clone(),
            placed: self.placed.peek().clone(),
            player: self.player.peek().clone(),
        }
    }

    fn grabbed(mut self) -> Option<Rc<Held>> {
        let grab = self.grab.peek().clone();
        match grab {
            Grab::Held(held) => Some(held),
            Grab::Cancelled => None,
            Grab::Free => {
                let held = Rc::new(self.snapshot());
                self.desk.grab.set(Grab::Held(held.clone()));
                Some(held)
            }
        }
    }

    fn let_go(mut self) -> Option<Rc<Held>> {
        let grab = self.grab.peek().clone();
        self.desk.grab.set(Grab::Free);
        self.desk.held.set_if_modified(None);
        self.lifted.set_if_modified(None);
        self.guides.set_if_modified([None; 2]);
        match grab {
            Grab::Held(held) => Some(held),
            _ => None,
        }
    }

    fn drag(
        self,
        moved: impl Fn(&Held, Point) + 'static,
        dropped: impl Fn(&Held) + 'static,
    ) -> DragGesture {
        let follow = Rc::new(move |value: DragValue| {
            if let Some(held) = self.grabbed() {
                moved(&held, value.translation);
            }
        });
        let last = follow.clone();
        DragGesture::new()
            .on_changed(move |value| follow(value))
            .on_ended(move |value| {
                last(value);
                if let Some(held) = self.let_go() {
                    dropped(&held);
                }
            })
    }
}

fn hosts_gallery(
    all: &[String],
    display: &String,
    custom: &LockCustom,
    unplugged: &BTreeSet<String>,
) -> bool {
    let plugged = || all.iter().filter(|name| !unplugged.contains(*name));
    let shows_it = |name: &&String| {
        let place = all.iter().position(|known| known == *name);
        match custom.shown_at(place.unwrap_or_default(), all) {
            LockDisplay::OverSong => true,
            LockDisplay::LikeMain => all.first() == Some(name),
            _ => false,
        }
    };
    let host = plugged().find(shows_it).or(plugged().next());
    host == Some(display) || plugged().all(|name| name != display)
}

#[derive(PartialEq)]
struct Screen {
    desk: Desk,
    display: String,
    account: String,
    strip: StripHandle,
}

impl App for Screen {
    fn render(&self) -> impl IntoElement {
        let mut desk = self.desk;
        let glass = use_hook(|| {
            self.strip.raise_backdrop();
            let glass = self.strip.masked_glass();
            glass.map(|(clock, under)| Glass { clock, under })
        });
        let shown = use_hook(|| desk.draft.peek().custom.shown_on(&self.display));
        let shows_player = shown.plays();
        use_hook(|| {
            desk.unplugged.write().remove(&self.display);
        });
        let display = self.display.clone();
        let has_gallery = use_memo(move || {
            let custom = &desk.draft.peek().custom;
            hosts_gallery(&lock_displays(), &display, custom, &desk.unplugged.read())
        });
        let display = self.display.clone();
        use_drop(move || {
            desk.unplugged.write().insert(display);
            desk.grab.set(Grab::Free);
            desk.held.set(None);
        });
        let is_editable = !matches!(shown, LockDisplay::Clock | LockDisplay::Wallpaper);
        let span = use_state(|| desk.draft.peek().custom.player_span(&self.display));
        let index = span.peek().iter().position(|name| *name == self.display);
        let has_bar = shows_player && {
            let (span, unplugged) = (span.read(), desk.unplugged.read());
            span.iter().find(|name| !unplugged.contains(*name)) == Some(&self.display)
        };
        let stage = Stage {
            desk,
            screen: use_state(Size2D::default),
            placed: use_state(Placed::default),
            player: use_state(|| None),
            covered: use_state(Default::default),
            lifted: use_state(|| None),
            guides: use_state(|| [None; 2]),
            span,
            index: index.unwrap_or_default(),
            has_gallery: *has_gallery.read() && !shows_player,
        };
        let scene = Scene {
            settings: Rc::new(desk.draft.read().clone()),
            display: self.display.clone(),
            glass,
            account: self.account.clone(),
            edited: Some(Edited {
                placed: stage.placed,
                player: stage.player,
                covered: stage.covered,
                held: desk.held,
            }),
        };
        let (mut screen, display) = (stage.screen, self.display.clone());
        let is_sized = !screen.read().is_empty();
        rect()
            .expanded()
            .on_sized(move |event: Event<SizedEventData>| {
                if *screen.peek() != event.area.size {
                    screen.set(event.area.size);
                    let mut screens = desk.screens.write();
                    screens.insert(display.clone(), event.area.size);
                }
            })
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    desk.escape();
                }
            })
            .child(scene)
            .maybe_child(is_editable.then_some(Handles {
                stage,
                shows_player,
            }))
            .maybe_child(has_bar.then(|| Bar {
                stage,
                strip: self.strip.clone(),
            }))
            .maybe_child((stage.has_gallery && is_sized).then(|| Gallery {
                stage,
                strip: self.strip.clone(),
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_opens_on_the_first_plugged_display_that_shows_the_clock_and_widgets() {
        let all = ["main", "side", "far"].map(str::to_owned);
        let hosts = |shown: &[(usize, LockDisplay)], unplugged: &[usize]| {
            let custom = LockCustom {
                displays: shown
                    .iter()
                    .map(|(at, look)| (all[*at].clone(), *look))
                    .collect(),
                ..LockCustom::default()
            };
            let unplugged = unplugged.iter().map(|at| all[*at].clone()).collect();
            all.clone()
                .map(|display| hosts_gallery(&all, &display, &custom, &unplugged))
        };
        assert_eq!(hosts(&[], &[]), [true, false, false]);
        assert_eq!(hosts(&[], &[0]), [true, true, false]);
        let song = [(0, LockDisplay::Player), (2, LockDisplay::OverSong)];
        assert_eq!(hosts(&song, &[]), [false, false, true]);
        assert_eq!(hosts(&song, &[2]), [true, false, true]);
        let stranger = "new".to_owned();
        assert!(hosts_gallery(
            &all,
            &stranger,
            &LockCustom::default(),
            &BTreeSet::new()
        ));
    }
}
