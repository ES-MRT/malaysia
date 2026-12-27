mod alerts;
mod field;
mod foot;
mod status;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use bk::date::CivilDate;
use bk::extension::{
    AppInstance, Connected, Extension, ExtensionHooks, ExtensionRole, InstanceRole, Runtime,
    SurfaceRole,
};
use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use config::WallpaperSpot;
use design::{
    LOCK_BANNER_MARGIN, LOCK_BANNER_TOP, LOCK_BANNER_WIDTH, LOCK_CLOCK_HEIGHT, LOCK_CLOCK_MARGIN,
    LOCK_CLOCK_RADIUS, LOCK_DATE_FONT, LOCK_DATE_INK, LOCK_DATE_RADIUS, LOCK_DATE_TOP,
    LOCK_DATE_TRACKING, LOCK_NAME_FONT, LOCK_NAME_GAP, LOCK_PICTURE, LOCK_PICTURE_GAP,
    LOCK_REFERENCE_HEIGHT, LOCK_STATUS_MARGIN, LOCK_STATUS_TOP, LOCK_TIME_INK,
};
use freya_core::elements::image::ImageHandle;
use freya_core::integration::AppComponent;
use freya_engine::prelude::{SkData, SkImage};
use futures_channel::oneshot;
use limitless::client::effects::limitless_effects_v1::limitless_effects_v1::LimitlessEffectsV1;
use limitless::client::effects::limitless_effects_v1::limitless_glass_effect_v1::{
    LimitlessGlassEffectV1, Style,
};
use services::bus::use_live;
use services::lock_clock::large_clock;
use services::portrait::portrait;
use torin::prelude::{Area, Content, Gaps, Position};
use wayland_client::backend::ObjectId;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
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

use crate::greetings::MASK;
use crate::layer::{NO_HOOKS, Shell, Under, open_glass_under};
use crate::localize::tr;
use crate::menubar::fast_user::{self, Account};
use crate::menubar::{clock, mpris};
use crate::pam;

const INK: Rgba = Rgba::rgb8(255, 255, 255);

static LOCKED: OnceLock<()> = OnceLock::new();

struct Locker;

struct Locking {
    lock: ExtSessionLockV1,
    connection: Connection,
    account: Account,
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
        event_queue,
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
    rt.extension = Some(Extension {
        state: Box::new(()),
        hooks: ExtensionHooks {
            new_output: |rt, qh, output| lock_on(rt, qh, output),
            ..NO_HOOKS
        },
    });
    LOCKING.with(|locking| {
        *locking.borrow_mut() = Some(Locking {
            lock,
            connection: conn.clone(),
            account: fast_user::own(),
            globals,
            effects,
            locked_outputs: Vec::new(),
        })
    });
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
        let screen = LockScreen {
            lock: locking.lock.clone(),
            connection: locking.connection.clone(),
            account: locking.account.clone(),
            glass,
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
        let role = LockRole { lock_surface };
        let mut window = rt.surface_window(surface, SurfaceRole::Extension(Box::new(role)), app);
        window.output = Some(output.id());
        rt.surfaces.push(window);
    });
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

#[derive(Clone)]
struct Glass {
    clock: LimitlessGlassEffectV1,
    under: Under,
}

#[derive(Clone)]
struct LockScreen {
    lock: ExtSessionLockV1,
    connection: Connection,
    account: Account,
    glass: Option<Glass>,
}

impl PartialEq for LockScreen {
    fn eq(&self, other: &Self) -> bool {
        self.lock == other.lock
    }
}

