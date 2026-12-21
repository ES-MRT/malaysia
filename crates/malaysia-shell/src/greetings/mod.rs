use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::time::Duration;

use bk::app::Shortcut;
use bk::choices::{ChoiceCards, ColorWell};
use bk::patterns::language::write_language;
use bk::platform::{RunError, Timers};
use bk::prelude::*;
use bk::progress::Spinner;
use bk::style::text;
use bk::styles::{Animation, CornerStyle, Shape, StateValue, TableStyle};
use bk::styles::{ChoiceCardsStyle, SliderStyle};
use bk::theme::use_appearance;
use bk::views::feedback::Alert;
use ctappearance::{ColorScheme, load_appearance, xdg};
use ctdesign::{ACCENT_SWATCHES, Rgba, TEXT_SIZES};
use cursetools::bus::{self, Feed, Live, use_live};
use cursetools::nm::{self, Join, Joined, Link, Network, Nm};
use freya_core::integration::AppComponent;
use malaysia_config::{Accessibility, POINTER_SIZE};
use malaysia_design::{
    GREETINGS_ACCOUNT_MS, GREETINGS_AGE_RADIUS, GREETINGS_AGE_ROW, GREETINGS_ARROW,
    GREETINGS_ARROW_BOTTOM, GREETINGS_ARROW_INSET, GREETINGS_BACK_CHEVRON, GREETINGS_BUTTON_GAP,
    GREETINGS_BUTTON_HEIGHT, GREETINGS_BUTTON_WIDTH, GREETINGS_CHECK_INDENT,
    GREETINGS_COLUMN_SYMBOL, GREETINGS_COLUMN_SYMBOL_TOP, GREETINGS_COLUMN_TITLE_GAP,
    GREETINGS_COLUMN_TITLE_TOP, GREETINGS_COLUMN_WIDTH, GREETINGS_CONTENT_GAP, GREETINGS_GLASS_BAR,
    GREETINGS_GLASS_BLUR, GREETINGS_GLASS_CLEAR, GREETINGS_GLASS_ICON,
    GREETINGS_GLASS_PREVIEW_HEIGHT, GREETINGS_GLASS_RADIUS, GREETINGS_GLASS_SWATCH,
    GREETINGS_GLASS_TINTED, GREETINGS_HEIGHT, GREETINGS_HELLO_SCALE, GREETINGS_HELLO_WORD_MS,
    GREETINGS_HELLO_WRITE_MS, GREETINGS_LIST_HEIGHT, GREETINGS_LIST_WIDTH, GREETINGS_NEXT_INSET,
    GREETINGS_RADIUS, GREETINGS_SHADOW, GREETINGS_SHADOW_BLUR, GREETINGS_START_BOTTOM,
    GREETINGS_SYMBOL, GREETINGS_SYMBOL_TOP, GREETINGS_TERMS_HEIGHT, GREETINGS_THUMBNAIL_DESKTOP,
    GREETINGS_THUMBNAIL_DOCK, GREETINGS_THUMBNAIL_DOCK_GAP, GREETINGS_THUMBNAIL_HALF_INSET,
    GREETINGS_THUMBNAIL_HEIGHT, GREETINGS_THUMBNAIL_WIDTH, GREETINGS_THUMBNAIL_WINDOW,
    GREETINGS_THUMBNAIL_WINDOW_TOP, GREETINGS_TIME_ZONE_LIST_HEIGHT, GREETINGS_TITLE_GAP,
    GREETINGS_VOICE_TOP, GREETINGS_VOICE_WIDTH, GREETINGS_WALLPAPER_BLUR, GREETINGS_WIDTH,
    SHELL_BG_DARK, SHELL_BG_LIGHT,
};
use torin::prelude::{Gaps, Position};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

mod time_zone;

use crate::layer::{self, Strip};
use crate::localize::tr;
use crate::lock::wallpaper;

const HELLOS: [&str; 10] = [
    "hello",
    "hola",
    "bonjour",
    "hallo",
    "ciao",
    "olá",
    "hej",
    "привет",
    "γεια σου",
    "merhaba",
];
const LANGUAGES: [(&str, &str); 2] = [("es", "Español"), ("en", "English")];
const PREVIEW: &str = "--preview";
const AFTER_LANGUAGE: &str = "--after-language";
const WHITE: Rgba = Rgba::rgb8(255, 255, 255);
const GLOBE: &[u8] = include_bytes!("globe.svg");
const LICENSE: &str = include_str!("../../../../LICENSE");
const AGES: [&str; 3] = ["child", "teen", "adult"];

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Hello,
    Language,
    Accessibility,
    Wifi,
    Account,
    Terms,
    Age,
    Look,
    Location,
    TimeZone,
    Analytics,
    ScreenTime,
    Voice,
    Encryption,
    Updates,
    Glass,
    Welcome,
}

pub fn run(arguments: &[String]) -> Result<(), RunError> {
    let preview = arguments.iter().any(|argument| argument == PREVIEW);
    if !preview && done_mark().exists() {
        return Ok(());
    }
    let first = match arguments.iter().any(|argument| argument == AFTER_LANGUAGE) {
        true => Step::Accessibility,
        false => Step::Hello,
    };
    let strip = Strip {
        namespace: "greetings",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        size: (0, 0),
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::Exclusive,
        plate: None,
    };
    layer::run(strip, move |_, _| {
        AppComponent::new(Greetings { preview, first })
    })
}

