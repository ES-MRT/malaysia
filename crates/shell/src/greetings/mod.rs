mod account;
mod colors;
mod handwriting;
mod old_disk;
mod pairing;
mod person;
mod region;
pub mod restore;
mod route;
mod setup;
mod transfer;
mod wifi;

use std::borrow::Cow;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use bk::app::Shortcut;
use bk::choices::ChoiceCards;
use bk::patterns::language::write_language;
use bk::platform::{RunError, Timers};
use bk::prelude::*;
use bk::style::text;
use bk::styles::{
    Animation, ChoiceCardsStyle, CornerStyle, ShadowStyle, Shape, SheetStyle, SliderStyle,
    StateValue, TableStyle,
};
use bk::theme::use_appearance;
use bk::views::feedback::Alert;
use config::{Accessibility, Address, AgeRange, POINTER_SIZE, Person, Privacy};
use ctappearance::{ColorScheme, load_appearance, replace_file};
use ctdesign::{Rgba, TEXT_SIZES};
use design::{
    DESKTOP_BACKGROUND, GREETINGS_ACCESS_TILE, GREETINGS_ACCESS_TILE_FONT,
    GREETINGS_ACCESS_TILE_GAP, GREETINGS_ACCESS_TILE_LABEL_GAP, GREETINGS_ACCESS_TILE_RADIUS,
    GREETINGS_ACCESS_TILE_SHADOW, GREETINGS_ACCESS_TILE_SHADOW_BLUR, GREETINGS_ACCESS_TILE_SYMBOL,
    GREETINGS_ACCESS_TILE_SYMBOL_TOP, GREETINGS_AGE_SYMBOL, GREETINGS_ARROW,
    GREETINGS_ARROW_BOTTOM, GREETINGS_ARROW_INSET, GREETINGS_BACK_CHEVRON, GREETINGS_BUTTON_GAP,
    GREETINGS_BUTTON_HEIGHT, GREETINGS_BUTTON_WIDTH, GREETINGS_COLORS_TOP, GREETINGS_COLUMN_SYMBOL,
    GREETINGS_COLUMN_SYMBOL_TOP, GREETINGS_COLUMN_TITLE_GAP, GREETINGS_COLUMN_TITLE_TOP,
    GREETINGS_COLUMN_WIDTH, GREETINGS_CONTENT_GAP, GREETINGS_GLASS_BAR, GREETINGS_GLASS_FOOTER,
    GREETINGS_GLASS_FOOTER_INSET, GREETINGS_GLASS_FOOTER_TOP, GREETINGS_GLASS_GROUPS,
    GREETINGS_GLASS_ICON, GREETINGS_GLASS_INSET, GREETINGS_GLASS_PHOTO_HEIGHT,
    GREETINGS_GLASS_PHOTO_SCALE, GREETINGS_GLASS_PREVIEW_HEIGHT, GREETINGS_GLASS_RADIUS,
    GREETINGS_GLASS_SLIDER_GAP, GREETINGS_GLASS_SLIDER_WIDTH, GREETINGS_GLASS_TRACK,
    GREETINGS_GLASS_TRACK_OPACITY, GREETINGS_HEIGHT, GREETINGS_HELLO_CHANGE_MS,
    GREETINGS_HELLO_FADE_MS, GREETINGS_HELLO_LABEL_LEAD_MS, GREETINGS_HELLO_LINE_WIDTH,
    GREETINGS_HELLO_LOWER, GREETINGS_HELLO_WORD_MS, GREETINGS_HELLO_WRITE_MS,
    GREETINGS_HELLO_X_HEIGHT, GREETINGS_HELLO_ZOOM, GREETINGS_HELLO_ZOOM_MS, GREETINGS_LIST_HEIGHT,
    GREETINGS_LIST_WIDTH, GREETINGS_NEXT_INSET, GREETINGS_RADIUS, GREETINGS_START_BOTTOM,
    GREETINGS_START_HEIGHT, GREETINGS_START_PADDING_X, GREETINGS_START_WEIGHT, GREETINGS_SYMBOL,
    GREETINGS_SYMBOL_INK, GREETINGS_SYMBOL_TOP, GREETINGS_TERMS_HEIGHT, GREETINGS_TERMS_INDENT,
    GREETINGS_THUMBNAIL_CAPTION_GAP, GREETINGS_THUMBNAIL_CLOSE, GREETINGS_THUMBNAIL_DARK_CONTENT,
    GREETINGS_THUMBNAIL_DARK_DOCK, GREETINGS_THUMBNAIL_DARK_ICON, GREETINGS_THUMBNAIL_DARK_ROW,
    GREETINGS_THUMBNAIL_DARK_SIDEBAR, GREETINGS_THUMBNAIL_DOCK, GREETINGS_THUMBNAIL_DOCK_GAP,
    GREETINGS_THUMBNAIL_DOCK_INSET, GREETINGS_THUMBNAIL_DOCK_RADIUS, GREETINGS_THUMBNAIL_GAP,
    GREETINGS_THUMBNAIL_HALF_INSET, GREETINGS_THUMBNAIL_HEIGHT, GREETINGS_THUMBNAIL_ICON,
    GREETINGS_THUMBNAIL_ICON_PITCH, GREETINGS_THUMBNAIL_ICON_RADIUS, GREETINGS_THUMBNAIL_LIGHT,
    GREETINGS_THUMBNAIL_LIGHT_CONTENT, GREETINGS_THUMBNAIL_LIGHT_DOCK,
    GREETINGS_THUMBNAIL_LIGHT_ICON, GREETINGS_THUMBNAIL_LIGHT_INSET,
    GREETINGS_THUMBNAIL_LIGHT_PITCH, GREETINGS_THUMBNAIL_LIGHT_ROW,
    GREETINGS_THUMBNAIL_LIGHT_SIDEBAR, GREETINGS_THUMBNAIL_MINIMIZE, GREETINGS_THUMBNAIL_ROW,
    GREETINGS_THUMBNAIL_ROW_INSET, GREETINGS_THUMBNAIL_SEPARATOR_PITCH,
    GREETINGS_THUMBNAIL_SIDEBAR, GREETINGS_THUMBNAIL_TOP, GREETINGS_THUMBNAIL_WIDTH,
    GREETINGS_THUMBNAIL_WINDOW, GREETINGS_THUMBNAIL_WINDOW_RADIUS, GREETINGS_THUMBNAIL_WINDOW_TOP,
    GREETINGS_THUMBNAIL_ZOOM, GREETINGS_TIME_ZONE_LIST_HEIGHT, GREETINGS_TIME_ZONE_WIDTH,
    GREETINGS_TITLE_GAP, GREETINGS_WELCOME_LINE_GAP, GREETINGS_WELCOME_LINE_WIDTH,
    GREETINGS_WELCOME_LOWER, GREETINGS_WELCOME_X_HEIGHT, GREETINGS_WIDTH, MENUBAR_DARK_INK_ABOVE,
    MENUBAR_INK_OVER_DARK, MENUBAR_INK_OVER_LIGHT,
};
use freya_core::elements::image::ImageHandle;
use freya_core::integration::AppComponent;
use people::{Face, PicturePicker, Saving, save_picture, spinner};
use services::accounts::{self, User, has_login_screen, own};
use services::bus::{Feed, Live, use_live};
use services::computer::runs_nixos;
use services::timedate;
use torin::prelude::{Gaps, Position};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use account::{Fields, NewAccount, nixos_of, simulated_user, use_new_account};
use colors::{Colors, ColorsStep, use_colors};
use handwriting::Handwriting;
use pairing::Pairing;
use person::NO_ADDRESS;
use region::{Place, use_place};
use route::{Facts, Route, Step, after, before};
use setup::{Home, Setup, use_setup};
use transfer::{Transfer, use_transfer};
use wifi::{Asked, JoinSheet, Networks, Wifi, use_wifi};

use crate::greetings::restore::Restore;
use crate::localize::tr;
use crate::shared::base::apps::FUSHI;
use crate::shared::base::layer::{self, Strip, StripHandle};
use crate::shared::base::power::{Power, run_in_background};
use crate::shared::base::thumbnails::wallpaper_picture;
use crate::shared::look::glyph::MALAYSIA;
use crate::shared::orders::GREETINGS;

const HELLOS: [(&str, &str); 15] = [
    ("hello", "en"),
    ("hola", "es"),
    ("bonjour", "fr"),
    ("hallo", "de"),
    ("ciao", "it"),
    ("olá", "pt"),
    ("hej", "sv"),
    ("привет", "ru"),
    ("γεια σου", "el"),
    ("merhaba", "tr"),
    ("こんにちは", "ja"),
    ("안녕하세요", "ko"),
    ("你好", "zh"),
    ("مرحبا", "ar"),
    ("नमस्ते", "hi"),
];
const LANGUAGES: [(&str, &str); 2] = [("es", "Español"), ("en", "English")];
const PREVIEW: &str = "--preview";
const AFTER_LANGUAGE: &str = "--after-language";
const SIMULATE: &str = "--simulate";
const TRANSFER: &str = "--transfer";
const AS: &str = "--as=";
const PLAN: &str = "malaysia/bring.json";
const OWNER_ONLY: u32 = 0o600;
const SIMULATED_ZONES: [&str; 6] = [
    "America/Mexico_City",
    "America/New_York",
    "Asia/Kuala_Lumpur",
    "Asia/Tokyo",
    "Europe/London",
    "Europe/Madrid",
];
const WHITE: Rgba = Rgba::rgb8(255, 255, 255);
const GLOBE: &[u8] = include_bytes!("globe.svg");
const LOCATION: &[u8] = include_bytes!("location.svg");
const GLASS_SCENE: &[u8] = include_bytes!("glass-scene.svg");

const CATEGORY_SYMBOLS: [Option<&[u8]>; 4] = [
    None,
    Some(include_bytes!("hand.svg")),
    Some(include_bytes!("ear.svg")),
    Some(include_bytes!("head.svg")),
];

const VISION: usize = 0;
const COGNITION: usize = 3;

fn category_text(index: usize) -> (&'static str, &'static str) {
    match index {
        VISION => (tr!("greetings-vision"), tr!("greetings-vision-detail")),
        1 => (tr!("greetings-motor"), tr!("greetings-motor-detail")),
        2 => (tr!("greetings-hearing"), tr!("greetings-hearing-detail")),
        _ => (
            tr!("greetings-cognition"),
            tr!("greetings-cognition-detail"),
        ),
    }
}
const LICENSE: &str = include_str!("../../../../LICENSE");

