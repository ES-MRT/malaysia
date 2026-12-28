mod alerts;
mod editor;
mod field;
mod foot;
mod player;
mod scene;
mod song;
mod status;

pub(crate) use editor::run as edit;
pub(crate) use field::SignIn;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use bk::extension::{
    AppInstance, Connected, Extension, ExtensionHooks, ExtensionRole, InstanceRole, Runtime,
    SurfaceRole,
};
use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use config::{LockScreen, WallpaperSpot};
use design::{LOCK_CLOCK_RADIUS, LOCK_FIELD_VEIL};
use freya_core::elements::image::ImageHandle;
use freya_core::integration::AppComponent;
use freya_engine::prelude::{SkData, SkImage};
use futures_channel::oneshot;
use limitless::client::effects::limitless_effects_v1::limitless_effects_v1::LimitlessEffectsV1;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::{
    LimitlessGlassEffectV1, Style,
};
use torin::prelude::{Area, Point2D, Size2D};
use wayland_client::backend::ObjectId;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::{
    self, ExtSessionLockManagerV1,
};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::{
    self, ExtSessionLockSurfaceV1,
};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::{
    self, ExtSessionLockV1,
};
use zeroize::Zeroizing;

use self::scene::Scene;
use crate::layer::{NO_HOOKS, Shell, Under, open_glass_under};
use crate::menubar::fast_user;
use crate::notifications::view::veil;
use crate::pam;

const INK: Rgba = Rgba::rgb8(255, 255, 255);

static LOCKED: OnceLock<()> = OnceLock::new();

struct Locker;

struct Locking {
    lock: ExtSessionLockV1,
    settings: Rc<LockScreen>,
    account: String,
    sign_in: SignIn,
    globals: GlobalList,
    effects: Option<(LimitlessEffectsV1, WlCompositor)>,
    locked_outputs: Vec<ObjectId>,
}

thread_local! {
    static LOCKING: RefCell<Option<Locking>> = const { RefCell::new(None) };
}

pub fn run() -> Result<(), RunError> {
    let Connected {
        conn,
        mut event_queue,
        runtime: mut rt,
        globals,
    } = Runtime::connect()?;
    let qh = rt.qh.clone();
    let manager: ExtSessionLockManagerV1 = globals
        .bind(&qh, 1..=1, Locker)
        .map_err(|_| RunError::MissingGlobal("ext_session_lock_manager_v1"))?;
    let lock = manager.lock(&qh, Locker);
    let effects = globals.bind(&qh, 7..=8, ()).ok();
    let effects = effects.zip(globals.bind(&qh, 1..=5, Shell).ok());
    if let Some(seat) = &rt.seat_handle {
        status::follow_input_source(seat, &qh);
    }
    rt.extension = Some(Extension {
        state: Box::new(()),
        hooks: ExtensionHooks {
            new_output: |rt, qh, output| lock_on(rt, qh, output),
            ..NO_HOOKS
        },
    });
    let account = fast_user::own();
    LOCKING.with(|locking| {
        *locking.borrow_mut() = Some(Locking {
            sign_in: signing_in(lock.clone(), conn.clone(), account.login),
            lock,
            settings: Rc::new(LockScreen::load()),
            account: account.name,
            globals,
            effects,
            locked_outputs: Vec::new(),
        })
    });
    event_queue
        .roundtrip(&mut rt)
        .map_err(std::io::Error::other)?;
    for output in rt.output.outputs().collect::<Vec<_>>() {
        lock_on(&mut rt, &qh, &output);
    }
    rt.run(conn, event_queue, |_, _| {})
}