impl App for LockScreen {
    fn render(&self) -> impl IntoElement {
        let glass = self.glass.clone();
        use_provide_context(move || Shapes {
            glass,
            placed: Rc::new(RefCell::new(BTreeMap::new())),
        });
        let glassed = self.glass.as_ref().map(|glass| glass.clock.clone());
        let [date_ink, time_ink] = if glassed.is_some() {
            [MASK; 2]
        } else {
            [LOCK_DATE_INK, LOCK_TIME_INK]
        };
        let screen = *Platform::get().current_window().root_size.read();
        let growth = screen.height / LOCK_REFERENCE_HEIGHT;
        let settings = use_hook(|| Rc::new(config::LockScreen::load()));
        let extras = foot::use_extras(&settings);
        let clock = clock::use_clock();
        let time_is_over = no_time_left();
        let field = use_state(PasswordField::default);
        let shaken = use_state(|| None::<Instant>);
        let playing = use_live();
        let alerted = use_live();
        use_hook(move || {
            playing.start(mpris::watch);
            alerted.start(alerts::watch);
        });
        let (lock, connection, login) = (
            self.lock.clone(),
            self.connection.clone(),
            self.account.login.clone(),
        );
        let submit = move |password: Zeroizing<String>| {
            let (answer, answered) = oneshot::channel();
            let login = login.clone();
            std::thread::spawn(move || answer.send(pam::authenticate(&login, password)));
            let (lock, connection) = (lock.clone(), connection.clone());
            spawn(async move {
                if answered.await.unwrap_or(false) && !no_time_left() {
                    unlock(&lock, &connection);
                }
                let (mut field, mut shaken) = (field, shaken);
                field.write().reset();
                shaken.set(Some(Instant::now()));
            });
        };
        rect()
            .expanded()
            .child(
                rect()
                    .expanded()
                    .content(Content::flex())
                    .padding(Gaps::new(LOCK_DATE_TOP * growth, 0.0, 0.0, 0.0))
                    .cross_align(Alignment::Center)
                    .maybe(settings.show_large_clock, |screen| {
                        let [above, below] = LOCK_CLOCK_MARGIN.map(|margin| margin * growth);
                        let font = LOCK_DATE_FONT.scaled(growth);
                        let written = rect()
                            .cross_align(Alignment::Center)
                            .on_sized(move |event: Event<SizedEventData>| {
                                if let Some(glass) = &glassed {
                                    let [left, top, width, height] = outline(event.area);
                                    let line = font.line_height as i32;
                                    let date = [left, top, width, line];
                                    let clock = [left, top + line, width, height - line];
                                    let edges = [date, clock].concat();
                                    let bytes = |edge: i32| edge.to_ne_bytes();
                                    glass.set_shape(
                                        LOCK_CLOCK_RADIUS,
                                        edges.into_iter().flat_map(bytes).collect(),
                                    );
                                    let radii = [LOCK_DATE_RADIUS, LOCK_CLOCK_RADIUS];
                                    glass.set_radii(radii.map(u32::to_ne_bytes).concat());
                                }
                            })
                            .child(
                                text(date(), font, date_ink)
                                    .letter_spacing(LOCK_DATE_TRACKING * growth),
                            )
                            .child(
                                rect()
                                    .padding(Gaps::new(above, above, below, above))
                                    .maybe_child((*clock.read()).map(|clock| {
                                        large_clock(
                                            clock,
                                            settings.clock_typeface,
                                            settings.clock_weight,
                                            LOCK_CLOCK_HEIGHT * growth,
                                            time_ink,
                                        )
                                    })),
                            );
                        screen.child(written)
                    })
                    .child(rect().height(Size::flex(1.0)))
                    .maybe_child(settings.show_user.then(|| {
                        rect()
                            .cross_align(Alignment::Center)
                            .child(portrait(
                                extras.read().picture.clone(),
                                &self.account.name,
                                LOCK_PICTURE,
                            ))
                            .child(rect().height(Size::px(LOCK_PICTURE_GAP)))
                            .child(text(self.account.name.clone(), LOCK_NAME_FONT, INK))
                            .child(rect().height(Size::px(LOCK_NAME_GAP)))
                    }))
                    .child(field::Field {
                        field,
                        shaken,
                        on_submit: Callback::new(submit),
                    })
                    .child(foot::Foot {
                        settings,
                        extras,
                        time_is_over,
                    }),
            )
            .child(
                rect()
                    .position(
                        Position::new_absolute()
                            .right(LOCK_STATUS_MARGIN)
                            .top(LOCK_STATUS_TOP),
                    )
                    .cross_align(Alignment::End)
                    .child(status::NowPlaying { live: playing }),
            )
            .child(
                rect()
                    .position(
                        Position::new_absolute()
                            .right(LOCK_BANNER_MARGIN)
                            .top(LOCK_BANNER_TOP),
                    )
                    .width(Size::px(LOCK_BANNER_WIDTH))
                    .child(alerts::Banners { live: alerted }),
            )
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Panel,
    Pill,
    Field,
    Banner(String),
}

#[derive(Clone)]
struct Shapes {
    glass: Option<Glass>,
    placed: Rc<RefCell<BTreeMap<Piece, (Area, f32)>>>,
}

impl Shapes {
    fn measure(&self, piece: Piece, radius: f32) -> impl Fn(Event<SizedEventData>) + use<> {
        let shapes = self.clone();
        move |event| shapes.place(piece.clone(), Some((event.area, radius)))
    }

    fn place(&self, piece: Piece, shape: Option<(Area, f32)>) {
        let mut placed = self.placed.borrow_mut();
        let changed = match shape {
            Some(shape) => placed.insert(piece, shape) != Some(shape),
            None => placed.remove(&piece).is_some(),
        };
        let Some(glass) = self.glass.as_ref().filter(|_| changed) else {
            return;
        };
        let shapes = placed.values().map(|(area, radius)| {
            let rect = [area.min_x(), area.min_y(), area.width(), area.height()];
            (rect.map(|edge| edge.round() as i32), radius.round() as u32)
        });
        glass.under.glass(&shapes.collect::<Vec<_>>());
        glass.under.commit();
    }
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

fn date() -> String {
    let today = CivilDate::today();
    let weekday: u32 = today.weekday_from_monday() + 1;
    tr!(
        "lock-date",
        weekday = weekday,
        month = today.month,
        day = today.day
    )
    .to_string()
}

#[derive(Debug)]
struct LockRole {
    lock_surface: ExtSessionLockSurfaceV1,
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