pub fn run(arguments: &[String]) -> Result<(), RunError> {
    let preview = arguments.iter().any(|argument| argument == PREVIEW);
    let simulate = preview && arguments.iter().any(|argument| argument == SIMULATE);
    let transfers = arguments.iter().any(|argument| argument == TRANSFER);
    let has_nothing_to_do = match transfers {
        true => !simulate && transfer::fushi().is_none(),
        false => !preview && done_mark().exists(),
    };
    if has_nothing_to_do {
        return Ok(());
    }
    let named = arguments
        .iter()
        .find_map(|argument| Route::named(argument.strip_prefix(AS)?))
        .filter(|_| preview);
    let nixos = runs_nixos();
    let route = match transfers {
        true => Route::Transfer,
        false => named.unwrap_or_else(route::detect),
    };
    let kept_home = route == Route::Owner && setup::kept_home();
    let facts = Facts {
        route,
        nixos: simulate || nixos,
        unpaired: simulate || pairing::is_needed(),
        asks_country: simulate || !nixos && !services::locale::installed().is_empty(),
        asks_time_zone: simulate || !(nixos && services::nixos::declares_time_zone()),
        copier: (simulate || transfer::fushi().is_some()) && !kept_home,
        wifi_needed: false,
        account_known: false,
        copies: true,
        asks_whose: false,
    };
    let first = facts.first(arguments.iter().any(|argument| argument == AFTER_LANGUAGE));
    let owned = async_io::block_on(async {
        bk::extension::connection()
            .await?
            .request_name(GREETINGS)
            .await
    });
    if let Err(error) = owned {
        eprintln!("greetings: the menu bar will not know it runs: {error}");
    }
    let strip = Strip {
        namespace: "greetings",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
        glass: true,
    };
    layer::run(strip, move |_, strip| {
        AppComponent::new(Greetings {
            preview,
            simulate,
            facts,
            first,
            strip,
        })
    })
}

fn done_mark() -> PathBuf {
    config::state_home().join("malaysia/greetings-done")
}

fn finish(choices: Choices) -> ! {
    if !choices.preview {
        let mark = done_mark();
        let marked = mark
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&mark, ""));
        if let Err(error) = marked {
            eprintln!("greetings could not mark {}: {error}", mark.display());
        }
        if let Err(error) = leave(choices.restore(), choices.transfer) {
            eprintln!("greetings did not start what comes after it: {error}");
        }
    }
    std::process::exit(0)
}

fn leave(restore: Restore, transfer: Transfer) -> io::Result<()> {
    let then = match restore.gives_lines() {
        true => Some(tr!("restore-see-lines")),
        false => (!restore.is_empty()).then(|| tr!("restore-install-apps")),
    };
    if then.is_some() {
        restore.store()?;
    }
    if let Some(plan) = transfer.plan(then) {
        let file = config::state_home().join(PLAN);
        replace_file(&file, &serde_json::to_vec(&plan)?, OWNER_ONLY)?;
        let mut fushi = transfer::fushi().ok_or(io::ErrorKind::NotFound)?;
        simple::launch::spawn(fushi.arg("--bring").arg(file), FUSHI, None)?;
    } else if then.is_some() {
        let mut window = Command::new(std::env::current_exe()?);
        simple::launch::spawn(window.arg("restore"), restore::APP_ID, None)?;
    }
    Ok(())
}

fn restart_in(language: &str) {
    let failed = std::env::current_exe().map_or_else(
        |error| error,
        |exe| {
            Command::new(exe)
                .args(
                    std::env::args_os()
                        .skip(1)
                        .filter(|each| each != AFTER_LANGUAGE),
                )
                .arg(AFTER_LANGUAGE)
                .env("LC_ALL", language)
                .exec()
        },
    );
    eprintln!("greetings did not restart: {failed}");
}

fn store(domain: &str, key: &str, value: impl Into<config::StoredValue>) {
    if let Err(error) = config::store(domain, key, value) {
        eprintln!("greetings did not save {domain}.{key}: {error}");
    }
}

#[derive(PartialEq)]
struct Greetings {
    preview: bool,
    simulate: bool,
    facts: Facts,
    first: Step,
    strip: StripHandle,
}

#[derive(Clone, Copy, PartialEq)]
struct Glassed(State<[[i32; 4]; SLOTS]>);

const SLOTS: usize = 11;
const BUTTON: usize = 2;
const CAPSULES: [usize; 3] = [3, 4, 5];
const PHOTO: usize = 6;
const CARD: usize = 7;
const FOOTER: [usize; 2] = [8, 9];
const BACK: usize = 10;

#[derive(PartialEq)]
struct OnGlass {
    slot: usize,
    child: Element,
}

impl Component for OnGlass {
    fn render(&self) -> impl IntoElement {
        let glassed = use_consume::<Glassed>();
        let slot = self.slot;
        use_drop(move || {
            let Glassed(mut glassed) = glassed;
            glassed.write()[slot] = [0; 4];
        });
        rect()
            .on_sized(glassed.measure(slot, 1.0, 0.0))
            .child(self.child.clone())
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.slot)
    }
}

fn on_glass(slot: usize, child: impl IntoElement) -> OnGlass {
    OnGlass {
        slot,
        child: child.into_element(),
    }
}

impl Glassed {
    fn measure(
        self,
        slot: usize,
        grow: f32,
        outset: f32,
    ) -> impl Fn(Event<SizedEventData>) + 'static {
        move |event| {
            let area = event.area;
            let width = area.width() * grow + 2.0 * outset;
            let height = area.height() * grow + 2.0 * outset;
            let center = area.center();
            let rect = [
                (center.x - width / 2.0).floor() as i32,
                (center.y - height / 2.0).floor() as i32,
                width.ceil() as i32,
                height.ceil() as i32,
            ];
            let Glassed(mut glassed) = self;
            if glassed.peek()[slot] != rect {
                glassed.write()[slot] = rect;
            }
        }
    }
}

fn union(one: [i32; 4], other: [i32; 4]) -> [i32; 4] {
    let start = |axis: usize| one[axis].min(other[axis]);
    let length =
        |axis: usize| (one[axis] + one[axis + 2]).max(other[axis] + other[axis + 2]) - start(axis);
    [start(0), start(1), length(0), length(1)]
}

fn glass_tint(amount: f32) -> f32 {
    (amount * 100.0).round() / 100.0
}

fn card_pixels([.., width, height]: [i32; 4], fill: Rgba) -> Option<(Vec<u8>, (u32, u32))> {
    use freya_engine::prelude::{Color4f, ImageInfo, Paint, RRect, Rect, raster_n32_premul};
    let scale = GREETINGS_GLASS_PHOTO_SCALE;
    let size = (
        (width as f32 * scale) as i32,
        (height as f32 * scale) as i32,
    );
    let mut surface = raster_n32_premul(size)?;
    let canvas = surface.canvas();
    canvas.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
    let mut paint = Paint::new(Color4f::new(fill.r, fill.g, fill.b, 1.0), None);
    paint.set_anti_alias(true);
    let corner = GREETINGS_RADIUS * scale;
    let bounds = Rect::from_wh(size.0 as f32, size.1 as f32);
    canvas.draw_rrect(RRect::new_rect_xy(bounds, corner, corner), &paint);
    let info = ImageInfo::new_n32_premul(size, None);
    let mut pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    surface
        .read_pixels(&info, &mut pixels, size.0 as usize * 4, (0, 0))
        .then_some((pixels, (size.0 as u32, size.1 as u32)))
}

fn photo_pixels() -> Option<(Vec<u8>, (u32, u32))> {
    use freya_engine::prelude::{FontMgr, ImageInfo, raster_n32_premul, svg};
    let scale = GREETINGS_GLASS_PHOTO_SCALE;
    let size = (
        (GREETINGS_COLUMN_WIDTH * scale) as i32,
        (GREETINGS_GLASS_PHOTO_HEIGHT * scale) as i32,
    );
    let mut dom = svg::Dom::from_bytes(GLASS_SCENE, FontMgr::empty()).ok()?;
    dom.set_container_size(size);
    let mut surface = raster_n32_premul(size)?;
    dom.render(surface.canvas());
    let info = ImageInfo::new_n32_premul(size, None);
    let mut pixels = vec![0; size.0 as usize * size.1 as usize * 4];
    surface
        .read_pixels(&info, &mut pixels, size.0 as usize * 4, (0, 0))
        .then_some((pixels, (size.0 as u32, size.1 as u32)))
}

fn start(button: Button, glassed: Glassed) -> impl IntoElement {
    rect()
        .on_sized(glassed.measure(BUTTON, 1.0, 0.0))
        .child(button.style(|style| ButtonStyle {
            height: GREETINGS_START_HEIGHT,
            padding_x: GREETINGS_START_PADDING_X,
            background: StateValue::new(ShapeStyle::Clear),
            label: StateValue::new(ShapeStyle::Role(Role::Label)),
            border: None,
            font: Font {
                weight: GREETINGS_START_WEIGHT,
                ..style.font
            },
            ..style.glass()
        }))
}

#[derive(Clone, Copy, PartialEq)]
struct Choices {
    language: State<Vec<usize>>,
    text_size: State<f32>,
    contrast: State<bool>,
    reduced_motion: State<bool>,
    reduce_transparency: State<bool>,
    category: State<Option<usize>>,
    pointer_size: State<f32>,
    scheme: State<usize>,
    first_scheme: usize,
    colors: Colors,
    place: Place,
    route: Route,
    transfer: Transfer,
    setup: Setup,
    returns_to_glass: State<bool>,
    location: State<bool>,
    location_available: State<bool>,
    preview: bool,
    simulate: bool,
    zones: State<Vec<String>>,
    current_zone: State<Option<String>>,
    zone: State<Vec<usize>>,
    automatic_zone: State<bool>,
    glass: State<f32>,
    agent_control: State<bool>,
    address: State<usize>,
    age: State<AgeRange>,
    users: Live<Vec<User>>,
    face: State<Face>,
    picking: State<bool>,
    new_account: NewAccount,
}

fn ask_zones(
    simulate: bool,
    mut zones: State<Vec<String>>,
    mut current_zone: State<Option<String>>,
    mut zone: State<Vec<usize>>,
) {
    services::bus::run_in_background(
        move || match simulate {
            true => (
                SIMULATED_ZONES.map(str::to_owned).to_vec(),
                Some(SIMULATED_ZONES[5].to_owned()),
            ),
            false => timedate::zones(),
        },
        move |(listed, current)| {
            let chosen = current
                .as_ref()
                .and_then(|current| listed.iter().position(|zone| zone == current));
            zone.set(chosen.into_iter().collect());
            zones.set(listed);
            current_zone.set(current);
        },
    );
}

