mod computer;

use bk::app::Launch;
use bk::platform::RunError;
use bk::prelude::*;
use bk::style::{continuous_corner, text};
use bk::theme::resolved;
use bk::traffic::TrafficLights;
use ctdesign::{
    ABOUT_COLUMN_GAP, ABOUT_DRAWING_HEIGHT, ABOUT_DRAWING_TOP, ABOUT_DRAWING_WIDTH,
    ABOUT_FOOTER_BOTTOM, ABOUT_HEIGHT, ABOUT_LABEL_WIDTH, ABOUT_NAME, ABOUT_ROW_GAP,
    ABOUT_SPECS_GAP, ABOUT_TITLE_GAP, ABOUT_VALUE_WIDTH, ABOUT_WIDTH, ButtonKind, CORNER_WINDOW,
    Rgba, TITLEBAR,
};
use freya_core::integration::AppComponent;
use torin::prelude::{Content, Gaps, Position};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use limitless::client::effects::limitless_effects_v1::limitless_visual_effect_v1::Material;

use crate::layer::{self, Strip};
use crate::localize::tr;

pub const APP_ID: &str = "org.malaysia.About";
const THINKPAD: &[u8] = include_bytes!("thinkpad.svg");
const GENERIC: &[u8] = include_bytes!("generic.svg");

pub fn run() -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    let strip = Strip {
        namespace: "about",
        layer: Layer::Top,
        anchor: Anchor::empty(),
        size: (ABOUT_WIDTH, ABOUT_HEIGHT),
        exclusive_zone: 0,
        keyboard: KeyboardInteractivity::OnDemand,
        plate: Some((CORNER_WINDOW.radius as u32, ABOUT_HEIGHT)),
    };
    layer::run(strip, |_, strip| {
        strip.material(Material::Sidebar);
        AppComponent::new(About)
    })
}

fn close() {
    std::process::exit(0);
}

fn closes(event: &KeyboardEventData) -> bool {
    let command = event.modifiers.intersects(Modifiers::ALT | Modifiers::META);
    match &event.key {
        Key::Named(NamedKey::Escape) => true,
        Key::Character(letter) => command && letter.eq_ignore_ascii_case("w"),
        _ => false,
    }
}

pub fn drawing() -> &'static [u8] {
    match computer::model().is_some_and(|model| model.contains("ThinkPad")) {
        true => THINKPAD,
        false => GENERIC,
    }
}

fn specs() -> Vec<(String, String)> {
    let unknown = || tr!("about-unknown").to_owned();
    let named = |label: &str, value: Option<String>| value.map(|value| (label.to_owned(), value));
    [
        named(
            tr!("about-processor"),
            Some(computer::processor().unwrap_or_else(unknown)),
        ),
        named(
            tr!("about-memory"),
            Some(computer::memory().unwrap_or_else(unknown)),
        ),
        named(tr!("about-startup-disk"), computer::startup_disk()),
        named(tr!("about-serial-number"), computer::serial_number()),
        computer::system(),
        named(tr!("malaysia"), Some(env!("CARGO_PKG_VERSION").to_owned())),
    ]
    .into_iter()
    .flatten()
    .collect()
}

struct About;

impl App for About {
    fn render(&self) -> impl IntoElement {
        about_view()
    }
}

fn about_view() -> impl IntoElement {
    let (specs, model) = use_hook(|| (specs(), computer::model()));
    let palette = Palette::current();
    let secondary = palette.secondary_label;
    let row = |(name, value): (String, String)| {
        HStack::new()
            .spacing(ABOUT_COLUMN_GAP)
            .cross_align(Alignment::Start)
            .child(
                text(
                    name,
                    Font {
                        weight: HEADLINE.weight,
                        ..SUBHEADLINE
                    },
                    palette.label,
                )
                .width(Size::px(ABOUT_LABEL_WIDTH))
                .text_align(TextAlign::Right),
            )
            .child(text(value, SUBHEADLINE, secondary).width(Size::px(ABOUT_VALUE_WIDTH)))
            .into_element()
    };
    let subtitle = computer::screen_inches().map(|inches| {
        text(
            tr!("about-screen-size", inches = inches),
            SUBHEADLINE,
            secondary,
        )
    });
    let column = VStack::new()
        .spacing(0.0)
        .main_align(Alignment::Start)
        .width(Size::fill())
        .height(Size::fill())
        .content(Content::flex())
        .child(
            rect()
                .margin(Gaps::new(ABOUT_DRAWING_TOP, 0.0, ABOUT_TITLE_GAP, 0.0))
                .child(Image::data(drawing()).frame(ABOUT_DRAWING_WIDTH, ABOUT_DRAWING_HEIGHT)),
        )
        .child(
            Text::new(model.unwrap_or_else(|| tr!("about-this-computer").to_owned()))
                .font(ABOUT_NAME)
                .width(Size::px(ABOUT_WIDTH as f32 - 2.0 * SPACE_4))
                .text_align(TextAlign::Center),
        )
        .maybe_child(subtitle)
        .child(
            VStack::new()
                .spacing(ABOUT_ROW_GAP)
                .margin(Gaps::new(ABOUT_SPECS_GAP, 0.0, 0.0, 0.0))
                .children(specs.into_iter().map(row)),
        )
        .child(Spacer::new())
        .child(
            VStack::new()
                .spacing(0.0)
                .margin(Gaps::new(0.0, 0.0, ABOUT_FOOTER_BOTTOM, 0.0))
                .child(text(
                    tr!("about-copyright"),
                    SUBHEADLINE,
                    palette.tertiary_label,
                ))
                .child(text(
                    tr!("about-rights"),
                    SUBHEADLINE,
                    palette.tertiary_label,
                )),
        );
    let ground = match resolved().reduce_transparency {
        true => palette.window_background,
        false => Rgba::TRANSPARENT,
    };
    let lights_inset = TITLEBAR.buttons.inset as f32;
    rect()
        .expanded()
        .corner_radius(continuous_corner(CORNER_WINDOW.radius))
        .background(color(ground))
        .on_global_key_down(|event: Event<KeyboardEventData>| {
            if closes(&event) {
                close();
            }
        })
        .child(column)
        .child(
            rect()
                .position(
                    Position::new_absolute()
                        .top(lights_inset)
                        .left(lights_inset),
                )
                .child(
                    TrafficLights::new()
                        .close_only(true)
                        .focused(true)
                        .on_action(|(kind, _): (ButtonKind, bool)| {
                            if kind == ButtonKind::Close {
                                close();
                            }
                        }),
                ),
        )
}