fn done_mark() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|state| state.is_absolute())
        .or_else(|| xdg::home().map(|home| home.join(".local/state")))
        .unwrap_or_else(|| PathBuf::from(".local/state"))
        .join("malaysia/greetings-done")
}

fn finish(preview: bool) -> ! {
    if !preview {
        let mark = done_mark();
        let marked = mark
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&mark, ""));
        if let Err(error) = marked {
            eprintln!("greetings could not mark {}: {error}", mark.display());
        }
    }
    std::process::exit(0)
}

fn restart_in(language: &str, preview: bool) {
    let failed = std::env::current_exe().map_or_else(
        |error| error,
        |exe| {
            let mut command = std::process::Command::new(exe);
            command
                .args(["greetings", AFTER_LANGUAGE])
                .env("LC_ALL", language);
            if preview {
                command.arg(PREVIEW);
            }
            command.exec()
        },
    );
    eprintln!("greetings did not restart: {failed}");
}

fn store(domain: &str, key: &str, value: impl Into<malaysia_config::StoredValue>) {
    if let Err(error) = malaysia_config::store(domain, key, value) {
        eprintln!("greetings did not save {domain}.{key}: {error}");
    }
}

fn wifi_needed(nm: &Feed<Nm>, preview: bool) -> bool {
    match nm {
        Feed::Ready(nm) => {
            preview
                || nm.wifi.is_some()
                    && nm
                        .current
                        .as_ref()
                        .is_none_or(|current| current.link != Link::Connected)
        }
        _ => preview,
    }
}

#[derive(PartialEq)]
struct Greetings {
    preview: bool,
    first: Step,
}

#[derive(Clone, Copy, PartialEq)]
struct Choices {
    language: State<Vec<usize>>,
    text_size: State<f32>,
    contrast: State<bool>,
    reduced_motion: State<bool>,
    pointer_size: State<f32>,
    scheme: State<usize>,
    accent: State<Option<usize>>,
    network: State<Vec<usize>>,
    age: State<usize>,
    location: State<bool>,
    analytics: State<bool>,
    crash_data: State<bool>,
    screen_time: State<bool>,
    voice: State<bool>,
    encryption: State<bool>,
    updates_installed: State<bool>,
    zones: State<Vec<String>>,
    current_zone: State<Option<String>>,
    zone: State<Vec<usize>>,
    automatic_zone: State<bool>,
    glass: State<f32>,
}

fn use_choices() -> Choices {
    let (appearance, accessibility) = use_hook(|| (load_appearance(), Accessibility::load()));
    let language = LANGUAGES
        .iter()
        .position(|(code, _)| tr!("greetings-language-code") == *code)
        .unwrap_or_default();
    let accent = appearance.accent_color.map_or(Some(0), |[r, g, b]| {
        let chosen = Rgba { r, g, b, a: 1.0 }.to_rgba8();
        ACCENT_SWATCHES
            .iter()
            .position(|(_, swatch)| swatch.to_rgba8() == chosen)
            .map(|index| index + 1)
    });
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
        pointer_size: use_state(|| accessibility.pointer_size),
        scheme: use_state(|| match appearance.automatic_scheme {
            true => 2,
            false => usize::from(appearance.color_scheme.is_dark()),
        }),
        accent: use_state(|| accent),
        network: use_state(Vec::new),
        age: use_state(|| AGES.len() - 1),
        location: use_state(|| false),
        analytics: use_state(|| false),
        crash_data: use_state(|| false),
        screen_time: use_state(|| false),
        voice: use_state(|| false),
        encryption: use_state(|| false),
        updates_installed: use_state(|| true),
        zones: use_state(Vec::new),
        current_zone: use_state(|| None),
        zone: use_state(Vec::new),
        automatic_zone: use_state(|| false),
        glass: use_state(|| appearance.glass_tint),
    }
}

fn accent_color(index: Option<usize>) -> Option<[f32; 3]> {
    let swatch = ACCENT_SWATCHES.get(index?.checked_sub(1)?)?.1;
    Some([swatch.r, swatch.g, swatch.b])
}