fn use_choices(preview: bool, simulate: bool, route: Route) -> Choices {
    let (appearance, accessibility) = use_hook(|| (load_appearance(), Accessibility::load()));
    let language = LANGUAGES
        .iter()
        .position(|(code, _)| tr!("greetings-language-code") == *code)
        .unwrap_or_default();
    let mut location_available = use_state(|| true);
    use_hook(move || {
        if !simulate {
            services::bus::run_in_background(services::geoclue::available, move |available| {
                location_available.set_if_modified(available)
            });
        }
    });
    let (zones, current_zone) = (use_state(Vec::new), use_state(|| None));
    let zone = use_state(Vec::new);
    use_hook(move || ask_zones(simulate, zones, current_zone, zone));
    let first_scheme = match appearance.automatic_scheme {
        true => 2,
        false => usize::from(appearance.color_scheme.is_dark()),
    };
    Choices {
        language: use_state(|| vec![language]),
        text_size: use_state(|| {
            TEXT_SIZES
                .iter()
                .position(|size| *size == appearance.text_size)
                .unwrap_or_default() as f32
        }),
        contrast: use_state(|| appearance.contrast),
        reduced_motion: use_state(|| appearance.reduced_motion),
        reduce_transparency: use_state(|| appearance.reduce_transparency),
        category: use_state(|| None),
        pointer_size: use_state(|| accessibility.pointer_size),
        scheme: use_state(|| first_scheme),
        first_scheme,
        colors: use_colors(&appearance),
        place: use_place(simulate),
        route,
        transfer: use_transfer(simulate),
        setup: use_setup(),
        returns_to_glass: use_state(|| false),
        location: use_state(|| Privacy::load().location_services),
        location_available,
        preview,
        simulate,
        zones,
        current_zone,
        zone,
        automatic_zone: use_state(|| false),
        glass: use_state(|| appearance.glass_tint),
        agent_control: use_state(|| Privacy::load().agent_control),
        address: use_state(|| NO_ADDRESS),
        age: use_state(AgeRange::default),
        users: use_live(),
        face: use_state(Face::default),
        picking: use_state(|| false),
        new_account: use_new_account(),
    }
}

impl Choices {
    fn language_code(self) -> &'static str {
        LANGUAGES[self.language.peek().first().copied().unwrap_or_default()].0
    }

    fn restore(self) -> Restore {
        let old = self.transfer.old_system();
        let nixos = own(self.users).and_then(|user| Some((nixos_of(&user, self)?, user)));
        Restore {
            source: self.transfer.title_of_source(),
            keeps_old_configuration: self.transfer.keeps_old_configuration(),
            ..match nixos {
                Some((nixos, user)) => account::lines(&user, nixos, self.place.missing_line(), old),
                None => Restore {
                    flatpaks: old.flatpaks,
                    ..Restore::default()
                },
            }
        }
    }

    fn shown(self) {
        use_appearance(move |config| {
            config.text_size = TEXT_SIZES[*self.text_size.read() as usize];
            config.contrast = *self.contrast.read();
            config.reduced_motion = *self.reduced_motion.read();
            config.reduce_transparency = *self.reduce_transparency.read();
            config.glass_tint = *self.glass.read();
            let scheme = *self.scheme.read();
            config.automatic_scheme = scheme == 2;
            if scheme < 2 {
                config.color_scheme = [ColorScheme::Light, ColorScheme::Dark][scheme];
            }
        });
    }

    fn put_back_preview(self) {
        let mut scheme = self.scheme;
        if self.preview && *scheme.peek() != self.first_scheme {
            scheme.set(self.first_scheme);
            self.store_scheme();
        }
        if self.preview {
            self.colors.put_back();
        }
    }

    fn store_scheme(self) {
        let scheme = *self.scheme.peek();
        if let Err(error) = config::store_scheme(scheme == 2, scheme == 1) {
            eprintln!("greetings did not save the appearance: {error}");
        }
    }

    fn apply(self, step: Step) {
        match step {
            Step::Language => {
                if let Err(error) = write_language("language", Some(self.language_code())) {
                    eprintln!("greetings did not save the language: {error}");
                }
            }
            Step::Accessibility => {
                store(
                    "appearance",
                    "text_size",
                    TEXT_SIZES[*self.text_size.peek() as usize],
                );
                store("appearance", "contrast", *self.contrast.peek());
                store("appearance", "reduced_motion", *self.reduced_motion.peek());
                store(
                    "appearance",
                    "reduce_transparency",
                    *self.reduce_transparency.peek(),
                );
                store("accessibility", "pointer-size", *self.pointer_size.peek());
            }
            Step::Look => self.store_scheme(),
            Step::Location => store("privacy", "location-services", *self.location.peek()),
            Step::Assistant => store("privacy", "agent-control", *self.agent_control.peek()),
            Step::Glass => store(
                "appearance",
                "NSGlassTintAmount",
                (f64::from(*self.glass.peek()) * 100.0).round() / 100.0,
            ),
            Step::TimeZone => {
                store(
                    "greetings",
                    "automatic_time_zone",
                    *self.automatic_zone.peek(),
                );
                let chosen = self
                    .zone
                    .peek()
                    .first()
                    .and_then(|index| self.zones.peek().get(*index).cloned());
                if let Some(zone) =
                    chosen.filter(|zone| Some(zone) != self.current_zone.peek().as_ref())
                {
                    services::bus::detach(move |bus| timedate::set_zone(bus, &zone));
                }
            }
            Step::Address => store(
                Person::DOMAIN,
                Person::ADDRESS,
                Address::NAMES[*self.address.peek()],
            ),
            Step::Age => store(
                Person::DOMAIN,
                Person::AGE_RANGE,
                AgeRange::NAMES[*self.age.peek() as usize],
            ),
            Step::Account => {
                let face = self.face.peek().clone();
                if let Some(user) = own(self.users).filter(|_| face != Face::Unchanged) {
                    services::bus::detach(move |bus| match face.picture() {
                        Some(picture) => save_picture(bus, &user, &picture),
                        None => Err(zbus::Error::Failure("the picture was not drawn".into())),
                    });
                }
            }
            Step::Country => self.place.keep_region(),
            Step::Keyboard => self.place.keep_source(self.route == Route::Setup),
            Step::Hello => store("wallpaper", "paused", true),
            Step::Pairing
            | Step::Transfer
            | Step::Source
            | Step::Whose
            | Step::Bring
            | Step::FirstAccount
            | Step::FirstReady
            | Step::Opening
            | Step::Languages
            | Step::Wifi
            | Step::Privacy
            | Step::NewAccount
            | Step::AccountReady
            | Step::Colors
            | Step::Terms
            | Step::Welcome => {}
        }
    }
}

impl App for Greetings {
    fn render(&self) -> impl IntoElement {
        let preview = self.preview;
        let step = use_state(|| self.first);
        let choices = use_choices(self.preview, self.simulate, self.facts.route);
        choices.shown();
        let asking = use_state(|| false);
        let wifi = use_wifi(preview);
        wifi.start(self.simulate);
        let users = choices.users;
        match self.simulate {
            true => users.start(|feed| {
                let _ = feed.unbounded_send(Feed::Ready(vec![simulated_user()]));
            }),
            false => users.start(accounts::watch),
        }
        let current = *step.read();
        let order = Facts {
            wifi_needed: wifi.needed(),
            account_known: own(users).is_some(),
            copies: choices.transfer.copies(),
            asks_whose: choices.transfer.asks_whose(),
            ..self.facts
        }
        .order(current);
        let (next, back) = match current == Step::Accessibility && *choices.returns_to_glass.read()
        {
            true => (Some(Step::Glass), Some(Step::Glass)),
            false => (after(&order, current), before(&order, current)),
        };
        let show = move |next: Step| {
            let (mut step, mut returns) = (step, choices.returns_to_glass);
            returns.set_if_modified(false);
            step.set(next)
        };
        let advance = move || {
            if !preview {
                choices.apply(current);
            }
            if current == Step::Language || next.is_none() {
                choices.put_back_preview();
            }
            match (current, next) {
                (Step::Language, _) => restart_in(choices.language_code()),
                (_, Some(next)) => show(next),
                (_, None) => finish(choices),
            }
        };
        let mut screen = use_state(|| (0, 0));
        let glassed = use_state(|| [[0; 4]; SLOTS]);
        use_provide_context(|| Glassed(glassed));
        let strip = self.strip.clone();
        let tint = choices.glass;
        use_side_effect(move || {
            if screen.read().0 == 0 {
                return;
            }
            let rects = *glassed.read();
            let shown = |slots: &[usize]| -> Vec<[i32; 4]> {
                slots
                    .iter()
                    .map(|slot| rects[*slot])
                    .filter(|rect| rect[2] > 0)
                    .collect()
            };
            let line_width = match *step.read() {
                Step::Hello => GREETINGS_HELLO_LINE_WIDTH,
                Step::Welcome | Step::Opening => GREETINGS_WELCOME_LINE_WIDTH,
                step => {
                    let bar = (GREETINGS_GLASS_BAR / 2.0).round() as u32;
                    let button = (GREETINGS_BUTTON_HEIGHT / 2.0).round() as u32;
                    let (tint, capsules) = match step {
                        Step::Glass => (glass_tint(*tint.read()), shown(&CAPSULES)),
                        _ => (-1.0, Vec::new()),
                    };
                    let buttons = shown(&[FOOTER[0], FOOTER[1], BACK]);
                    let shapes: Vec<([i32; 4], u32)> = capsules
                        .into_iter()
                        .map(|rect| (rect, bar))
                        .chain(buttons.into_iter().map(|rect| (rect, button)))
                        .collect();
                    strip.tinted_glass(tint, &shapes);
                    if step != Step::Glass {
                        strip.glass_under(0, &[]);
                    }
                    return;
                }
            };
            let words = shown(&[0, 1]).into_iter().reduce(union);
            strip.glass((line_width / 2.0).round() as u32, words.as_slice());
            let radius = (GREETINGS_START_HEIGHT / 2.0).round() as u32;
            strip.glass_under(radius, &shown(&[BUTTON]));
        });
        let photo = use_hook(|| std::rc::Rc::new(photo_pixels()));
        let sent = use_hook(|| std::rc::Rc::new(std::cell::Cell::new([0; 4])));
        let strip = self.strip.clone();
        use_side_effect(move || {
            let [x, y, width, ..] = glassed.read()[PHOTO];
            let at = match *step.read() == Step::Glass && width > 0 {
                true => [x, y, width, GREETINGS_GLASS_PHOTO_HEIGHT as i32],
                false => [0; 4],
            };
            if at == sent.get() {
                return;
            }
            sent.set(at);
            if let (true, Some((pixels, size))) = (at[2] > 0, photo.as_ref()) {
                strip.image_under(at, pixels, *size);
            }
        });
        let painted = bk::animation::use_animated_opacity(
            match current.fills_the_screen() {
                true => 0.0,
                false => 1.0,
            },
            Animation::Ease {
                duration_ms: ctdesign::DURATION_SLOW_MS,
            },
        );
        let backdrop = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(((0, 0), -1.0))));
        let shown = (*screen.read(), painted);
        if shown.0.0 > 0 && backdrop.replace(shown) != shown {
            let ((width, height), opacity) = shown;
            self.strip.backdrop(&[[0, 0, width, height]], 0, opacity);
        }
        let paper = use_hook(|| std::rc::Rc::new(std::cell::Cell::new(None)));
        let laid_card = glassed.read()[CARD];
        let laid = (!current.fills_the_screen() && laid_card[2] > 0)
            .then(|| (laid_card, Palette::current().content_background));
        if paper.replace(laid) != laid {
            match laid.and_then(|(card, fill)| card_pixels(card, fill)) {
                Some((pixels, size)) => {
                    self.strip
                        .paper(laid_card, &pixels, size, GREETINGS_RADIUS as u32)
                }
                None => self.strip.no_paper(),
            }
        }
        rect()
            .expanded()
            .center()
            .on_sized(move |event: Event<SizedEventData>| {
                let size = (event.area.width() as i32, event.area.height() as i32);
                screen.set_if_modified(size);
            })
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Enter) && current == Step::Hello {
                    advance();
                }
            })
            .child(match current {
                Step::Hello => Hello {
                    advance: Callback::new(move |()| advance()),
                    glassed: Glassed(glassed),
                }
                .into_element(),
                Step::Welcome => {
                    welcome(advance, Glassed(glassed), *choices.address.peek()).into_element()
                }
                Step::Opening => Opening {
                    steps: step,
                    choices,
                    glassed: Glassed(glassed),
                }
                .into_element(),
                _ => rect()
                    .on_sized(Glassed(glassed).measure(CARD, 1.0, 0.0))
                    .child(card(
                        step,
                        choices,
                        wifi,
                        preview,
                        asking,
                        back.map(|back| move || show(back)),
                        advance,
                    ))
                    .into_element(),
            })
    }
}

