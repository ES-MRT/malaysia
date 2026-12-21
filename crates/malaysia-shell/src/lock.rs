use std::sync::atomic::{AtomicBool, Ordering};

use bk::date::CivilDate;
use bk::extension::{
    AppInstance, Connected, Extension, ExtensionRole, InstanceRole, Runtime, SurfaceRole,
};
use bk::password::PasswordField;
use bk::platform::RunError;
use bk::prelude::*;
use ctdesign::{BODY, HEADLINE, LARGE_TITLE, TITLE_2};
use freya_core::elements::image::ImageHandle;
use freya_core::integration::AppComponent;
use freya_engine::prelude::{SkData, SkImage};
use futures_channel::oneshot;
use malaysia_config::MenuBar;
use malaysia_design::DESKTOP_BACKGROUND;
use torin::prelude::{Content, Gaps, Position};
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

use crate::layer::NO_HOOKS;
use crate::localize::tr;
use crate::menubar::clock;
use crate::menubar::fast_user::{self, Account};
use crate::pam;

const INK: Rgba = Rgba::rgb8(255, 255, 255);
const TIME_SCALE: f32 = 3.0;
const TOP_MARGIN: f32 = 64.0;
const BOTTOM_MARGIN: f32 = 96.0;
const PICTURE: f32 = 64.0;
const FIELD_WIDTH: f32 = 180.0;

static LOCKED: AtomicBool = AtomicBool::new(false);

struct Locker;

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
    rt.extension = Some(Extension {
        state: Box::new(()),
        hooks: NO_HOOKS,
    });
    let account = fast_user::own();
    for output in rt.output.outputs().collect::<Vec<_>>() {
        let surface = rt.compositor.create_surface(&qh);
        let lock_surface = lock.get_lock_surface(&surface, &output, &qh, Locker);
        let screen = LockScreen {
            lock: lock.clone(),
            connection: conn.clone(),
            account: account.clone(),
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
        let window = rt.surface_window(surface, SurfaceRole::Extension(Box::new(role)), app);
        rt.surfaces.push(window);
    }
    rt.run(conn, event_queue, |_, _| {})
}

fn unlock(lock: &ExtSessionLockV1, connection: &Connection) -> ! {
    lock.unlock_and_destroy();
    if let Err(error) = connection.flush() {
        eprintln!("the unlock did not reach the compositor: {error}");
    }
    std::process::exit(0)
}

#[derive(Clone)]
struct LockScreen {
    lock: ExtSessionLockV1,
    connection: Connection,
    account: Account,
}

impl PartialEq for LockScreen {
    fn eq(&self, other: &Self) -> bool {
        self.lock == other.lock
    }
}

impl App for LockScreen {
    fn render(&self) -> impl IntoElement {
        let clock = clock::use_clock();
        let field = use_state(PasswordField::default);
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
                if answered.await.unwrap_or(false) {
                    unlock(&lock, &connection);
                }
                let mut field = field;
                field.write().reset();
            });
        };
        rect()
            .expanded()
            .content(Content::flex())
            .padding(Gaps::new(TOP_MARGIN, 0.0, BOTTOM_MARGIN, 0.0))
            .cross_align(Alignment::Center)
            .child(wallpaper(0.0, 1.0))
            .child(text(date(), TITLE_2, INK))
            .child(text(
                time_of(*clock.read()),
                Font {
                    weight: HEADLINE.weight,
                    ..LARGE_TITLE.scaled(TIME_SCALE)
                },
                INK,
            ))
            .child(rect().height(Size::flex(1.0)))
            .child(
                rect()
                    .cross_align(Alignment::Center)
                    .spacing(BODY.line_height as f32 / 2.0)
                    .child(
                        Image::system(Symbol::PersonCropCircle)
                            .size(PICTURE)
                            .color(INK),
                    )
                    .child(text(self.account.name.clone(), HEADLINE, INK))
                    .child(
                        SecureField::new(field, tr!("lock-password"))
                            .width(Size::px(FIELD_WIDTH))
                            .auto_focus(true)
                            .on_submit(submit),
                    ),
            )
    }
}

pub(crate) fn wallpaper_picture() -> Option<ImageHandle> {
    let path = malaysia_config::Wallpaper::load()
        .picture
        .or_else(|| std::env::var_os("MALAYSIA_WALLPAPER").map(Into::into))?;
    let bytes = Bytes::from(std::fs::read(path).ok()?);
    let decoded = SkImage::from_encoded(SkData::new_copy(&bytes))?;
    Some(ImageHandle::new(decoded, bytes))
}

pub(crate) fn wallpaper(blur: f32, opacity: f32) -> Element {
    let picture = use_hook(wallpaper_picture);
    rect()
        .position(Position::new_global())
        .layer(-2)
        .opacity(opacity)
        .width(Size::window_percent(100.0))
        .height(Size::window_percent(100.0))
        .background(color(DESKTOP_BACKGROUND))
        .maybe_child(picture.map(|picture| {
            image(picture)
                .expanded()
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .blur(blur)
        }))
        .into_element()
}

fn time_of(clock: Option<(u32, u32)>) -> String {
    clock.map_or_else(String::new, |(hour, minute)| {
        clock::time(hour, minute, MenuBar::load().clock_24_hour)
    })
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
            ext_session_lock_v1::Event::Locked => LOCKED.store(true, Ordering::Relaxed),
            ext_session_lock_v1::Event::Finished if LOCKED.load(Ordering::Relaxed) => {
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