fn lock_on(rt: &mut Runtime, qh: &QueueHandle<Runtime>, output: &WlOutput) {
    LOCKING.with(|locking| {
        let mut locking = locking.borrow_mut();
        let Some(locking) = locking.as_mut() else {
            return;
        };
        if locking.locked_outputs.contains(&output.id()) {
            return;
        }
        locking.locked_outputs.push(output.id());
        let surface = rt.compositor.create_surface(qh);
        let lock_surface = locking.lock.get_lock_surface(&surface, output, qh, Locker);
        let effects = locking.effects.as_ref();
        let glass = effects.and_then(|(effects, compositor)| {
            let under = open_glass_under(&locking.globals, compositor, effects, &surface, qh)?;
            let clock = effects.create_glass_effect(&surface, qh, ());
            clock.set_style(Style::Regular);
            clock.set_mask(1);
            Some(Glass { clock, under })
        });
        let connector = rt.output.info(output).and_then(|info| info.name);
        let display = config::display_identity(&connector.unwrap_or_default());
        locking.sign_in.lit.write().insert(display.clone());
        let screen = Locked {
            sign_in: locking.sign_in.clone(),
            scene: Scene {
                settings: locking.settings.clone(),
                display,
                glass,
                account: locking.account.clone(),
                edited: None,
            },
        };
        let app = AppInstance::new(
            &rt.host(),
            surface.id(),
            AppComponent::new(screen),
            1.0,
            (1, 1),
            InstanceRole::Surface,
            |_| {},
        );
        let role = LockRole {
            lock_surface,
            surface: surface.clone(),
        };
        let mut window = rt.surface_window(surface, SurfaceRole::Extension(Box::new(role)), app);
        window.output = Some(output.id());
        rt.surfaces.push(window);
    });
}

fn plate(over_song: bool) -> [Rgba; 2] {
    match over_song {
        true => [LOCK_FIELD_VEIL, INK],
        false => [veil(), Palette::current().label],
    }
}

fn no_time_left() -> bool {
    config::minutes_left() == Some(0)
}

fn unlock(lock: &ExtSessionLockV1, connection: &Connection) -> ! {
    lock.unlock_and_destroy();
    if let Err(error) = connection.flush() {
        eprintln!("the unlock did not reach the compositor: {error}");
    }
    std::process::exit(0)
}

fn signing_in(lock: ExtSessionLockV1, connection: Connection, login: String) -> SignIn {
    let mut field = State::create_global(PasswordField::default());
    let mut shaken = State::create_global(None);
    let submit = move |password: Zeroizing<String>| {
        let (answer, answered) = oneshot::channel();
        let login = login.clone();
        std::thread::spawn(move || answer.send(pam::authenticate(&login, password)));
        let (lock, connection) = (lock.clone(), connection.clone());
        spawn_global(async move {
            if answered.await.unwrap_or(false) && !no_time_left() {
                unlock(&lock, &connection);
            }
            field.write().reset();
            shaken.set(Some(Instant::now()));
        });
    };
    SignIn {
        field,
        shaken,
        song_open: State::create_global(false),
        lit: State::create_global(BTreeSet::new()),
        on_submit: Callback::new(submit),
        takes_keys: true,
    }
}

struct Locked {
    sign_in: SignIn,
    scene: Scene,
}

impl App for Locked {
    fn render(&self) -> impl IntoElement {
        use_provide_context(|| self.sign_in.clone());
        let (mut lit, display) = (self.sign_in.lit, self.scene.display.clone());
        use_drop(move || {
            if let Some(mut lit) = lit.try_write() {
                lit.remove(&display);
            }
        });
        self.scene.clone()
    }
}

#[derive(Clone, PartialEq)]
struct Glass {
    clock: LimitlessGlassEffectV1,
    under: Under,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Panel,
    Pill,
    Field,
    Song,
    Card(usize),
    Banner(String),
}

type Placings = BTreeMap<Piece, (Area, f32)>;

#[derive(Clone)]
struct Shapes {
    glass: Option<Glass>,
    placed: Rc<RefCell<Placings>>,
    masked: Rc<RefCell<Vec<(Area, u32)>>>,
}