#[derive(PartialEq)]
struct Hello {
    advance: Callback<(), ()>,
    glassed: Glassed,
}

impl Component for Hello {
    fn render(&self) -> impl IntoElement {
        let (advance, glassed) = (self.advance.clone(), self.glassed);
        let (mut count, mut label) = (use_state(|| 0usize), use_state(|| 0usize));
        use_hook(move || {
            let lead = Duration::from_millis(GREETINGS_HELLO_LABEL_LEAD_MS);
            let word = Duration::from_millis(GREETINGS_HELLO_WORD_MS);
            spawn(async move {
                loop {
                    async_io::Timer::after(word - lead).await;
                    *label.write() += 1;
                    async_io::Timer::after(lead).await;
                    *count.write() += 1;
                }
            })
        });
        let labels = use_hook(|| {
            HELLOS.map(|(_, language)| {
                i18n_embed_fl::fl!(crate::localize::in_language(language), "greetings-continue")
            })
        });
        let label = labels[*label.read() % HELLOS.len()].clone();
        let count = *count.read();
        let first = count == 0;
        VStack::new()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::Center)
            .child(Spacer::new())
            .child(
                rect()
                    .key(count)
                    .padding(Gaps::new(GREETINGS_HELLO_LOWER, 0.0, 0.0, 0.0))
                    .child(Written {
                        text: HELLOS[count % HELLOS.len()].0,
                        previous: count
                            .checked_sub(1)
                            .map(|before| HELLOS[before % HELLOS.len()].0),
                        x_height: GREETINGS_HELLO_X_HEIGHT,
                        line_width: GREETINGS_HELLO_LINE_WIDTH,
                        delay_ms: 0,
                        slot: 0,
                        duration_ms: match first {
                            true => GREETINGS_HELLO_WRITE_MS,
                            false => GREETINGS_HELLO_CHANGE_MS,
                        },
                        zoom: first,
                    }),
            )
            .child(Spacer::new())
            .child(start(
                Button::new(label).on_press(move |_| advance.call(())),
                glassed,
            ))
            .padding(Gaps::new(0.0, 0.0, GREETINGS_START_BOTTOM, 0.0))
    }
}

fn welcome(advance: impl Fn() + 'static, glassed: Glassed, address: usize) -> impl IntoElement {
    let words = match Address::NAMES.get(address) {
        Some(&"feminine") => [
            tr!("greetings-welcome-feminine"),
            tr!("greetings-welcome-place"),
        ],
        Some(&"masculine") => [
            tr!("greetings-welcome-masculine"),
            tr!("greetings-welcome-place"),
        ],
        _ => [
            tr!("greetings-welcome-first"),
            tr!("greetings-welcome-second"),
        ],
    };
    let line = |text, delay_ms, slot| Written {
        text,
        previous: None,
        slot,
        x_height: GREETINGS_WELCOME_X_HEIGHT,
        line_width: GREETINGS_WELCOME_LINE_WIDTH,
        delay_ms,
        duration_ms: GREETINGS_HELLO_WRITE_MS,
        zoom: false,
    };
    VStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .cross_align(Alignment::Center)
        .child(Spacer::new())
        .child(
            VStack::new()
                .width(Size::fill())
                .spacing(GREETINGS_WELCOME_LINE_GAP)
                .padding(Gaps::new(GREETINGS_WELCOME_LOWER, 0.0, 0.0, 0.0))
                .child(line(words[0], 0, 0))
                .child(line(words[1], GREETINGS_HELLO_WRITE_MS, 1)),
        )
        .child(Spacer::new())
        .child(start(
            Button::new(tr!("greetings-start"))
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                .on_press(move |_| advance()),
            glassed,
        ))
        .padding(Gaps::new(0.0, 0.0, GREETINGS_START_BOTTOM, 0.0))
}

#[derive(PartialEq)]
struct Opening {
    steps: State<Step>,
    choices: Choices,
    glassed: Glassed,
}

impl Component for Opening {
    fn render(&self) -> impl IntoElement {
        let (steps, choices, glassed) = (self.steps, self.choices, self.glassed);
        use_hook(move || {
            let login = choices.new_account.login();
            choices.setup.enter(login, choices.preview, move || {
                let mut steps = steps;
                steps.set(Step::FirstReady)
            })
        });
        VStack::new()
            .width(Size::fill())
            .height(Size::fill())
            .cross_align(Alignment::Center)
            .child(Spacer::new())
            .child(start(
                Button::new(tr!("greetings-opening")).label(|| {
                    HStack::new()
                        .cross_align(Alignment::Center)
                        .spacing(ctdesign::SPACE_2)
                        .child(spinner(tr!("greetings-opening")))
                        .child(Text::new(tr!("greetings-opening")))
                }),
                glassed,
            ))
            .child(Spacer::new())
    }
}

#[derive(PartialEq)]
struct Written {
    text: &'static str,
    previous: Option<&'static str>,
    x_height: f32,
    line_width: f32,
    delay_ms: u64,
    slot: usize,
    duration_ms: u64,
    zoom: bool,
}

fn slowing(time: f32) -> f32 {
    1.0 - (1.0 - time).powi(3)
}

impl Component for Written {
    fn render(&self) -> impl IntoElement {
        let started = use_state(|| false);
        let delay = Duration::from_millis(self.delay_ms);
        use_hook(move || {
            Timers::get().after(delay, move || {
                let mut started = started;
                started.set(true)
            });
        });
        let started = *started.read();
        let progress = bk::animation::use_animated_opacity(
            f32::from(u8::from(started)),
            Animation::Custom {
                duration_ms: self.duration_ms,
                curve: slowing,
            },
        );
        let zoom = bk::animation::use_animated_opacity(
            match self.zoom && !started {
                true => GREETINGS_HELLO_ZOOM,
                false => 1.0,
            },
            Animation::Ease {
                duration_ms: GREETINGS_HELLO_ZOOM_MS,
            },
        );
        let fade = bk::animation::use_animated_opacity(
            f32::from(u8::from(!started)),
            Animation::Ease {
                duration_ms: GREETINGS_HELLO_FADE_MS,
            },
        );
        let height = handwriting::height(self.x_height, self.line_width);
        let (x_height, line_width) = (self.x_height, self.line_width);
        let grow = match self.zoom {
            true => GREETINGS_HELLO_ZOOM,
            false => 1.0,
        };
        let line = move |text, from, to, slot| {
            rect()
                .position(Position::new_absolute())
                .width(Size::fill())
                .height(Size::px(height))
                .direction(Direction::Horizontal)
                .main_align(Alignment::Center)
                .child(Handwriting {
                    text,
                    x_height,
                    line_width,
                    from,
                    to,
                    slot,
                    grow,
                })
        };
        rect()
            .width(Size::fill())
            .height(Size::px(height))
            .scale(zoom)
            .maybe_child(
                self.previous
                    .map(|previous| line(previous, 1.0 - fade, 1.0, 1 - self.slot)),
            )
            .child(line(self.text, 0.0, progress, self.slot))
    }
}