impl Choices {
    fn language_code(self) -> &'static str {
        LANGUAGES[self.language.peek().first().copied().unwrap_or_default()].0
    }

    fn shown(self) {
        use_appearance(move |config| {
            config.text_size = TEXT_SIZES[*self.text_size.read() as usize];
            config.contrast = *self.contrast.read();
            config.reduced_motion = *self.reduced_motion.read();
            config.glass_tint = *self.glass.read();
            let scheme = *self.scheme.read();
            config.automatic_scheme = scheme == 2;
            if scheme < 2 {
                config.color_scheme = [ColorScheme::Light, ColorScheme::Dark][scheme];
            }
            if let Some(accent) = *self.accent.read() {
                config.accent_color = accent_color(Some(accent));
            }
        });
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
                store("accessibility", "pointer-size", *self.pointer_size.peek());
            }
            Step::Look => {
                let scheme = *self.scheme.peek();
                if let Err(error) = malaysia_config::store_scheme(scheme == 2, scheme == 1) {
                    eprintln!("greetings did not save the appearance: {error}");
                }
                match accent_color(*self.accent.peek()) {
                    Some(color) => store("appearance", "accent_color", color.to_vec()),
                    None if *self.accent.peek() == Some(0) => {
                        if let Err(error) = malaysia_config::unset("appearance", "accent_color") {
                            eprintln!("greetings did not save the accent color: {error}");
                        }
                    }
                    None => {}
                }
            }
            Step::Terms => store("greetings", "license_accepted", true),
            Step::Age => store("greetings", "age_range", AGES[*self.age.peek()]),
            Step::Location => store("greetings", "location", *self.location.peek()),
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
                    time_zone::set(zone);
                }
            }
            Step::Analytics => {
                store("greetings", "analytics", *self.analytics.peek());
                store("greetings", "crash_data", *self.crash_data.peek());
            }
            Step::ScreenTime => store("greetings", "screen_time", *self.screen_time.peek()),
            Step::Voice => store("greetings", "voice_assistant", *self.voice.peek()),
            Step::Encryption => store("greetings", "disk_encryption", *self.encryption.peek()),
            Step::Updates => store(
                "greetings",
                "automatic_updates",
                ["download", "install"][usize::from(*self.updates_installed.peek())],
            ),
            Step::Hello | Step::Wifi | Step::Account | Step::Welcome => {}
        }
    }
}

impl App for Greetings {
    fn render(&self) -> impl IntoElement {
        let preview = self.preview;
        let step = use_state(|| self.first);
        let choices = use_choices();
        choices.shown();
        let asking = use_state(|| false);
        let nm: Live<Nm> = use_live();
        nm.start(nm::watch);
        let current = *step.read();
        let wifi_shown = current == Step::Wifi || wifi_needed(&nm.feed.read(), preview);
        let order: Vec<Step> = [
            Step::Hello,
            Step::Language,
            Step::Accessibility,
            Step::Wifi,
            Step::Account,
            Step::Terms,
            Step::Age,
            Step::Look,
            Step::Location,
            Step::TimeZone,
            Step::Analytics,
            Step::ScreenTime,
            Step::Voice,
            Step::Encryption,
            Step::Updates,
            Step::Glass,
            Step::Welcome,
        ]
        .into_iter()
        .filter(|shown| *shown != Step::Wifi || wifi_shown)
        .collect();
        let at = order
            .iter()
            .position(|shown| *shown == current)
            .unwrap_or_default();
        let next = order.get(at + 1).copied();
        let back = at
            .checked_sub(1)
            .map(|before| order[before])
            .filter(|before| *before != Step::Hello);
        let advance = move || {
            let mut step = step;
            if !preview {
                choices.apply(current);
            }
            match (current, next) {
                (Step::Language, _) => restart_in(choices.language_code(), preview),
                (_, Some(next)) => step.set(next),
                (_, None) => finish(preview),
            }
        };
        let blur = bk::animation::use_animated(
            match current {
                Step::Hello | Step::Welcome => 0.0,
                _ => GREETINGS_WALLPAPER_BLUR,
            },
            Animation::Ease {
                duration_ms: ctdesign::DURATION_SLOW_MS,
            },
        );
        rect()
            .expanded()
            .center()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Enter) && current == Step::Hello {
                    advance();
                }
            })
            .child(wallpaper())
            .child(
                rect()
                    .position(Position::new_global())
                    .layer(-1)
                    .width(Size::window_percent(100.0))
                    .height(Size::window_percent(100.0))
                    .backdrop_blur(blur),
            )
            .child(match current {
                Step::Hello => hello(advance).into_element(),
                Step::Welcome => welcome(advance).into_element(),
                _ => card(
                    step,
                    choices,
                    nm,
                    preview,
                    asking,
                    back.map(|back| {
                        move || {
                            let mut step = step;
                            step.set(back)
                        }
                    }),
                    advance,
                )
                .into_element(),
            })
    }
}

fn hello(advance: impl Fn() + 'static) -> impl IntoElement {
    let word = use_state(|| 0usize);
    use_hook(move || {
        Timers::get().every(Duration::from_millis(GREETINGS_HELLO_WORD_MS), move || {
            let mut word = word;
            let next = (*word.peek() + 1) % HELLOS.len();
            word.set(next);
        });
    });
    let index = *word.read();
    VStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .cross_align(Alignment::Center)
        .child(Spacer::new())
        .child(rect().key(index).child(Written {
            word: HELLOS[index],
            delay_ms: 0,
        }))
        .child(Spacer::new())
        .child(
            Button::new(tr!("greetings-continue"))
                .style(ButtonStyle::glass)
                .on_press(move |_| advance()),
        )
        .padding(Gaps::new(0.0, 0.0, GREETINGS_START_BOTTOM, 0.0))
}

fn welcome(advance: impl Fn() + 'static) -> impl IntoElement {
    VStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .cross_align(Alignment::Center)
        .child(Spacer::new())
        .child(Written {
            word: tr!("greetings-welcome-first"),
            delay_ms: 0,
        })
        .child(Written {
            word: tr!("greetings-welcome-second"),
            delay_ms: GREETINGS_HELLO_WRITE_MS,
        })
        .child(Spacer::new())
        .child(
            Button::new(tr!("greetings-start"))
                .style(ButtonStyle::glass)
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                .on_press(move |_| advance()),
        )
        .padding(Gaps::new(0.0, 0.0, GREETINGS_START_BOTTOM, 0.0))
}

