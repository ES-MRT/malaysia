use bk::prelude::*;
use bk::theme::resolved;
use gamepads::evdev::Id;
use gamepads::live::Live;
use gamepads::wheels::{UNKNOWN_STYLE, style};
use gamepads::{Kind, Part};

use crate::controller_drawings::labels::PadDrawing;
use crate::controller_drawings::pads::pad_icon_svg;
use crate::controller_drawings::wheels::{flat_wheel_svg, wheel_icon_svg, wheel_svg};
use crate::controller_drawings::{Light, Look, Pad, Piece, Pieces};
use crate::localize::tr;

pub const DRAWING_WIDTH: f32 = 300.0;
const ICON_WIDTH: f32 = 42.0;
pub const BLUE: Rgba = Rgba::rgb8(0x00, 0x78, 0xf9);
pub const RED: Rgba = Rgba::rgb8(0xff, 0x3b, 0x30);
pub const GREEN: Rgba = Rgba::rgb8(0x34, 0xc7, 0x59);
const BOARD_WIDTH: f32 = 240.0;
const EMPTY_WIDTH: f32 = 150.0;
const FADED: f32 = 0.45;
const RESTING: f32 = 0.05;

pub fn pad_of(kind: Kind) -> Pad {
    match kind {
        Kind::Xbox360 => Pad::Xbox360,
        Kind::XboxOne => Pad::XboxOne,
        Kind::Elite => Pad::Elite,
        Kind::DualShock4 => Pad::DualShock4,
        Kind::DualSense => Pad::DualSense,
        Kind::SwitchPro => Pad::SwitchPro,
        Kind::Switch2Pro => Pad::Switch2Pro,
        Kind::Steam2026 => Pad::Steam2026,
        Kind::Steam2015 => Pad::Steam2015,
        _ => Pad::Generic,
    }
}

fn small(kind: Kind) -> &'static [Part] {
    match kind {
        Kind::Xbox360
        | Kind::XboxOne
        | Kind::DualShock4
        | Kind::DualSense
        | Kind::Steam2015
        | Kind::Generic => &[Part::Select, Part::Start],
        Kind::Elite => &[Part::Select, Part::Start, Part::Share],
        Kind::SwitchPro => &[Part::Select, Part::Start, Part::Capture, Part::Home],
        Kind::Switch2Pro => &[
            Part::Select,
            Part::Start,
            Part::Capture,
            Part::Home,
            Part::C,
        ],
        Kind::Steam2026 => &[Part::Select, Part::Start, Part::QuickAccess],
        _ => &[],
    }
}

pub fn piece_of(kind: Kind, part: Part) -> Option<Piece> {
    if let Some(index) = small(kind).iter().position(|own| *own == part) {
        return Some(Piece::Small(index as u8));
    }
    Some(match part {
        Part::South => Piece::South,
        Part::East => Piece::East,
        Part::West => Piece::West,
        Part::North => Piece::North,
        Part::LeftShoulder => Piece::LeftShoulder,
        Part::RightShoulder => Piece::RightShoulder,
        Part::LeftTrigger => Piece::LeftTrigger,
        Part::RightTrigger => Piece::RightTrigger,
        Part::LeftStick => Piece::LeftStick,
        Part::RightStick => Piece::RightStick,
        Part::Home => Piece::Home,
        Part::Touchpad => Piece::Touchpad,
        Part::LeftPad => Piece::LeftPad,
        Part::RightPad => Piece::RightPad,
        Part::Mute => Piece::Mute,
        Part::Number(1) => Piece::South,
        Part::Number(2) => Piece::East,
        Part::Number(3) => Piece::West,
        Part::Number(4) => Piece::North,
        Part::Number(5) => Piece::LeftShoulder,
        Part::Number(6) => Piece::RightShoulder,
        Part::Number(7) => Piece::LeftTrigger,
        Part::Number(8) => Piece::RightTrigger,
        Part::Number(9) => Piece::Small(0),
        Part::Number(10) => Piece::Small(1),
        Part::Number(11) => Piece::LeftStick,
        Part::Number(12) => Piece::RightStick,
        _ => return None,
    })
}

pub fn look_of(kind: Kind, live: &Live) -> Look {
    let parts = kind
        .parts()
        .iter()
        .map(|(part, _)| *part)
        .chain((1..=12).map(Part::Number));
    let held = parts
        .filter(|part| live.held.has(*part))
        .filter_map(|part| piece_of(kind, part));
    let dpad = [Piece::Up, Piece::Down, Piece::Left, Piece::Right]
        .into_iter()
        .zip(live.dpad)
        .filter(|(_, held)| *held)
        .map(|(piece, _)| piece);
    let analog = kind.analog_triggers() && kind != Kind::Generic;
    let stick = |(along, down): (f32, f32)| match along.hypot(down) < RESTING {
        true => (0.0, 0.0),
        false => (along, down),
    };
    let trigger = |level: f32| Some(level).filter(|level| analog && *level >= RESTING);
    Look {
        lit: held.chain(dpad).collect::<Pieces>(),
        left_stick: stick(live.left_stick),
        right_stick: stick(live.right_stick),
        left_trigger: trigger(live.left_trigger),
        right_trigger: trigger(live.right_trigger),
    }
}