fn card(
    steps: State<Step>,
    choices: Choices,
    wifi: Wifi,
    preview: bool,
    asking: State<bool>,
    back: Option<impl Fn() + Clone + 'static>,
    advance: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    let step = *steps.peek();
    let palette = Palette::current();
    let category = match step {
        Step::Accessibility => *choices.category.read(),
        _ => None,
    };
    let close_category = move || {
        let mut category = choices.category;
        category.set(None)
    };
    let show = move |next: Step| {
        let mut steps = steps;
        steps.set(next)
    };
    let ask = move || {
        let mut asking = asking;
        asking.set(true)
    };
    let new_account = choices.new_account;
    let busy = new_account.busy;
    let (transfer, setup) = (choices.transfer, choices.setup);
    let is_owner = choices.route == Route::Owner;
    let sets_up = choices.route != Route::Transfer;
    let refused = *setup.refused.read();
    let from_glass = *choices.returns_to_glass.read();
    let asked = wifi.asked.read().clone();
    let own = own(choices.users);
    let nixos = own
        .as_ref()
        .filter(|_| matches!(step, Step::Account | Step::NewAccount | Step::AccountReady))
        .and_then(|user| nixos_of(user, choices));
    let (symbol, title, detail) = match (step, category) {
        (_, Some(index)) => (None, category_text(index).0, Some(category_text(index).1)),
        (step, None) => match step {
            Step::Pairing => (
                Some(Symbol::Bluetooth),
                tr!("greetings-pairing"),
                Some(tr!("greetings-pairing-detail")),
            ),
            Step::Source => (
                None,
                tr!("greetings-source"),
                Some(transfer::source_detail(transfer)),
            ),
            Step::Whose => (None, tr!("greetings-whose"), None),
            Step::Bring => (None, tr!("greetings-bring"), None),
            Step::FirstAccount => (
                None,
                tr!("greetings-first-account"),
                Some(tr!("greetings-first-account-detail")),
            ),
            Step::FirstReady => (
                None,
                tr!("greetings-created"),
                Some(match (refused, has_login_screen()) {
                    (false, _) => tr!("greetings-first-ready-detail"),
                    (true, true) => tr!("greetings-first-ready-login-screen"),
                    (true, false) => tr!("greetings-first-ready-console"),
                }),
            ),
            Step::Language => (None, tr!("greetings-language"), None),
            Step::Terms => (
                None,
                tr!("greetings-terms"),
                Some(tr!("greetings-terms-detail")),
            ),
            Step::Country => (None, tr!("greetings-country"), None),
            Step::Transfer => (
                Some(Symbol::ExternalDrive),
                tr!("greetings-transfer"),
                sets_up.then(|| tr!("greetings-transfer-detail")),
            ),
            Step::Languages => (
                None,
                tr!("greetings-languages"),
                Some(tr!("greetings-languages-detail")),
            ),
            Step::Keyboard => (Some(Symbol::Keyboard), tr!("greetings-keyboard"), None),
            Step::Privacy => (
                Some(Symbol::HandRaisedFill),
                tr!("greetings-privacy"),
                Some(tr!("greetings-privacy-detail")),
            ),
            Step::Location => (
                None,
                tr!("greetings-location"),
                Some(tr!("greetings-location-detail")),
            ),
            Step::TimeZone => (None, tr!("greetings-time-zone"), None),
            Step::Assistant => (
                Some(Symbol::Robot),
                tr!("greetings-assistant"),
                Some(tr!("greetings-assistant-detail")),
            ),
            Step::Glass => (
                None,
                tr!("greetings-glass"),
                Some(tr!("greetings-glass-detail")),
            ),
            Step::Accessibility => (
                Some(Symbol::Accessibility),
                tr!("greetings-accessibility"),
                Some(tr!("greetings-accessibility-detail")),
            ),
            Step::Wifi => (Some(Symbol::Wifi), tr!("greetings-wifi"), None),
            Step::Look => (
                None,
                tr!("greetings-look"),
                Some(tr!("greetings-look-detail")),
            ),
            Step::Colors => (
                None,
                tr!("greetings-colors"),
                Some(tr!("greetings-colors-detail")),
            ),
            Step::Address => (
                None,
                tr!("greetings-address"),
                Some(tr!("greetings-address-detail")),
            ),
            Step::Age => (
                None,
                tr!("greetings-age"),
                Some(tr!("greetings-age-detail")),
            ),
            Step::Account => (
                None,
                tr!("greetings-account"),
                Some(match nixos {
                    Some(nixos) if nixos.declares_user => tr!("greetings-account-nixos"),
                    _ if is_owner => tr!("greetings-account-undeclared"),
                    _ => tr!("greetings-account-detail"),
                }),
            ),
            Step::NewAccount => match nixos {
                Some(_) => (
                    None,
                    tr!("greetings-new-account-temporary"),
                    Some(tr!("greetings-new-account-temporary-detail")),
                ),
                None => (
                    None,
                    tr!("greetings-new-account"),
                    Some(tr!("greetings-new-account-detail")),
                ),
            },
            Step::AccountReady => match nixos {
                Some(_) => (None, tr!("greetings-created-temporary"), None),
                None => (None, tr!("greetings-created"), None),
            },
            Step::Welcome | Step::Hello | Step::Opening => (None, "", None),
        },
    };
    let detail = match step {
        Step::AccountReady => Some(Cow::from(tr!(
            "greetings-created-detail",
            login = new_account.login()
        ))),
        Step::Whose => Some(Cow::from(transfer::whose_detail(transfer))),
        Step::Bring => Some(Cow::from(transfer::bring_detail(transfer))),
        _ => detail.map(Cow::from),
    };
    let content = match step {
        Step::Language => List::new(
            tr!("greetings-language"),
            LANGUAGES
                .iter()
                .map(|(_, name)| (*name).to_owned())
                .collect(),
        )
        .style(|_| list_style())
        .row(|index| {
            Text::new(LANGUAGES[index].1)
                .width(Size::fill())
                .text_align(TextAlign::Center)
        })
        .selection(choices.language)
        .width(Size::px(GREETINGS_LIST_WIDTH))
        .height(Size::px(GREETINGS_LIST_HEIGHT))
        .into_element(),
        Step::Accessibility => match category {
            Some(index) => accessibility(choices, index).into_element(),
            None => categories(choices).into_element(),
        },
        Step::Country => region::countries(choices.place).into_element(),
        Step::Pairing => Pairing {
            simulate: choices.simulate,
            found: Callback::new({
                let advance = advance.clone();
                move |()| advance()
            }),
        }
        .into_element(),
        Step::Transfer => transfer::question(transfer, choices.place.nixos, sets_up).into_element(),
        Step::Source => transfer::Sources { transfer }.into_element(),
        Step::Whose => transfer::people(transfer).into_element(),
        Step::Bring => transfer::parts(transfer).into_element(),
        Step::FirstReady => {
            account::first_ready(new_account, setup, choices.place.nixos).into_element()
        }
        Step::Languages => {
            region::languages(choices.place, LANGUAGES[choices.language.peek()[0]].1).into_element()
        }
        Step::Keyboard => region::keyboards(choices.place).into_element(),
        Step::Wifi => Networks { wifi }.into_element(),
        Step::Look => Look { choices }.into_element(),
        Step::Colors => ColorsStep {
            colors: choices.colors,
        }
        .into_element(),
        Step::Terms => terms().into_element(),
        Step::TimeZone => TimeZones { choices }.into_element(),
        Step::Glass => GlassStep {
            amount: choices.glass,
            page: match Address::NAMES.get(*choices.address.peek()) {
                Some(&"feminine") => tr!("greetings-glass-page-feminine"),
                Some(&"masculine") => tr!("greetings-glass-page-masculine"),
                _ => tr!("greetings-glass-page"),
            },
        }
        .into_element(),
        Step::Assistant => VStack::new()
            .cross_align(Alignment::Start)
            .spacing(ctdesign::SPACE_3)
            .child(Checkbox::new(
                tr!("greetings-assistant-enable"),
                choices.agent_control,
            ))
            .child(
                Text::new(tr!("greetings-assistant-note"))
                    .font(ctdesign::FOOTNOTE)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .width(Size::fill()),
            )
            .into_element(),
        Step::Location => VStack::new()
            .cross_align(Alignment::Start)
            .spacing(ctdesign::SPACE_2)
            .child(Checkbox::new(
                tr!("greetings-location-enable"),
                choices.location,
            ))
            .maybe_child((!*choices.location_available.read()).then(|| {
                Text::new(tr!("greetings-location-unavailable"))
                    .font(ctdesign::FOOTNOTE)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
            }))
            .into_element(),
        Step::Address => person::address(choices.address).into_element(),
        Step::Age => person::age({
            let advance = advance.clone();
            move |age| {
                let mut chosen = choices.age;
                chosen.set(age);
                match is_owner && age != AgeRange::Adult {
                    true => ask(),
                    false => advance(),
                }
            }
        })
        .into_element(),
        Step::Account => match own.clone() {
            Some(user) if is_owner => ScrollView::new()
                .expanded()
                .child(account::own_account(choices, user, nixos))
                .into_element(),
            Some(user) => account::own_account(choices, user, nixos).into_element(),
            None => rect().into_element(),
        },
        Step::NewAccount | Step::FirstAccount => Fields {
            account: new_account,
            picking: choices.picking,
            asks_role: step == Step::NewAccount,
        }
        .into_element(),
        Step::AccountReady => account::created(new_account, nixos.is_some()).into_element(),
        Step::Privacy | Step::Welcome | Step::Hello | Step::Opening => rect().into_element(),
    };
    let leading = match step {
        Step::Transfer if !sets_up => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("cancel"))
                    .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                    .on_press(|_| std::process::exit(0)),
            )
            .into_element(),
        ),
        Step::Address => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-set-up-later"))
                    .width(Size::auto())
                    .on_press({
                        let advance = advance.clone();
                        move |_| {
                            let mut address = choices.address;
                            address.set(Address::Neutral as usize);
                            advance()
                        }
                    }),
            )
            .into_element(),
        ),
        Step::Languages if choices.place.has_sources() => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-languages-customize"))
                    .width(Size::auto())
                    .on_press(move |_| show(Step::Keyboard)),
            )
            .into_element(),
        ),
        Step::Look => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-look-customize"))
                    .width(Size::auto())
                    .on_press(move |_| show(Step::Colors)),
            )
            .into_element(),
        ),
        Step::Wifi => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-wifi-other"))
                    .width(Size::auto())
                    .disabled(asked.is_some() || *wifi.joining.read())
                    .on_press(move |_| {
                        let mut asked = wifi.asked;
                        asked.set(Some(Asked::OtherNetwork))
                    }),
            )
            .into_element(),
        ),
        Step::Account if !is_owner && nixos.is_none_or(|nixos| !nixos.fixes_users) => Some(
            on_glass(
                FOOTER[0],
                capsule(match nixos {
                    Some(_) => tr!("greetings-account-temporary"),
                    None => tr!("greetings-account-other"),
                })
                .width(Size::auto())
                .disabled(*asking.read())
                .on_press(move |_| {
                    new_account.begin(nixos.is_some());
                    match nixos {
                        Some(_) => ask(),
                        None => show(Step::NewAccount),
                    }
                }),
            )
            .into_element(),
        ),
        Step::NewAccount | Step::FirstAccount if *busy.read() => {
            Some(spinner(tr!("greetings-new-account-creating")).into_element())
        }
        Step::Source | Step::Whose if *transfer.busy.read() => {
            Some(spinner(tr!("greetings-source-opening")).into_element())
        }
        Step::AccountReady => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-created-log-out"))
                    .width(Size::auto())
                    .on_press(move |_| {
                        if !preview {
                            run_in_background(Power::LogOut)
                        }
                    }),
            )
            .into_element(),
        ),
        Step::Assistant => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-set-up-later"))
                    .width(Size::auto())
                    .on_press(move |_| show(Step::Glass)),
            )
            .into_element(),
        ),
        Step::Glass => Some(
            on_glass(
                FOOTER[0],
                capsule(tr!("greetings-accessibility")).on_press(move |_| {
                    let mut returns = choices.returns_to_glass;
                    returns.set(true);
                    show(Step::Accessibility)
                }),
            )
            .into_element(),
        ),
        _ => None,
    };
    let previous = back.clone();
    let main = match step {
        Step::Accessibility => Some(
            on_glass(
                FOOTER[1],
                match category {
                    Some(_) => {
                        capsule(tr!("greetings-continue")).on_press(move |_| close_category())
                    }
                    None => capsule(match from_glass {
                        true => tr!("greetings-return-to-glass"),
                        false => tr!("greetings-not-now"),
                    })
                    .maybe(from_glass, |button| button.width(Size::auto()))
                    .on_press({
                        let advance = advance.clone();
                        move |_| advance()
                    }),
                }
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION),
            )
            .into_element(),
        ),
        Step::Terms => Some(
            HStack::new()
                .spacing(GREETINGS_BUTTON_GAP)
                .maybe_child(previous.map(|previous| {
                    on_glass(
                        FOOTER[0],
                        capsule(tr!("greetings-disagree"))
                            .disabled(*asking.read())
                            .on_press(move |_| previous()),
                    )
                }))
                .child(on_glass(
                    FOOTER[1],
                    capsule(tr!("greetings-agree"))
                        .disabled(*asking.read())
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .on_press(move |_| ask()),
                ))
                .into_element(),
        ),
        Step::Language => Some(
            Button::new(tr!("greetings-continue"))
                .style(ButtonStyle::plain)
                .label(move || {
                    Image::system(Symbol::ArrowRight)
                        .size(GREETINGS_ARROW)
                        .color(palette.secondary_label)
                })
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                .on_press({
                    let advance = advance.clone();
                    move |_| advance()
                })
                .into_element(),
        ),
        Step::Age => None,
        Step::NewAccount => Some(
            on_glass(
                FOOTER[1],
                capsule(tr!("greetings-new-account-create"))
                    .disabled(*busy.read() || !new_account.ready())
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| {
                        new_account.create(preview, None, move || show(Step::AccountReady))
                    }),
            )
            .into_element(),
        ),
        Step::FirstAccount => Some(
            on_glass(
                FOOTER[1],
                capsule(tr!("greetings-new-account-create"))
                    .disabled(*busy.read() || *asking.read() || !new_account.ready())
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| match setup::home_of(&new_account.login()) {
                        Home::Free => new_account.create(
                            preview,
                            Some(setup.keeping_home(false)),
                            move || show(Step::FirstReady),
                        ),
                        found => {
                            let mut found_home = setup.found_home;
                            found_home.set(found);
                            ask()
                        }
                    }),
            )
            .into_element(),
        ),
        Step::Source | Step::Whose | Step::Bring => Some(
            on_glass(
                FOOTER[1],
                capsule(tr!("greetings-continue"))
                    .disabled(!match step {
                        Step::Source => transfer.source_is_ready(),
                        Step::Whose => transfer.person_is_ready(),
                        _ => transfer.parts_are_ready(),
                    })
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press({
                        let advance = advance.clone();
                        move |_| match step {
                            Step::Source => transfer.open(move |asks_whose| {
                                show(match asks_whose {
                                    true => Step::Whose,
                                    false => Step::Bring,
                                })
                            }),
                            Step::Whose => transfer.gather(move || show(Step::Bring)),
                            _ => advance(),
                        }
                    }),
            )
            .into_element(),
        ),
        _ => Some(
            on_glass(
                FOOTER[1],
                capsule(match step {
                    Step::Account if !is_owner => tr!("greetings-account-use"),
                    Step::AccountReady => tr!("greetings-created-stay"),
                    Step::FirstReady if refused => match has_login_screen() {
                        true => tr!("greetings-first-ready-to-login-screen"),
                        false => tr!("greetings-first-ready-to-console"),
                    },
                    _ => tr!("greetings-continue"),
                })
                .maybe(
                    step == Step::AccountReady
                        || step == Step::Account && !is_owner
                        || step == Step::FirstReady && refused,
                    |button| button.width(Size::auto()),
                )
                .disabled(
                    *asking.read()
                        || asked.is_some()
                        || *wifi.joining.read()
                        || step == Step::Address && *choices.address.read() == NO_ADDRESS,
                )
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                .on_press({
                    let advance = advance.clone();
                    move |_| match step {
                        Step::Location if !*choices.location.peek() => ask(),
                        Step::FirstReady if refused => run_in_background(Power::LogOut),
                        Step::Wifi => wifi.proceed(Callback::new({
                            let advance = advance.clone();
                            move |()| advance()
                        })),
                        _ => advance(),
                    }
                }),
            )
            .into_element(),
        ),
    };
    let language = step == Step::Language;
    let fills_the_card =
        matches!(step, Step::Colors | Step::Bring) || step == Step::Account && is_owner;
    let symbol = match (step, symbol) {
        (Step::Language | Step::Country | Step::Languages, _) => {
            Some(Image::data(GLOBE).rendering_mode(TemplateRenderingMode::Template))
        }
        (Step::Location, _) => {
            Some(Image::data(LOCATION).rendering_mode(TemplateRenderingMode::Template))
        }
        (Step::Address, _) => {
            Some(Image::data(person::ADDRESS).rendering_mode(TemplateRenderingMode::Template))
        }
        (Step::Age, _) => {
            Some(Image::data(person::AGE).rendering_mode(TemplateRenderingMode::Template))
        }
        (_, symbol) => symbol.map(Image::system),
    }
    .map(|symbol| symbol.color(GREETINGS_SYMBOL_INK));
    let has_symbol = symbol.is_some();
    let column = GREETINGS_COLUMN_WIDTH;
    let header = if language {
        rect()
            .cross_align(Alignment::Center)
            .maybe_child(symbol.map(|symbol| symbol.size(GREETINGS_SYMBOL)))
            .child(
                text(
                    title,
                    ctdesign::Font {
                        weight: ctdesign::HEADLINE.weight,
                        ..ctdesign::LARGE_TITLE
                    },
                    palette.label,
                )
                .margin(Gaps::new(GREETINGS_TITLE_GAP, 0.0, 0.0, 0.0)),
            )
    } else {
        rect()
            .width(Size::px(column))
            .maybe_child(symbol.map(|symbol| {
                match step {
                    Step::Age => rect()
                        .height(Size::px(GREETINGS_COLUMN_SYMBOL))
                        .child(symbol.size(GREETINGS_AGE_SYMBOL))
                        .into_element(),
                    _ => symbol.size(GREETINGS_COLUMN_SYMBOL).into_element(),
                }
            }))
            .child(
                Text::new(title)
                    .font(ctdesign::TITLE_2)
                    .bold(true)
                    .margin(Gaps::new(
                        if has_symbol {
                            GREETINGS_COLUMN_TITLE_GAP
                        } else {
                            0.0
                        },
                        0.0,
                        0.0,
                        0.0,
                    )),
            )
            .maybe_child(detail.map(|detail| {
                Text::new(detail)
                    .font(ctdesign::TITLE_2)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .width(Size::fill())
            }))
    };
    rect()
        .width(Size::px(GREETINGS_WIDTH))
        .height(Size::px(GREETINGS_HEIGHT))
        .corner_radius(GREETINGS_RADIUS)
        .overflow(Overflow::Clip)
        .background(color(Rgba {
            a: 0.0,
            ..palette.content_background
        }))
        .cross_align(Alignment::Center)
        .child(header.margin(Gaps::new(
            match (language, has_symbol) {
                (true, _) => GREETINGS_SYMBOL_TOP,
                (false, true) => GREETINGS_COLUMN_SYMBOL_TOP,
                (false, false) => GREETINGS_COLUMN_TITLE_TOP,
            },
            0.0,
            0.0,
            0.0,
        )))
        .child(
            rect()
                .width(
                    if language
                        || step == Step::Look
                        || step == Step::Colors
                        || step == Step::TimeZone
                        || (step == Step::Accessibility && category.is_none())
                    {
                        Size::auto()
                    } else {
                        Size::px(column)
                    },
                )
                .margin(match fills_the_card {
                    true => Gaps::new(
                        GREETINGS_COLORS_TOP,
                        0.0,
                        GREETINGS_NEXT_INSET + GREETINGS_BUTTON_HEIGHT + ctdesign::SPACE_2,
                        0.0,
                    ),
                    false => Gaps::new(GREETINGS_CONTENT_GAP, 0.0, 0.0, 0.0),
                })
                .maybe(fills_the_card, |content| content.height(Size::fill()))
                .child(content),
        )
        .maybe_child(
            (step != Step::Terms && (category.is_some() || back.is_some())).then(|| {
                rect()
                    .position(
                        Position::new_absolute()
                            .top(GREETINGS_NEXT_INSET)
                            .left(GREETINGS_NEXT_INSET),
                    )
                    .child(on_glass(
                        BACK,
                        Button::new(tr!("greetings-back"))
                            .disabled(*busy.read() || *transfer.busy.read())
                            .style(|style| glass_button(style.glass().circular()))
                            .label(move || {
                                Image::system(Symbol::ChevronLeft)
                                    .size(GREETINGS_BACK_CHEVRON)
                                    .color(palette.label)
                            })
                            .on_press(move |_| match (category, &back) {
                                (Some(_), _) => close_category(),
                                (None, Some(back)) => back(),
                                (None, None) => {}
                            }),
                    ))
            }),
        )
        .child(
            HStack::new()
                .position(Position::new_absolute().bottom(if language {
                    GREETINGS_ARROW_BOTTOM
                } else {
                    GREETINGS_NEXT_INSET
                }))
                .width(Size::fill())
                .cross_align(Alignment::Center)
                .padding(Gaps::new(
                    0.0,
                    if language {
                        GREETINGS_ARROW_INSET
                    } else {
                        GREETINGS_NEXT_INSET
                    },
                    0.0,
                    GREETINGS_NEXT_INSET,
                ))
                .maybe_child(leading)
                .child(Spacer::new())
                .maybe_child(main),
        )
        .maybe_child(
            (*asking.read() || *choices.picking.read() || asked.is_some()).then(|| {
                over_card()
                    .layer(i16::MAX / 32)
                    .background_style(sheet_scrim())
            }),
        )
        .maybe_child(choices.picking.read().then(|| {
            let (face, name, kept) = match (step, own) {
                (Step::Account, Some(user)) => (choices.face, user.name, user.picture),
                _ => (new_account.face, new_account.name.read().clone(), None),
            };
            let before = match &*face.read() {
                Face::Own(picture) => Some(picture.clone()),
                _ => kept,
            };
            let picker = PicturePicker {
                before,
                name,
                open: choices.picking,
                saving: Saving::Later(face),
            };
            over_card().child(picker.sheet())
        }))
        .maybe_child(asked.map(|asked| {
            over_card().child(bk::views::feedback::Sheet::new(JoinSheet {
                wifi,
                asked,
                advance: Callback::new({
                    let advance = advance.clone();
                    move |()| advance()
                }),
            }))
        }))
        .alert(asking, move || {
            if step == Step::Age {
                return Alert::new(tr!("greetings-minor"), tr!("greetings-minor-detail"))
                    .confirm(tr!("greetings-minor-choose"), |_| {})
                    .single_button()
                    .add_button(tr!("greetings-minor-go-on"), {
                        let advance = advance.clone();
                        move |_| advance()
                    });
            }
            if step == Step::FirstAccount {
                return setup.folder_alert(&new_account.login(), move |_| {
                    new_account.create(preview, Some(setup.keeping_home(true)), move || {
                        show(Step::FirstReady)
                    })
                });
            }
            let (title, detail, confirm) = match step {
                Step::Terms => (tr!("greetings-terms-confirm"), "", tr!("greetings-agree")),
                Step::Account => (
                    tr!("greetings-account-ask"),
                    tr!("greetings-account-ask-detail"),
                    tr!("greetings-new-account-create"),
                ),
                _ => (
                    tr!("greetings-location-ask"),
                    tr!("greetings-location-ask-detail"),
                    tr!("greetings-location-skip"),
                ),
            };
            let alert = Alert::new(title, detail).confirm(confirm, {
                let advance = advance.clone();
                move |_| match step {
                    Step::Account => show(Step::NewAccount),
                    _ => advance(),
                }
            });
            match step {
                Step::Account => alert.cancel(tr!("greetings-cancel"), |_| {}),
                Step::Terms => alert
                    .icon(Image::data(MALAYSIA).size(ctdesign::DIALOG_ALERT_ICON))
                    .no_default_button()
                    .cancel(tr!("greetings-disagree"), |_| {}),
                _ => alert.cancel(tr!("greetings-location-use"), {
                    let advance = advance.clone();
                    move |_| {
                        let mut location = choices.location;
                        location.set(true);
                        advance()
                    }
                }),
            }
        })
        .control_style(|sheet: SheetStyle| SheetStyle {
            scrim: StateValue::new(ShapeStyle::Clear),
            ..sheet
        })
}