#[derive(PartialEq)]
struct Written {
    word: &'static str,
    delay_ms: u64,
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
        let width = use_state(|| 0.0f32);
        let revealed = bk::animation::use_animated(
            f32::from(u8::from(*started.read())),
            Animation::Ease {
                duration_ms: GREETINGS_HELLO_WRITE_MS,
            },
        );
        rect()
            .width(Size::px(*width.read() * revealed))
            .overflow(Overflow::Clip)
            .child(
                rect()
                    .on_sized(move |event: Event<SizedEventData>| {
                        let mut width = width;
                        width.set_if_modified(event.area.width());
                    })
                    .child(text(
                        self.word,
                        ctdesign::LARGE_TITLE.scaled(GREETINGS_HELLO_SCALE),
                        WHITE,
                    )),
            )
    }
}

fn card(
    steps: State<Step>,
    choices: Choices,
    nm: Live<Nm>,
    preview: bool,
    asking: State<bool>,
    back: Option<impl Fn() + Clone + 'static>,
    advance: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    let step = *steps.peek();
    let palette = Palette::current();
    let (symbol, title, detail) = match step {
        Step::Language => (None, tr!("greetings-language"), None),
        Step::Account => (
            Some(Symbol::PersonCropCircle),
            tr!("greetings-account"),
            Some(tr!("greetings-account-detail")),
        ),
        Step::Terms => (
            None,
            tr!("greetings-terms"),
            Some(tr!("greetings-terms-detail")),
        ),
        Step::Age => (
            Some(Symbol::Person2),
            tr!("greetings-age"),
            Some(tr!("greetings-age-detail")),
        ),
        Step::Location => (
            Some(Symbol::PaperPlane),
            tr!("greetings-location"),
            Some(tr!("greetings-location-detail")),
        ),
        Step::TimeZone => (None, tr!("greetings-time-zone"), None),
        Step::Glass => (
            None,
            tr!("greetings-glass"),
            Some(tr!("greetings-glass-detail")),
        ),
        Step::Analytics => (
            Some(Symbol::SlidersVertical),
            tr!("greetings-analytics"),
            Some(tr!("greetings-analytics-detail")),
        ),
        Step::ScreenTime => (
            Some(Symbol::Timer),
            tr!("greetings-screen-time"),
            Some(tr!("greetings-screen-time-detail")),
        ),
        Step::Voice => (
            Some(Symbol::Waveform),
            tr!("greetings-voice"),
            Some(tr!("greetings-voice-detail")),
        ),
        Step::Encryption => (
            Some(Symbol::LockFill),
            tr!("greetings-encryption"),
            Some(tr!("greetings-encryption-detail")),
        ),
        Step::Updates => (
            Some(Symbol::GearShape),
            tr!("greetings-updates"),
            Some(tr!("greetings-updates-detail")),
        ),
        Step::Accessibility => (
            Some(Symbol::Accessibility),
            tr!("greetings-accessibility"),
            Some(tr!("greetings-accessibility-detail")),
        ),
        Step::Wifi => (
            Some(Symbol::Wifi),
            tr!("greetings-wifi"),
            Some(tr!("greetings-wifi-detail")),
        ),
        Step::Look => (
            None,
            tr!("greetings-look"),
            Some(tr!("greetings-look-detail")),
        ),
        Step::Welcome | Step::Hello => (None, "", None),
    };
    let content = match step {
        Step::Language => List::new(
            tr!("greetings-language"),
            LANGUAGES
                .iter()
                .map(|(_, name)| (*name).to_owned())
                .collect(),
        )
        .style(|_| TableStyle {
            selected_row_background: StateValue::new(ShapeStyle::Role(Role::SelectedContent)),
            selected_label: StateValue::new(ShapeStyle::Role(Role::OnSelectedContent)),
            row_separator: None,
            ..TableStyle::bordered_list()
        })
        .row(|index| {
            Text::new(LANGUAGES[index].1)
                .width(Size::fill())
                .text_align(TextAlign::Center)
        })
        .selection(choices.language)
        .width(Size::px(GREETINGS_LIST_WIDTH))
        .height(Size::px(GREETINGS_LIST_HEIGHT))
        .into_element(),
        Step::Accessibility => accessibility(choices).into_element(),
        Step::Wifi => WifiNetworks {
            nm,
            chosen: choices.network,
            preview,
            advance: Callback::new({
                let advance = advance.clone();
                move |()| advance()
            }),
        }
        .into_element(),
        Step::Look => look(choices).into_element(),
        Step::Terms => terms().into_element(),
        Step::TimeZone => TimeZones { choices }.into_element(),
        Step::Glass => glass(choices.glass).into_element(),
        Step::Age => ages(choices.age, advance.clone()).into_element(),
        Step::Location => {
            Checkbox::new(tr!("greetings-location-enable"), choices.location).into_element()
        }
        Step::Analytics => VStack::new()
            .cross_align(Alignment::Start)
            .spacing(ctdesign::SPACE_4)
            .child(choice(
                tr!("greetings-analytics-share"),
                tr!("greetings-analytics-share-detail"),
                choices.analytics,
            ))
            .child(choice(
                tr!("greetings-analytics-crash"),
                tr!("greetings-analytics-crash-detail"),
                choices.crash_data,
            ))
            .into_element(),
        Step::Account => Preparing {
            advance: Callback::new({
                let advance = advance.clone();
                move |()| advance()
            }),
        }
        .into_element(),
        Step::ScreenTime
        | Step::Voice
        | Step::Encryption
        | Step::Updates
        | Step::Welcome
        | Step::Hello => rect().into_element(),
    };
    let leading = match step {
        Step::Voice => Some(decline(
            tr!("greetings-later"),
            choices.voice,
            advance.clone(),
        )),
        Step::Glass => Some(
            capsule(tr!("greetings-accessibility"))
                .on_press(move |_| {
                    let mut steps = steps;
                    steps.set(Step::Accessibility)
                })
                .into_element(),
        ),
        Step::Updates => Some(decline(
            tr!("greetings-updates-download"),
            choices.updates_installed,
            advance.clone(),
        )),
        Step::Account => Some(
            HStack::new()
                .spacing(ctdesign::SPACE_2)
                .cross_align(Alignment::Center)
                .child(Spinner::new(tr!("greetings-account-preparing")))
                .child(
                    Text::new(tr!("greetings-account-preparing"))
                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                )
                .into_element(),
        ),
        _ => None,
    };
    let previous = back.clone();
    let main = match step {
        Step::Terms => Some(
            HStack::new()
                .spacing(GREETINGS_BUTTON_GAP)
                .maybe_child(previous.map(|previous| {
                    capsule(tr!("greetings-disagree")).on_press(move |_| previous())
                }))
                .child(
                    capsule(tr!("greetings-agree"))
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .on_press(move |_| {
                            let mut asking = asking;
                            asking.set(true)
                        }),
                )
                .into_element(),
        ),
        Step::ScreenTime => Some(
            HStack::new()
                .spacing(GREETINGS_BUTTON_GAP)
                .child(decline(
                    tr!("greetings-later"),
                    choices.screen_time,
                    advance.clone(),
                ))
                .child(
                    capsule(tr!("greetings-continue"))
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .on_press({
                            let advance = advance.clone();
                            move |_| {
                                let mut screen_time = choices.screen_time;
                                screen_time.set(true);
                                advance()
                            }
                        }),
                )
                .into_element(),
        ),
        Step::Encryption => Some(
            HStack::new()
                .spacing(GREETINGS_BUTTON_GAP)
                .child(capsule(tr!("greetings-not-now")).on_press(move |_| {
                    let mut asking = asking;
                    asking.set(true)
                }))
                .child(
                    capsule(tr!("greetings-turn-on"))
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .on_press({
                            let advance = advance.clone();
                            move |_| {
                                let mut encryption = choices.encryption;
                                encryption.set(true);
                                advance()
                            }
                        }),
                )
                .into_element(),
        ),
        Step::Age => None,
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
        _ => Some(
            capsule(tr!("greetings-continue"))
                .disabled(step == Step::Account)
                .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                .on_press({
                    let advance = advance.clone();
                    move |_| match step {
                        Step::Location if !*choices.location.peek() => {
                            let mut asking = asking;
                            asking.set(true)
                        }
                        Step::Voice => {
                            let mut voice = choices.voice;
                            voice.set(true);
                            advance()
                        }
                        _ => advance(),
                    }
                })
                .into_element(),
        ),
    };
    let language = step == Step::Language;
    let symbol = match (language, symbol) {
        (true, _) => Some(Image::data(GLOBE).rendering_mode(TemplateRenderingMode::Template)),
        (false, symbol) => symbol.map(Image::system),
    }
    .map(|symbol| symbol.color(palette.accent));
    let has_symbol = symbol.is_some();
    let column = match step {
        Step::Voice => GREETINGS_VOICE_WIDTH,
        _ => GREETINGS_COLUMN_WIDTH,
    };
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
            .maybe_child(symbol.map(|symbol| symbol.size(GREETINGS_COLUMN_SYMBOL)))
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
        .background(color(palette.window_background))
        .shadow(
            Shadow::new()
                .blur(GREETINGS_SHADOW_BLUR)
                .color(color(GREETINGS_SHADOW)),
        )
        .cross_align(Alignment::Center)
        .child(header.margin(Gaps::new(
            match (language, has_symbol) {
                (true, _) => GREETINGS_SYMBOL_TOP,
                (false, true) if step == Step::Voice => GREETINGS_VOICE_TOP,
                (false, true) => GREETINGS_COLUMN_SYMBOL_TOP,
                (false, false) => GREETINGS_COLUMN_TITLE_TOP,
            },
            0.0,
            0.0,
            0.0,
        )))
        .child(
            rect()
                .width(if language || step == Step::Look {
                    Size::auto()
                } else {
                    Size::px(column)
                })
                .margin(Gaps::new(GREETINGS_CONTENT_GAP, 0.0, 0.0, 0.0))
                .child(content),
        )
        .maybe_child(
            back.filter(|_| !matches!(step, Step::Terms | Step::Voice))
                .map(|back| {
                    rect()
                        .position(
                            Position::new_absolute()
                                .top(GREETINGS_NEXT_INSET)
                                .left(GREETINGS_NEXT_INSET),
                        )
                        .child(
                            Button::new(tr!("greetings-back"))
                                .style(|style| ButtonStyle {
                                    height: GREETINGS_BUTTON_HEIGHT,
                                    ..style.glass().circular()
                                })
                                .label(move || {
                                    Image::system(Symbol::ChevronLeft)
                                        .size(GREETINGS_BACK_CHEVRON)
                                        .color(palette.label)
                                })
                                .on_press(move |_| back()),
                        )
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
        .alert(asking, move || {
            let (title, detail, confirm) = match step {
                Step::Terms => (tr!("greetings-terms-confirm"), "", tr!("greetings-agree")),
                Step::Location => (
                    tr!("greetings-location-ask"),
                    tr!("greetings-location-ask-detail"),
                    tr!("greetings-location-skip"),
                ),
                _ => (
                    tr!("greetings-encryption-ask"),
                    tr!("greetings-encryption-ask-detail"),
                    tr!("greetings-continue"),
                ),
            };
            let alert = Alert::new(title, detail).confirm(confirm, {
                let advance = advance.clone();
                move |_| advance()
            });
            match step {
                Step::Terms => alert.cancel(tr!("greetings-disagree"), |_| {}),
                Step::Location => alert.cancel(tr!("greetings-location-use"), {
                    let advance = advance.clone();
                    move |_| {
                        let mut location = choices.location;
                        location.set(true);
                        advance()
                    }
                }),
                _ => alert.cancel(tr!("greetings-cancel"), |_| {}),
            }
        })
}

fn capsule(label: &'static str) -> Button {
    Button::new(label)
        .style(|style| ButtonStyle {
            height: GREETINGS_BUTTON_HEIGHT,
            ..style.glass()
        })
        .width(Size::px(GREETINGS_BUTTON_WIDTH))
}

fn decline(label: &'static str, agreed: State<bool>, advance: impl Fn() + 'static) -> Element {
    capsule(label)
        .width(Size::auto())
        .on_press(move |_| {
            let mut agreed = agreed;
            agreed.set(false);
            advance()
        })
        .into_element()
}

fn choice(title: &'static str, detail: &'static str, checked: State<bool>) -> impl IntoElement {
    VStack::new()
        .cross_align(Alignment::Start)
        .child(Checkbox::new(title, checked))
        .child(
            Text::new(detail)
                .font(ctdesign::FOOTNOTE)
                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                .width(Size::fill())
                .margin(Gaps::new(0.0, 0.0, 0.0, GREETINGS_CHECK_INDENT)),
        )
}

fn terms() -> impl IntoElement {
    VStack::new()
        .child(
            ScrollView::new()
                .height(Size::px(GREETINGS_TERMS_HEIGHT))
                .child(
                    VStack::new()
                        .spacing(ctdesign::SPACE_2)
                        .child(
                            Text::new(tr!("greetings-terms-license"))
                                .font(ctdesign::FOOTNOTE)
                                .bold(true)
                                .width(Size::fill()),
                        )
                        .child(
                            Text::new(LICENSE)
                                .font(ctdesign::FOOTNOTE)
                                .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                                .width(Size::fill()),
                        ),
                ),
        )
        .child(
            Text::new(tr!("greetings-terms-footer"))
                .font(ctdesign::FOOTNOTE)
                .width(Size::fill()),
        )
}

fn glass(amount: State<f32>) -> impl IntoElement {
    let palette = Palette::current();
    let tint = *amount.read();
    VStack::new()
        .width(Size::fill())
        .spacing(ctdesign::SPACE_4)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(GREETINGS_GLASS_PREVIEW_HEIGHT))
                .corner_radius(GREETINGS_GLASS_RADIUS)
                .overflow(Overflow::Clip)
                .background(color(GREETINGS_THUMBNAIL_DESKTOP))
                .child(
                    HStack::new()
                        .width(Size::fill())
                        .height(Size::fill())
                        .main_align(Alignment::SpaceEvenly)
                        .cross_align(Alignment::Center)
                        .children(ACCENT_SWATCHES.iter().map(|(_, swatch)| {
                            rect()
                                .width(Size::px(GREETINGS_GLASS_SWATCH))
                                .height(Size::px(GREETINGS_GLASS_SWATCH))
                                .corner_radius(GREETINGS_GLASS_SWATCH / 2.0)
                                .background(color(*swatch))
                                .into_element()
                        })),
                )
                .child(
                    rect()
                        .position(
                            Position::new_absolute()
                                .top(ctdesign::SPACE_2)
                                .left(ctdesign::SPACE_2),
                        )
                        .width(Size::px(GREETINGS_COLUMN_WIDTH - 2.0 * ctdesign::SPACE_2))
                        .height(Size::px(GREETINGS_GLASS_BAR))
                        .corner_radius(GREETINGS_GLASS_BAR / 2.0)
                        .backdrop_blur(GREETINGS_GLASS_BLUR)
                        .background(color(Rgba {
                            a: GREETINGS_GLASS_CLEAR
                                + (GREETINGS_GLASS_TINTED - GREETINGS_GLASS_CLEAR) * tint,
                            ..palette.window_background
                        })),
                ),
        )
        .child(
            HStack::new()
                .cross_align(Alignment::Center)
                .spacing(ctdesign::SPACE_2)
                .child(Image::system(Symbol::CapsuleOnRectangle).size(GREETINGS_GLASS_ICON))
                .child(
                    Slider::new(tr!("greetings-glass"), amount)
                        .range(0.0..=1.0)
                        .style(|style| SliderStyle {
                            width: GREETINGS_COLUMN_WIDTH
                                - 2.0 * (GREETINGS_GLASS_ICON + ctdesign::SPACE_2),
                            ..style
                        }),
                )
                .child(Image::system(Symbol::CapsuleOnRectangleFill).size(GREETINGS_GLASS_ICON)),
        )
}

fn ages(age: State<usize>, advance: impl Fn() + Clone + 'static) -> impl IntoElement {
    let palette = Palette::current();
    VStack::new().spacing(ctdesign::SPACE_3).children(
        [
            (
                tr!("greetings-age-child"),
                tr!("greetings-age-child-detail"),
            ),
            (tr!("greetings-age-teen"), tr!("greetings-age-teen-detail")),
            (
                tr!("greetings-age-adult"),
                tr!("greetings-age-adult-detail"),
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (title, detail))| {
            let advance = advance.clone();
            Button::new(title)
                .style(|style| ButtonStyle {
                    height: GREETINGS_AGE_ROW,
                    shape: Shape::RoundedRectangle {
                        radius: GREETINGS_AGE_RADIUS,
                        style: CornerStyle::Continuous,
                    },
                    ..style.glass()
                })
                .width(Size::fill())
                .label(move || {
                    HStack::new()
                        .width(Size::fill())
                        .spacing(ctdesign::SPACE_3)
                        .cross_align(Alignment::Center)
                        .child(
                            Image::system(Symbol::Person)
                                .size(ctdesign::SPACE_4)
                                .color(palette.accent),
                        )
                        .child(
                            VStack::new()
                                .cross_align(Alignment::Start)
                                .child(Text::new(title))
                                .child(
                                    Text::new(detail)
                                        .font(ctdesign::FOOTNOTE)
                                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
                                ),
                        )
                        .child(Spacer::new())
                        .child(Image::system(Symbol::ChevronRight).color(palette.secondary_label))
                })
                .on_press(move |_| {
                    let mut age = age;
                    age.set(index);
                    advance()
                })
                .into_element()
        }),
    )
}

#[derive(PartialEq)]
struct Preparing {
    advance: Callback<(), ()>,
}

impl Component for Preparing {
    fn render(&self) -> impl IntoElement {
        let advance = self.advance.clone();
        use_hook(move || {
            Timers::get().after(Duration::from_millis(GREETINGS_ACCOUNT_MS), move || {
                advance.call(())
            });
        });
        rect()
    }
}

fn accessibility(choices: Choices) -> impl IntoElement {
    Form::new().section(
        Section::new()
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
                Row::new(tr!("greetings-reduce-motion")).control(Switch::new(
                    tr!("greetings-reduce-motion"),
                    choices.reduced_motion,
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
    )
}

fn look(choices: Choices) -> impl IntoElement {
    VStack::new()
        .cross_align(Alignment::Center)
        .spacing(ctdesign::SPACE_4)
        .child(
            ChoiceCards::new(tr!("greetings-look"), choices.scheme)
                .style(|style| ChoiceCardsStyle {
                    card_size: (GREETINGS_THUMBNAIL_WIDTH, GREETINGS_THUMBNAIL_HEIGHT),
                    spacing: GREETINGS_BUTTON_GAP,
                    ..style
                })
                .option(tr!("greetings-light"), thumbnail(&[SHELL_BG_LIGHT]))
                .option(tr!("greetings-dark"), thumbnail(&[SHELL_BG_DARK]))
                .option(
                    tr!("greetings-auto"),
                    thumbnail(&[SHELL_BG_LIGHT, SHELL_BG_DARK]),
                ),
        )
        .child(
            HStack::new()
                .spacing(ctdesign::SPACE_2)
                .cross_align(Alignment::Center)
                .child(Text::new(tr!("greetings-accent")))
                .child(
                    ColorWell::accents(tr!("greetings-accent"), choices.accent)
                        .multicolor(tr!("greetings-multicolor")),
                ),
        )
}

fn thumbnail(halves: &[Rgba]) -> impl IntoElement {
    HStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .children(halves.iter().map(|half| {
            rect()
                .width(Size::percent(100.0 / halves.len() as f32))
                .height(Size::fill())
                .overflow(Overflow::Clip)
                .background(color(GREETINGS_THUMBNAIL_DESKTOP))
                .cross_align(match halves.len() {
                    1 => Alignment::Center,
                    _ => Alignment::Start,
                })
                .padding(Gaps::new(
                    0.0,
                    0.0,
                    0.0,
                    match halves.len() {
                        1 => 0.0,
                        _ => GREETINGS_THUMBNAIL_HALF_INSET,
                    },
                ))
                .child(
                    rect()
                        .width(Size::px(GREETINGS_THUMBNAIL_WINDOW[0]))
                        .height(Size::px(GREETINGS_THUMBNAIL_WINDOW[1]))
                        .margin(Gaps::new(GREETINGS_THUMBNAIL_WINDOW_TOP, 0.0, 0.0, 0.0))
                        .corner_radius(ctdesign::SPACE_2)
                        .background(color(*half)),
                )
                .child(
                    rect()
                        .width(Size::px(GREETINGS_THUMBNAIL_DOCK[0]))
                        .height(Size::px(GREETINGS_THUMBNAIL_DOCK[1]))
                        .margin(Gaps::new(GREETINGS_THUMBNAIL_DOCK_GAP, 0.0, 0.0, 0.0))
                        .corner_radius(ctdesign::SPACE_2)
                        .background(color(Rgba { a: 0.5, ..*half })),
                )
                .into_element()
        }))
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
                let (zones, current) = time_zone::zones();
                let mut zone = choices.zone;
                zone.set(
                    current
                        .as_ref()
                        .and_then(|current| zones.iter().position(|zone| zone == current))
                        .into_iter()
                        .collect(),
                );
                let (mut listed, mut known) = (choices.zones, choices.current_zone);
                listed.set(zones);
                known.set(current);
            }
        });
        let zones = choices.zones.read().clone();
        VStack::new()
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
            .child(Form::new().section(Section::new().row(
                Row::new(tr!("greetings-time-zone-automatic")).control(Switch::new(
                    tr!("greetings-time-zone-automatic"),
                    choices.automatic_zone,
                )),
            )))
    }
}

