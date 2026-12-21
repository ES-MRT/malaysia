use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::time::Duration;

use bk::app::Shortcut;
use bk::choices::{ChoiceCards, ColorWell};
use bk::patterns::language::write_language;
use bk::platform::{RunError, Timers};
use bk::prelude::*;
use bk::style::text;
use bk::styles::{Animation, StateValue, TableStyle};
use bk::theme::use_appearance;
use ctappearance::{ColorScheme, load_appearance, xdg};
use ctdesign::{ACCENT_SWATCHES, Rgba, TEXT_SIZES};
use cursetools::bus::{self, Feed, Live, use_live};
use cursetools::nm::{self, Join, Joined, Link, Network, Nm};
use freya_core::integration::AppComponent;
use malaysia_config::{Accessibility, POINTER_SIZE};
use malaysia_design::{
    GREETINGS_ARROW, GREETINGS_ARROW_BOTTOM, GREETINGS_ARROW_INSET, GREETINGS_BACK_CHEVRON,
    GREETINGS_BUTTON_HEIGHT, GREETINGS_BUTTON_WIDTH, GREETINGS_COLUMN_SYMBOL,
    GREETINGS_COLUMN_SYMBOL_TOP, GREETINGS_COLUMN_TITLE_GAP, GREETINGS_COLUMN_WIDTH,
    GREETINGS_CONTENT_GAP, GREETINGS_HEIGHT, GREETINGS_HELLO_SCALE, GREETINGS_HELLO_WORD_MS,
    GREETINGS_HELLO_WRITE_MS, GREETINGS_LIST_HEIGHT, GREETINGS_LIST_WIDTH, GREETINGS_NEXT_INSET,
    GREETINGS_RADIUS, GREETINGS_SHADOW, GREETINGS_SHADOW_BLUR, GREETINGS_SYMBOL,
    GREETINGS_SYMBOL_TOP, GREETINGS_TITLE_GAP, GREETINGS_WALLPAPER_BLUR, GREETINGS_WIDTH,
    SHELL_BG_DARK, SHELL_BG_LIGHT,
};
use torin::prelude::{Gaps, Position};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};
use zbus::zvariant::OwnedObjectPath;
use zeroize::Zeroizing;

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

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Hello,
    Language,
    Accessibility,
    Wifi,
    Look,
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
            Step::Hello | Step::Wifi | Step::Welcome => {}
        }
    }
}

impl App for Greetings {
    fn render(&self) -> impl IntoElement {
        let preview = self.preview;
        let step = use_state(|| self.first);
        let choices = use_choices();
        choices.shown();
        let nm: Live<Nm> = use_live();
        nm.start(nm::watch);
        let current = *step.read();
        let wifi_shown = current == Step::Wifi || wifi_needed(&nm.feed.read(), preview);
        let order: Vec<Step> = [
            Step::Hello,
            Step::Language,
            Step::Accessibility,
            Step::Wifi,
            Step::Look,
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
                Step::Hello => 0.0,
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
                _ => card(
                    current,
                    choices,
                    nm,
                    preview,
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
        }))
        .child(Spacer::new())
        .child(
            Button::new(tr!("greetings-continue"))
                .style(ButtonStyle::glass)
                .on_press(move |_| advance()),
        )
        .padding(Gaps::new(0.0, 0.0, GREETINGS_NEXT_INSET * 4.0, 0.0))
}

#[derive(PartialEq)]
struct Written {
    word: &'static str,
}

impl Component for Written {
    fn render(&self) -> impl IntoElement {
        let started = use_state(|| false);
        use_hook(move || {
            Timers::get().after(Duration::ZERO, move || {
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
    step: Step,
    choices: Choices,
    nm: Live<Nm>,
    preview: bool,
    back: Option<impl Fn() + 'static>,
    advance: impl Fn() + Clone + 'static,
) -> impl IntoElement {
    let palette = Palette::current();
    let (symbol, title, detail) = match step {
        Step::Language => (None, tr!("greetings-language"), None),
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
            Some(Symbol::CircleHalf),
            tr!("greetings-look"),
            Some(tr!("greetings-look-detail")),
        ),
        Step::Welcome | Step::Hello => (
            Some(Symbol::FaceSmiling),
            tr!("greetings-welcome"),
            Some(tr!("greetings-welcome-detail")),
        ),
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
        Step::Welcome | Step::Hello => rect().into_element(),
    };
    let language = step == Step::Language;
    let symbol = symbol
        .map_or_else(
            || Image::data(GLOBE).rendering_mode(TemplateRenderingMode::Template),
            Image::system,
        )
        .color(palette.accent);
    let header = if language {
        rect()
            .cross_align(Alignment::Center)
            .child(symbol.size(GREETINGS_SYMBOL))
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
            .width(Size::px(GREETINGS_COLUMN_WIDTH))
            .child(symbol.size(GREETINGS_COLUMN_SYMBOL))
            .child(
                Text::new(title)
                    .font(ctdesign::TITLE_2)
                    .bold(true)
                    .margin(Gaps::new(GREETINGS_COLUMN_TITLE_GAP, 0.0, 0.0, 0.0)),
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
            if language {
                GREETINGS_SYMBOL_TOP
            } else {
                GREETINGS_COLUMN_SYMBOL_TOP
            },
            0.0,
            0.0,
            0.0,
        )))
        .child(
            rect()
                .width(if language {
                    Size::auto()
                } else {
                    Size::px(GREETINGS_COLUMN_WIDTH)
                })
                .margin(Gaps::new(GREETINGS_CONTENT_GAP, 0.0, 0.0, 0.0))
                .child(content),
        )
        .maybe_child(back.map(|back| {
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
        }))
        .child(
            HStack::new()
                .position(Position::new_absolute().bottom(if language {
                    GREETINGS_ARROW_BOTTOM
                } else {
                    GREETINGS_NEXT_INSET
                }))
                .width(Size::fill())
                .padding(Gaps::new(
                    0.0,
                    if language {
                        GREETINGS_ARROW_INSET
                    } else {
                        GREETINGS_NEXT_INSET
                    },
                    0.0,
                    0.0,
                ))
                .child(Spacer::new())
                .child(
                    if language {
                        Button::new(tr!("greetings-continue"))
                            .style(ButtonStyle::plain)
                            .label(move || {
                                Image::system(Symbol::ArrowRight)
                                    .size(GREETINGS_ARROW)
                                    .color(palette.secondary_label)
                            })
                    } else {
                        Button::new(if step == Step::Welcome {
                            tr!("greetings-start")
                        } else {
                            tr!("greetings-continue")
                        })
                        .style(|style| ButtonStyle {
                            height: GREETINGS_BUTTON_HEIGHT,
                            ..style.glass()
                        })
                        .width(Size::px(GREETINGS_BUTTON_WIDTH))
                    }
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| advance()),
                ),
        )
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
                .option(tr!("greetings-light"), scheme_card(&[SHELL_BG_LIGHT]))
                .option(tr!("greetings-dark"), scheme_card(&[SHELL_BG_DARK]))
                .option(
                    tr!("greetings-auto"),
                    scheme_card(&[SHELL_BG_LIGHT, SHELL_BG_DARK]),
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

fn scheme_card(halves: &[Rgba]) -> impl IntoElement {
    HStack::new()
        .width(Size::fill())
        .height(Size::fill())
        .children(halves.iter().map(|half| {
            rect()
                .width(Size::percent(100.0 / halves.len() as f32))
                .height(Size::fill())
                .background(color(*half))
                .into_element()
        }))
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