fn list_style() -> TableStyle {
    TableStyle {
        selected_row_background: StateValue::new(ShapeStyle::Role(Role::SelectedContent)),
        selected_label: StateValue::new(ShapeStyle::Role(Role::OnSelectedContent)),
        row_separator: None,
        ..TableStyle::bordered_list()
    }
}

fn over_card() -> Rect {
    rect()
        .position(Position::new_absolute().top(0.0).left(0.0))
        .width(Size::fill())
        .height(Size::percent(100.0))
}

fn sheet_scrim() -> ShapeStyle {
    let resolved = bk::theme::resolved();
    match resolved.contrast && resolved.scheme == ColorScheme::Light {
        true => ShapeStyle::Color(ctdesign::DIALOG_SOLID_SCRIM_LIGHT),
        false => ShapeStyle::Role(Role::Scrim),
    }
}

fn glass_button(style: ButtonStyle) -> ButtonStyle {
    ButtonStyle {
        height: GREETINGS_BUTTON_HEIGHT,
        background: StateValue::new(ShapeStyle::Clear),
        border: None,
        ..style
    }
}

fn capsule(label: &'static str) -> Button {
    Button::new(label)
        .style(|style| glass_button(style.glass()))
        .width(Size::px(
            GREETINGS_BUTTON_WIDTH * bk::theme::resolved().text_size / TEXT_SIZES[0],
        ))
}