#[derive(PartialEq)]
struct WifiNetworks {
    nm: Live<Nm>,
    chosen: State<Vec<usize>>,
    preview: bool,
    advance: Callback<(), ()>,
}

fn needs_password(network: &Network) -> bool {
    network.locked && network.profile.is_none()
}

fn join(
    device: OwnedObjectPath,
    network: Network,
    password: Option<Zeroizing<String>>,
    advance: Callback<(), ()>,
    mut failure: State<Option<&'static str>>,
) {
    let request = Join {
        device,
        ssid: network.ssid,
        access_point: Some(network.access_point),
        profile: network.profile,
        password,
    };
    bus::run(
        move |bus| nm::join(bus, request),
        move |joined| match joined {
            Ok(Joined::Connected) => advance.call(()),
            Ok(Joined::WrongPassword) => failure.set(Some(tr!("greetings-wifi-wrong"))),
            Ok(Joined::Failed) | Err(_) => failure.set(Some(tr!("greetings-wifi-failed"))),
        },
    );
}

impl Component for WifiNetworks {
    fn render(&self) -> impl IntoElement {
        let password = use_state(bk::password::PasswordField::default);
        let failure = use_state(|| None::<&'static str>);
        let (feed, selection, preview, advance) = (
            self.nm.feed,
            self.chosen,
            self.preview,
            self.advance.clone(),
        );
        use_side_effect({
            let advance = advance.clone();
            move || {
                let index = selection.read().first().copied();
                let Feed::Ready(nm) = feed.peek().clone() else {
                    return;
                };
                let picked = index.and_then(|index| nm.networks.get(index)).cloned();
                if let (Some(network), Some(device), false) = (picked, nm.wifi, preview)
                    && !needs_password(&network)
                {
                    join(device, network, None, advance.clone(), failure);
                }
            }
        });
        let Feed::Ready(nm) = feed.read().clone() else {
            return Text::new(tr!("greetings-wifi-unavailable")).into_element();
        };
        let picked = selection
            .read()
            .first()
            .and_then(|index| nm.networks.get(*index))
            .cloned();
        let locked = picked.clone().filter(needs_password);
        VStack::new()
            .cross_align(Alignment::Center)
            .spacing(ctdesign::SPACE_2)
            .child(
                List::new(
                    tr!("greetings-wifi"),
                    nm.networks
                        .iter()
                        .map(|network| network.name.clone())
                        .collect(),
                )
                .style(|_| TableStyle::bordered_list())
                .selection(selection)
                .width(Size::px(GREETINGS_LIST_WIDTH))
                .height(Size::px(GREETINGS_LIST_HEIGHT)),
            )
            .maybe_child(locked.map(|network| {
                let device = nm.wifi.clone();
                SecureField::new(password, tr!("greetings-wifi-password"))
                    .width(Size::px(GREETINGS_LIST_WIDTH))
                    .on_submit(move |secret| {
                        if let (Some(device), false) = (device.clone(), preview) {
                            join(
                                device,
                                network.clone(),
                                Some(secret),
                                advance.clone(),
                                failure,
                            );
                        }
                    })
            }))
            .maybe_child((*failure.read()).map(Text::new))
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wifi_is_asked_only_of_a_wifi_device_without_a_connection_unless_previewing() {
        let wifi = Nm {
            wifi: Some(OwnedObjectPath::try_from("/wifi").unwrap()),
            ..Nm::default()
        };
        assert!(wifi_needed(&Feed::Ready(wifi), false));
        assert!(!wifi_needed(&Feed::Ready(Nm::default()), false));
        assert!(!wifi_needed(&Feed::Missing, false));
        assert!(wifi_needed(&Feed::Missing, true));
    }
}