fn use_shape(piece: Piece, radius: f32) -> impl Fn(Event<SizedEventData>) + use<> {
    let shapes = use_consume::<Shapes>();
    let (kept, dropped) = (shapes.clone(), piece.clone());
    use_drop(move || kept.place(dropped, None));
    shapes.measure(piece, radius)
}

impl Shapes {
    fn new(glass: Option<Glass>) -> Shapes {
        Shapes {
            glass,
            placed: Rc::default(),
            masked: Rc::default(),
        }
    }

    fn measure(&self, piece: Piece, radius: f32) -> impl Fn(Event<SizedEventData>) + use<> {
        let shapes = self.clone();
        move |event| shapes.place(piece.clone(), Some((event.area, radius)))
    }

    fn place(&self, piece: Piece, shape: Option<(Area, f32)>) {
        let mut placed = self.placed.borrow_mut();
        let before = match shape {
            Some(shape) => placed.insert(piece, shape),
            None => placed.remove(&piece),
        };
        if before != shape {
            self.show_under(&placed);
        }
    }

    fn place_cards(&self, cards: impl Iterator<Item = (usize, (Area, f32))> + Clone) {
        let mut placed = self.placed.borrow_mut();
        let cards = cards.map(|(index, shape)| (Piece::Card(index), shape));
        let shown = placed.range(Piece::Card(0)..=Piece::Card(usize::MAX));
        if shown
            .map(|(piece, shape)| (piece.clone(), *shape))
            .eq(cards.clone())
        {
            return;
        }
        placed.retain(|piece, _| !matches!(piece, Piece::Card(_)));
        placed.extend(cards);
        self.show_under(&placed);
    }

    fn show_under(&self, placed: &Placings) {
        let Some(glass) = &self.glass else {
            return;
        };
        let shapes = placed.values().map(|(area, radius)| {
            let rect = [area.min_x(), area.min_y(), area.width(), area.height()];
            (rect.map(|edge| edge.round() as i32), radius.round() as u32)
        });
        glass.under.glass(&shapes.collect::<Vec<_>>());
        glass.under.commit();
    }

    fn mask(&self, shapes: impl Iterator<Item = (Area, u32)>, [menu, tab]: [Area; 2]) {
        let seen = move |area| outside(area, menu).flat_map(move |part| outside(part, tab));
        let shapes: Vec<_> = shapes
            .flat_map(|(area, radius)| seen(area).map(move |part| (part, radius)))
            .collect();
        let Some(glass) = &self.glass else {
            return;
        };
        if *self.masked.borrow() == shapes {
            return;
        }
        let edges = shapes.iter().flat_map(|(area, _)| outline(*area));
        let edges = edges.flat_map(i32::to_ne_bytes).collect();
        glass.clock.set_shape(LOCK_CLOCK_RADIUS, edges);
        let radii = shapes.iter().flat_map(|(_, radius)| radius.to_ne_bytes());
        glass.clock.set_radii(radii.collect());
        self.masked.replace(shapes);
    }
}