fn terms() -> impl IntoElement {
    let license = LICENSE
        .split("\n\n")
        .map(|paragraph| paragraph.replace('\n', " "))
        .collect::<Vec<_>>()
        .join("\n\n");
    VStack::new()
        .spacing(ctdesign::SPACE_3)
        .child(
            ScrollView::new()
                .height(Size::px(GREETINGS_TERMS_HEIGHT))
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .cross_align(Alignment::Start)
                        .child(
                            Text::new(tr!("greetings-terms-letter"))
                                .bold(true)
                                .width(Size::px(GREETINGS_TERMS_INDENT)),
                        )
                        .child(
                            VStack::new()
                                .width(Size::flex(1.0))
                                .spacing(ctdesign::SPACE_2)
                                .child(
                                    Text::new(tr!("greetings-terms-license"))
                                        .bold(true)
                                        .width(Size::fill()),
                                )
                                .child(
                                    Text::new(license)
                                        .font(ctdesign::FOOTNOTE)
                                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                                        .width(Size::fill()),
                                ),
                        ),
                ),
        )
        .child(
            Text::new(tr!("greetings-terms-footer"))
                .font(ctdesign::FOOTNOTE)
                .width(Size::fill()),
        )
}

#[derive(PartialEq)]
struct GlassStep {
    amount: State<f32>,
    page: &'static str,
}

impl Component for GlassStep {
    fn render(&self) -> impl IntoElement {
        let amount = self.amount;
        let glassed = use_consume::<Glassed>();
        let ink_over = |behind: Rgba| match behind.luma() > MENUBAR_DARK_INK_ABOVE {
            true => MENUBAR_INK_OVER_LIGHT,
            false => MENUBAR_INK_OVER_DARK,
        };
        let ink = match use_hook(|| load_appearance().color_scheme.is_dark()) {
            true => MENUBAR_INK_OVER_DARK,
            false => MENUBAR_INK_OVER_LIGHT,
        };
        let glass = |slot: usize, width: f32| {
            rect()
                .width(Size::px(width))
                .height(Size::px(GREETINGS_GLASS_BAR))
                .on_sized(glassed.measure(CAPSULES[slot], 1.0, 0.0))
                .direction(Direction::Horizontal)
                .main_align(Alignment::SpaceEvenly)
                .cross_align(Alignment::Center)
        };
        let icon = |symbol| Image::system(symbol).size(GREETINGS_GLASS_ICON).color(ink);
        let [first, second, search] = GREETINGS_GLASS_GROUPS;
        VStack::new()
            .width(Size::fill())
            .spacing(GREETINGS_GLASS_SLIDER_GAP)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(GREETINGS_GLASS_PREVIEW_HEIGHT))
                    .corner_radius(GREETINGS_GLASS_RADIUS)
                    .overflow(Overflow::Clip)
                    .on_sized(glassed.measure(PHOTO, 1.0, 0.0))
                    .child(
                        rect()
                            .width(Size::px(GREETINGS_COLUMN_WIDTH))
                            .height(Size::px(GREETINGS_GLASS_PHOTO_HEIGHT)),
                    )
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::fill())
                            .background(color(GREETINGS_GLASS_FOOTER))
                            .padding(Gaps::new(
                                GREETINGS_GLASS_FOOTER_TOP,
                                GREETINGS_GLASS_FOOTER_INSET,
                                0.0,
                                GREETINGS_GLASS_FOOTER_INSET,
                            ))
                            .child(
                                Text::new(self.page)
                                    .font(ctdesign::TITLE)
                                    .bold(true)
                                    .foreground_style(ShapeStyle::Color(ink_over(
                                        GREETINGS_GLASS_FOOTER,
                                    ))),
                            ),
                    )
                    .child(
                        HStack::new()
                            .position(
                                Position::new_absolute()
                                    .top(GREETINGS_GLASS_INSET)
                                    .left(GREETINGS_GLASS_INSET),
                            )
                            .spacing(GREETINGS_GLASS_INSET)
                            .child(
                                glass(0, first)
                                    .child(icon(Symbol::SquareAndArrowUp))
                                    .child(icon(Symbol::Ellipsis)),
                            )
                            .child(glass(1, second).child(icon(Symbol::SquareOnSquare)))
                            .child(
                                glass(2, search)
                                    .main_align(Alignment::Start)
                                    .padding(Gaps::new(0.0, 0.0, 0.0, GREETINGS_GLASS_INSET))
                                    .spacing(ctdesign::SPACE_2)
                                    .child(icon(Symbol::MagnifyingGlass))
                                    .child(
                                        Text::new(tr!("greetings-glass-search"))
                                            .foreground_style(ShapeStyle::Color(ink)),
                                    ),
                            ),
                    ),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .height(Size::px(GREETINGS_GLASS_TRACK))
                    .corner_radius(GREETINGS_GLASS_TRACK / 2.0)
                    .background(color(Rgba {
                        a: Palette::current().system_fill.a * GREETINGS_GLASS_TRACK_OPACITY,
                        ..Palette::current().system_fill
                    }))
                    .main_align(Alignment::Center)
                    .cross_align(Alignment::Center)
                    .spacing(ctdesign::SPACE_2)
                    .child(Image::system(Symbol::CapsuleOnRectangle).size(GREETINGS_GLASS_ICON))
                    .child(
                        Slider::new(tr!("greetings-glass"), amount)
                            .range(0.0..=1.0)
                            .continuous(false)
                            .style(|style| SliderStyle {
                                width: GREETINGS_GLASS_SLIDER_WIDTH,
                                ..style
                            }),
                    )
                    .child(
                        Image::system(Symbol::CapsuleOnRectangleFill).size(GREETINGS_GLASS_ICON),
                    ),
            )
    }
}

fn categories(choices: Choices) -> impl IntoElement {
    let palette = Palette::current();
    HStack::new().spacing(GREETINGS_ACCESS_TILE_GAP).children(
        CATEGORY_SYMBOLS
            .iter()
            .enumerate()
            .map(move |(index, symbol)| {
                let title = category_text(index).0;
                let symbol = match symbol {
                    Some(data) => {
                        Image::data(*data).rendering_mode(TemplateRenderingMode::Template)
                    }
                    None => Image::system(Symbol::Eye),
                };
                Button::new(title)
                    .style(|style| ButtonStyle {
                        height: GREETINGS_ACCESS_TILE,
                        padding_x: 0.0,
                        shape: Shape::RoundedRectangle {
                            radius: GREETINGS_ACCESS_TILE_RADIUS,
                            style: CornerStyle::Continuous,
                        },
                        background: StateValue::new(ShapeStyle::Role(Role::ContentBackground)),
                        border: Some((ShapeStyle::Role(Role::Separator), 1.0)),
                        shadows: vec![ShadowStyle {
                            color: GREETINGS_ACCESS_TILE_SHADOW,
                            x: 0.0,
                            y: 0.0,
                            blur: GREETINGS_ACCESS_TILE_SHADOW_BLUR,
                            spread: 0.0,
                            inner: false,
                        }],
                        ..style
                    })
                    .label(move || {
                        VStack::new()
                            .width(Size::px(GREETINGS_ACCESS_TILE))
                            .height(Size::px(GREETINGS_ACCESS_TILE))
                            .cross_align(Alignment::Center)
                            .padding(Gaps::new(GREETINGS_ACCESS_TILE_SYMBOL_TOP, 0.0, 0.0, 0.0))
                            .spacing(GREETINGS_ACCESS_TILE_LABEL_GAP)
                            .child(
                                rect()
                                    .width(Size::px(GREETINGS_ACCESS_TILE_SYMBOL))
                                    .height(Size::px(GREETINGS_ACCESS_TILE_SYMBOL))
                                    .center()
                                    .child(
                                        symbol
                                            .clone()
                                            .size(GREETINGS_ACCESS_TILE_SYMBOL)
                                            .color(palette.secondary_label),
                                    ),
                            )
                            .child(Text::new(title).font(GREETINGS_ACCESS_TILE_FONT))
                    })
                    .width(Size::px(GREETINGS_ACCESS_TILE))
                    .on_press(move |_| {
                        let mut chosen = choices.category;
                        chosen.set(Some(index))
                    })
                    .into_element()
            }),
    )
}