pub fn use_light() -> Light {
    let resolved = resolved();
    match resolved.automatic_accent {
        true => Light::Multicolor,
        false => Light::Accent(resolved.accent),
    }
}

pub fn accent() -> Rgba {
    resolved().accent
}

pub fn wheel_style(id: Id) -> u8 {
    style(id).unwrap_or(UNKNOWN_STYLE)
}

pub fn svg_image(svg: String, width: f32, height: f32) -> Image {
    Image::data(svg.into_bytes()).frame(width, height)
}

fn kind_icon(kind: Kind) -> Element {
    let height = ICON_WIDTH * 2.0 / 3.0;
    match kind.is_rig() {
        true => svg_image(wheel_icon_svg().to_owned(), ICON_WIDTH, height).into_element(),
        false => svg_image(pad_icon_svg(pad_of(kind)), ICON_WIDTH, height).into_element(),
    }
}

pub fn listed_icon(kind: Kind, id: Id) -> Element {
    let height = ICON_WIDTH * 2.0 / 3.0;
    match kind.is_rig() {
        true => svg_image(
            flat_wheel_svg(0.0, wheel_style(id), use_light()),
            height,
            height,
        )
        .into_element(),
        false => kind_icon(kind),
    }
}

pub fn wheel_drawing(angle: f32, size: f32, style: u8, light: Light) -> Image {
    svg_image(wheel_svg(angle, style, light), size, size)
}

pub fn pad_drawing(kind: Kind, width: f32, look: Look, light: Light) -> PadDrawing {
    PadDrawing {
        pad: pad_of(kind),
        width,
        look,
        light,
    }
}

pub fn no_controllers() -> impl IntoElement {
    VStack::new()
        .width(Size::fill())
        .padding(SPACE_4)
        .spacing(SPACE_1)
        .cross_align(Alignment::Center)
        .child(rect().opacity(FADED).child(pad_drawing(
            Kind::Generic,
            EMPTY_WIDTH,
            Look::default(),
            Light::Accent(accent()),
        )))
        .child(Text::new(tr!("pad-none")).font(HEADLINE))
        .child(crate::controls::secondary(tr!("pad-none-detail")))
}

pub fn kinds_board() -> impl IntoElement {
    let light = Light::Accent(accent());
    let tile = |drawing: Element, kind: Kind, title: &'static str, note: &'static str| {
        VStack::new()
            .width(Size::px(BOARD_WIDTH + 2.0 * SPACE_3))
            .padding(SPACE_3)
            .spacing(SPACE_1)
            .corner_radius(SPACE_3)
            .background_style(ShapeStyle::Role(Role::ContentBackground))
            .child(drawing)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .spacing(SPACE_2)
                    .child(kind_icon(kind))
                    .child(
                        VStack::new()
                            .width(Size::flex(1.0))
                            .cross_align(Alignment::Start)
                            .child(Text::new(title).font(HEADLINE))
                            .child(crate::controls::secondary(note).font(CAPTION)),
                    ),
            )
            .into_element()
    };
    let pads = Kind::PADS.into_iter().map(|kind| {
        tile(
            pad_drawing(kind, BOARD_WIDTH, Look::default(), light).into_element(),
            kind,
            crate::controller_page::kind_title(kind),
            crate::controller_page::kind_note(kind),
        )
    });
    let wheel = tile(
        wheel_drawing(-20.0, BOARD_WIDTH * 2.0 / 3.0, UNKNOWN_STYLE, light).into_element(),
        Kind::Wheel,
        tr!("pad-wheel-title"),
        tr!("pad-note-wheel"),
    );
    grid(pads.chain([wheel]).collect(), 2)
}

pub fn grid(items: Vec<Element>, columns: usize) -> VStack {
    let mut items = items.into_iter().peekable();
    let mut rows = Vec::new();
    while items.peek().is_some() {
        rows.push(
            HStack::new()
                .width(Size::fill())
                .spacing(SPACE_2)
                .children(items.by_ref().take(columns)),
        );
    }
    VStack::new()
        .width(Size::fill())
        .spacing(SPACE_2)
        .children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_controller_left_alone_shows_nothing_pressed_though_its_axes_never_read_exactly_centre() {
        let live = Live {
            left_stick: (1.5e-5, 1.5e-5),
            right_stick: (-0.03, 0.02),
            left_trigger: 0.0,
            right_trigger: 0.01,
            ..Live::default()
        };
        assert_eq!(look_of(Kind::Xbox360, &live), Look::default());
        let pressed = Live {
            left_stick: (0.4, 0.0),
            right_trigger: 0.6,
            ..live
        };
        let look = look_of(Kind::Xbox360, &pressed);
        assert_eq!(
            (look.left_stick, look.right_trigger),
            ((0.4, 0.0), Some(0.6))
        );
    }
}