fn outside(area: Area, covered: Area) -> impl Iterator<Item = Area> {
    let hole = covered.round_out().intersection(&area);
    let hole = hole.unwrap_or(Area::new(area.max(), Size2D::zero()));
    let part = |left: f32, top: f32, right: f32, bottom: f32| {
        Area::new(
            Point2D::new(left, top),
            Size2D::new(right - left, bottom - top),
        )
    };
    [
        part(area.min_x(), area.min_y(), area.max_x(), hole.min_y()),
        part(area.min_x(), hole.max_y(), area.max_x(), area.max_y()),
        part(area.min_x(), hole.min_y(), hole.min_x(), hole.max_y()),
        part(hole.max_x(), hole.min_y(), area.max_x(), hole.max_y()),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
}

fn outline(area: Area) -> [i32; 4] {
    let (left, top) = (area.min_x().floor(), area.min_y().floor());
    let (right, bottom) = (area.max_x().ceil(), area.max_y().ceil());
    [left, top, right - left, bottom - top].map(|edge| edge as i32)
}

pub(crate) fn wallpaper_picture() -> Option<ImageHandle> {
    let wallpaper = config::Wallpaper::load_on(&WallpaperSpot::main_display());
    let fallback = std::env::var_os("MALAYSIA_WALLPAPER").map(PathBuf::from);
    let dark = config::appearance().scheme.is_dark();
    let animated = wallpaper.solar().is_some()
        || wallpaper
            .ink()
            .is_some_and(|ink| ink.shown || fallback.is_none());
    let path = match animated {
        true => wallpaper.animated_still(dark)?,
        false => wallpaper.picture.clone().or(fallback)?,
    };
    let bytes = Bytes::from(std::fs::read(path).ok()?);
    let decoded = SkImage::from_encoded(SkData::new_copy(&bytes))?;
    Some(ImageHandle::new(decoded, bytes))
}

#[derive(Debug)]
struct LockRole {
    lock_surface: ExtSessionLockSurfaceV1,
    surface: WlSurface,
}

impl Drop for LockRole {
    fn drop(&mut self) {
        self.lock_surface.destroy();
        self.surface.destroy();
    }
}

impl ExtensionRole for LockRole {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl Dispatch<ExtSessionLockManagerV1, Locker> for Runtime {
    fn event(
        _: &mut Self,
        _: &ExtSessionLockManagerV1,
        _: ext_session_lock_manager_v1::Event,
        _: &Locker,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtSessionLockV1, Locker> for Runtime {
    fn event(
        _: &mut Self,
        lock: &ExtSessionLockV1,
        event: ext_session_lock_v1::Event,
        _: &Locker,
        connection: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_session_lock_v1::Event::Locked => _ = LOCKED.set(()),
            ext_session_lock_v1::Event::Finished if LOCKED.get().is_some() => {
                unlock(lock, connection)
            }
            ext_session_lock_v1::Event::Finished => {
                eprintln!("the compositor refused to lock the session");
                std::process::exit(1)
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, Locker> for Runtime {
    fn event(
        rt: &mut Self,
        lock_surface: &ExtSessionLockSurfaceV1,
        event: ext_session_lock_surface_v1::Event,
        _: &Locker,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = event
        else {
            return;
        };
        lock_surface.ack_configure(serial);
        let Some(window) = rt.surfaces.iter_mut().find(|window| {
            window
                .role
                .as_extension_role::<LockRole>()
                .is_some_and(|role| role.lock_surface == *lock_surface)
        }) else {
            return;
        };
        let scale = window.scale;
        window.configure((width, height), scale);
        window.needs_redraw = true;
        window.draw_after_configure(&rt.compositor, qh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_covers_the_clock_is_cut_out_of_its_glass_and_the_rest_stays() {
        let clock = Area::new(Point2D::new(10.0, 10.0), Size2D::new(100.0, 80.0));
        let cut = |left: f32, top: f32, width: f32, height: f32| {
            let covered = Area::new(Point2D::new(left, top), Size2D::new(width, height));
            outside(clock, covered).collect::<Vec<_>>()
        };
        assert_eq!(outside(clock, Area::zero()).collect::<Vec<_>>(), [clock]);
        assert_eq!(cut(200.0, 0.0, 50.0, 50.0), [clock]);
        assert_eq!(cut(0.0, 0.0, 200.0, 200.0), []);
        let above = Area::new(clock.origin, Size2D::new(100.0, 50.0));
        assert_eq!(cut(0.0, 60.0, 200.0, 200.0), [above]);
        let around = cut(30.0, 30.0, 20.0, 20.0);
        let sizes: f32 = around.iter().map(|part| part.area()).sum();
        assert_eq!((around.len(), sizes), (4, clock.area() - 400.0));
    }
}