fn accessibility(choices: Choices, category: usize) -> impl IntoElement {
    let section = Section::new();
    let section =
        match category {
            VISION => section
                .row(
                    Row::new(tr!("greetings-text-size")).stacked().control(
                        Slider::stepped(
                            tr!("greetings-text-size"),
                            TEXT_SIZES.len(),
                            choices.text_size,
                        )
                        .labels(&[tr!("greetings-text-default"), tr!("greetings-text-largest")]),
                    ),
                )
                .row(
                    Row::new(tr!("greetings-contrast"))
                        .control(Switch::new(tr!("greetings-contrast"), choices.contrast)),
                )
                .row(
                    Row::new(tr!("greetings-reduce-transparency")).control(Switch::new(
                        tr!("greetings-reduce-transparency"),
                        choices.reduce_transparency,
                    )),
                )
                .row(
                    Row::new(tr!("greetings-pointer-size")).stacked().control(
                        Slider::new(tr!("greetings-pointer-size"), choices.pointer_size)
                            .range(POINTER_SIZE)
                            .labels(&[
                                tr!("greetings-pointer-normal"),
                                tr!("greetings-pointer-large"),
                            ]),
                    ),
                ),
            COGNITION => section.row(Row::new(tr!("greetings-reduce-motion")).control(
                Switch::new(tr!("greetings-reduce-motion"), choices.reduced_motion),
            )),
            _ => return rect().into_element(),
        };
    Form::new().section(section).into_element()
}

#[derive(PartialEq)]
struct Look {
    choices: Choices,
}

impl Component for Look {
    fn render(&self) -> impl IntoElement {
        let choices = self.choices;
        use_side_effect(move || {
            choices.scheme.read();
            choices.store_scheme();
        });
        let desktop = use_hook(wallpaper_picture);
        let thumbnail = |halves: &[Miniature]| thumbnail(desktop.clone(), halves);
        rect()
            .margin(Gaps::new(GREETINGS_THUMBNAIL_TOP, 0.0, 0.0, 0.0))
            .child(
                ChoiceCards::new(tr!("greetings-look"), self.choices.scheme)
                    .style(|style| ChoiceCardsStyle {
                        card_size: (GREETINGS_THUMBNAIL_WIDTH, GREETINGS_THUMBNAIL_HEIGHT),
                        spacing: GREETINGS_THUMBNAIL_GAP,
                        caption_gap: GREETINGS_THUMBNAIL_CAPTION_GAP,
                        card_border: None,
                        selected_caption_font: style.caption_font,
                        ..style
                    })
                    .option(tr!("greetings-light"), thumbnail(&[LIGHT_MINIATURE]))
                    .option(tr!("greetings-dark"), thumbnail(&[DARK_MINIATURE]))
                    .option(
                        tr!("greetings-auto"),
                        thumbnail(&[LIGHT_MINIATURE, DARK_MINIATURE]),
                    ),
            )
    }
}

struct Miniature {
    content: Rgba,
    sidebar: Rgba,
    row: Rgba,
    dock: Rgba,
    icon: Rgba,
}

const LIGHT_MINIATURE: Miniature = Miniature {
    content: GREETINGS_THUMBNAIL_LIGHT_CONTENT,
    sidebar: GREETINGS_THUMBNAIL_LIGHT_SIDEBAR,
    row: GREETINGS_THUMBNAIL_LIGHT_ROW,
    dock: GREETINGS_THUMBNAIL_LIGHT_DOCK,
    icon: GREETINGS_THUMBNAIL_LIGHT_ICON,
};

const DARK_MINIATURE: Miniature = Miniature {
    content: GREETINGS_THUMBNAIL_DARK_CONTENT,
    sidebar: GREETINGS_THUMBNAIL_DARK_SIDEBAR,
    row: GREETINGS_THUMBNAIL_DARK_ROW,
    dock: GREETINGS_THUMBNAIL_DARK_DOCK,
    icon: GREETINGS_THUMBNAIL_DARK_ICON,
};

const DOCK_ICONS: [bool; 10] = [true, true, true, true, true, true, true, false, true, true];

fn thumbnail(desktop: Option<ImageHandle>, halves: &[Miniature]) -> Element {
    let inset = |width: f32| match halves.len() {
        1 => (GREETINGS_THUMBNAIL_WIDTH - width) / 2.0,
        _ => GREETINGS_THUMBNAIL_HALF_INSET,
    };
    HStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .spacing(halves.len().saturating_sub(1) as f32)
        .background(color(WHITE))
        .children(halves.iter().map(|half| {
            rect()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .overflow(Overflow::Clip)
                .background(color(DESKTOP_BACKGROUND))
                .maybe_child(desktop.clone().map(|desktop| {
                    image(desktop)
                        .width(Size::px(GREETINGS_THUMBNAIL_WIDTH))
                        .height(Size::px(GREETINGS_THUMBNAIL_HEIGHT))
                        .aspect_ratio(AspectRatio::Max)
                        .image_cover(ImageCover::Center)
                }))
                .child(
                    miniature_window(half).position(
                        Position::new_absolute()
                            .left(inset(GREETINGS_THUMBNAIL_WINDOW[0]))
                            .top(GREETINGS_THUMBNAIL_WINDOW_TOP),
                    ),
                )
                .child(
                    miniature_dock(half).position(
                        Position::new_absolute()
                            .left(inset(GREETINGS_THUMBNAIL_DOCK[0]))
                            .top(
                                GREETINGS_THUMBNAIL_WINDOW_TOP
                                    + GREETINGS_THUMBNAIL_WINDOW[1]
                                    + GREETINGS_THUMBNAIL_DOCK_GAP,
                            ),
                    ),
                )
                .into_element()
        }))
        .into_element()
}

fn miniature_window(look: &Miniature) -> Rect {
    let [light_left, light_top] = GREETINGS_THUMBNAIL_LIGHT_INSET;
    let [row_left, row_top] = GREETINGS_THUMBNAIL_ROW_INSET;
    rect()
        .width(Size::px(GREETINGS_THUMBNAIL_WINDOW[0]))
        .height(Size::px(GREETINGS_THUMBNAIL_WINDOW[1]))
        .direction(Direction::Horizontal)
        .child(
            rect()
                .width(Size::px(GREETINGS_THUMBNAIL_SIDEBAR))
                .height(Size::fill())
                .corner_radius(CornerRadius::new(
                    GREETINGS_THUMBNAIL_WINDOW_RADIUS,
                    0.0,
                    0.0,
                    GREETINGS_THUMBNAIL_WINDOW_RADIUS,
                ))
                .background(color(look.sidebar))
                .children(
                    [
                        GREETINGS_THUMBNAIL_CLOSE,
                        GREETINGS_THUMBNAIL_MINIMIZE,
                        GREETINGS_THUMBNAIL_ZOOM,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(index, light)| {
                        rect()
                            .position(
                                Position::new_absolute()
                                    .left(
                                        light_left + index as f32 * GREETINGS_THUMBNAIL_LIGHT_PITCH,
                                    )
                                    .top(light_top),
                            )
                            .width(Size::px(GREETINGS_THUMBNAIL_LIGHT))
                            .height(Size::px(GREETINGS_THUMBNAIL_LIGHT))
                            .corner_radius(GREETINGS_THUMBNAIL_LIGHT / 2.0)
                            .background(color(light))
                            .into_element()
                    }),
                )
                .child(
                    rect()
                        .position(Position::new_absolute().left(row_left).top(row_top))
                        .width(Size::px(GREETINGS_THUMBNAIL_ROW[0]))
                        .height(Size::px(GREETINGS_THUMBNAIL_ROW[1]))
                        .corner_radius(GREETINGS_THUMBNAIL_ROW[1] / 2.0)
                        .background(color(look.row)),
                ),
        )
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .corner_radius(CornerRadius::new(
                    0.0,
                    GREETINGS_THUMBNAIL_WINDOW_RADIUS,
                    GREETINGS_THUMBNAIL_WINDOW_RADIUS,
                    0.0,
                ))
                .background(color(look.content)),
        )
}

fn miniature_dock(look: &Miniature) -> Rect {
    rect().child(
        rect()
            .width(Size::px(GREETINGS_THUMBNAIL_DOCK[0]))
            .height(Size::px(GREETINGS_THUMBNAIL_DOCK[1]))
            .padding(Gaps::new(0.0, 0.0, 0.0, GREETINGS_THUMBNAIL_DOCK_INSET))
            .corner_radius(GREETINGS_THUMBNAIL_DOCK_RADIUS)
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .background(color(look.dock))
            .children(DOCK_ICONS.iter().map(|icon| {
                rect()
                    .width(Size::px(match icon {
                        true => GREETINGS_THUMBNAIL_ICON_PITCH,
                        false => GREETINGS_THUMBNAIL_SEPARATOR_PITCH,
                    }))
                    .child(
                        rect()
                            .width(Size::px(match icon {
                                true => GREETINGS_THUMBNAIL_ICON,
                                false => 1.0,
                            }))
                            .height(Size::px(GREETINGS_THUMBNAIL_ICON))
                            .corner_radius(GREETINGS_THUMBNAIL_ICON_RADIUS)
                            .background(color(look.icon)),
                    )
                    .into_element()
            })),
    )
}

#[derive(PartialEq)]
struct TimeZones {
    choices: Choices,
}

impl Component for TimeZones {
    fn render(&self) -> impl IntoElement {
        let choices = self.choices;
        use_hook(move || {
            if choices.zones.peek().is_empty() {
                ask_zones(
                    choices.simulate,
                    choices.zones,
                    choices.current_zone,
                    choices.zone,
                );
            }
        });
        let zones = choices.zones.read().clone();
        let current = choices.current_zone.read().clone();
        VStack::new()
            .width(Size::px(GREETINGS_TIME_ZONE_WIDTH))
            .cross_align(Alignment::Start)
            .spacing(ctdesign::SPACE_3)
            .child(match zones.is_empty() {
                true => Text::new(tr!("greetings-time-zone-unavailable")).into_element(),
                false => List::new(
                    tr!("greetings-time-zone"),
                    zones.iter().map(|zone| zone.replace('_', " ")).collect(),
                )
                .selection(choices.zone)
                .width(Size::fill())
                .height(Size::px(GREETINGS_TIME_ZONE_LIST_HEIGHT))
                .into_element(),
            })
            .child(
                Text::new(tr!("greetings-time-zone-hint"))
                    .font(ctdesign::FOOTNOTE)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .width(Size::fill()),
            )
            .child(
                Form::new().section(
                    Section::new()
                        .row(
                            Row::new(tr!("greetings-time-zone-automatic")).control(Switch::new(
                                tr!("greetings-time-zone-automatic"),
                                choices.automatic_zone,
                            )),
                        )
                        .row(
                            Row::new(tr!("greetings-time-zone-row")).control(
                                Text::new(
                                    current.map_or_else(
                                        || "—".to_owned(),
                                        |zone| zone.replace('_', " "),
                                    ),
                                )
                                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                            ),
                        ),
                ),
            )
    }
}
