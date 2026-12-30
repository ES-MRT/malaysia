use bk::prelude::*;
use config::{
    BTN_BACK, BTN_EXTRA, BTN_FORWARD, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE, MouseKind,
    SIDE_KEYS,
};
use ctdesign::Rgba;
use torin::prelude::{Gaps, Position};

use crate::controller_look::{accent, svg_image};
use crate::controls::{BLACK, WHITE};

const TOPS: [&str; 5] = [
    include_str!("mice/basic-top.svg"),
    include_str!("mice/sides-top.svg"),
    include_str!("mice/thumb-top.svg"),
    include_str!("mice/gaming-top.svg"),
    include_str!("mice/mmo-top.svg"),
];
const SIDES: [&str; 5] = [
    include_str!("mice/basic-side.svg"),
    include_str!("mice/sides-side.svg"),
    include_str!("mice/thumb-side.svg"),
    include_str!("mice/gaming-side.svg"),
    include_str!("mice/mmo-side.svg"),
];
const TOP_BOXES: [(f32, f32, f32, f32); 5] = [
    (90.2, 2.0, 120.0, 199.8),
    (88.6, 2.0, 123.4, 199.9),
    (76.3, 2.3, 138.7, 198.5),
    (91.3, 2.5, 116.6, 197.2),
    (83.5, 2.0, 131.2, 199.9),
];
const SIDE_BOXES: [(f32, f32, f32, f32); 5] = [
    (-3.7, 42.0, 302.0, 116.1),
    (-3.7, 42.0, 302.0, 116.1),
    (3.1, 44.5, 285.2, 114.5),
    (-3.7, 42.0, 302.0, 116.1),
    (-3.7, 42.0, 302.0, 116.1),
];
const SPOTS: [&[(u8, f32, f32)]; 5] = [
    &[(1, 124.0, 60.0), (2, 176.0, 60.0), (3, 150.0, 3.0)],
    &[
        (1, 124.0, 60.0),
        (2, 176.0, 60.0),
        (3, 150.0, 3.0),
        (6, 173.0, 33.0),
        (4, 93.0, 65.0),
        (5, 92.0, 104.0),
    ],
    &[
        (1, 136.0, 46.0),
        (2, 188.0, 46.0),
        (3, 162.0, 14.0),
        (9, 176.0, 69.0),
        (8, 94.0, 96.0),
        (4, 91.0, 117.0),
        (5, 90.0, 134.0),
        (7, 82.0, 160.0),
    ],
    &[
        (1, 130.0, 90.0),
        (2, 178.0, 90.0),
        (3, 153.0, 10.0),
        (6, 173.0, 37.0),
        (9, 167.0, 64.0),
        (10, 138.0, 39.0),
        (11, 139.0, 58.0),
        (4, 92.0, 107.0),
        (5, 91.0, 128.0),
    ],
    &[
        (1, 124.0, 60.0),
        (2, 176.0, 60.0),
        (3, 150.0, 3.0),
        (6, 173.0, 33.0),
        (10, 150.0, 88.0),
    ],
];
const SIDE_KEYS_SPOT: (f32, f32) = (172.0, 54.0);
const DRAWN_ACCENT: [(&str, f32); 6] = [
    ("#0078f9", 0.0),
    ("#479efb", 0.28),
    ("#0054ae", -0.3),
    ("#59a7fb", 0.35),
    ("#004ea2", -0.35),
    ("#73b5fc", 0.45),
];
const TOP_WIDTH: f32 = 124.0;
const SIDE_WIDTH: f32 = 176.0;
const GAP: f32 = 14.0;
const BADGE: f32 = 16.0;
const BADGE_OVERHANG: f32 = BADGE / 2.0 + 2.0;
pub const SIDE_KEY_FIRST: u8 = 12;
pub const TILT: u8 = 6;
pub const THUMB_WHEEL: u8 = 8;
const DRAWING_LAYER: i16 = 1;
const BADGE_LAYER: i16 = 2;
pub const GESTURE: u8 = 7;
pub const WHEEL_MODE: u8 = 9;
pub const SPEED_UP: u8 = 10;
pub const SPEED_DOWN: u8 = 11;

fn index(kind: MouseKind) -> usize {
    match kind {
        MouseKind::Basic => 0,
        MouseKind::Sides => 1,
        MouseKind::Ergonomic => 2,
        MouseKind::Gaming => 3,
        MouseKind::Mmo => 4,
    }
}

pub fn number_of(code: u16) -> Option<u8> {
    match code {
        BTN_LEFT => Some(1),
        BTN_RIGHT => Some(2),
        BTN_MIDDLE => Some(3),
        BTN_SIDE | BTN_BACK => Some(4),
        BTN_EXTRA | BTN_FORWARD => Some(5),
        code if SIDE_KEYS.contains(&code) => {
            Some(code as u8 - *SIDE_KEYS.start() as u8 + SIDE_KEY_FIRST)
        }
        _ => None,
    }
}

fn tone(color: Rgba, amount: f32) -> String {
    let target = if amount > 0.0 { 1.0 } else { 0.0 };
    let toned = |channel: f32| channel + (target - channel) * amount.abs();
    Rgba {
        r: toned(color.r),
        g: toned(color.g),
        b: toned(color.b),
        a: 1.0,
    }
    .to_hex()
}

pub fn mouse_svg(kind: MouseKind, top: bool, lit: &[u8], accent: Rgba) -> String {
    let template = if top { TOPS } else { SIDES }[index(kind)];
    let mut svg = template.to_owned();
    for number in lit {
        svg = svg.replace(
            &format!(r#"id="b{number}" opacity="0""#),
            &format!(r#"id="b{number}""#),
        );
    }
    for (index, (drawn, _)) in DRAWN_ACCENT.iter().enumerate() {
        svg = svg.replace(drawn, &format!("\u{1}{index}"));
    }
    for (index, (_, amount)) in DRAWN_ACCENT.iter().enumerate().rev() {
        svg = svg.replace(&format!("\u{1}{index}"), &tone(accent, *amount));
    }
    svg
}

fn height_of(boxed: (f32, f32, f32, f32), width: f32) -> f32 {
    (width * boxed.3 / boxed.2).round()
}

pub fn badge(text: String, lit: bool) -> Element {
    let palette = Palette::current();
    let fill = if lit { palette.accent } else { BLACK };
    let width = if text.chars().count() > 1 {
        BADGE + 6.0
    } else {
        BADGE
    };
    rect()
        .width(Size::px(width))
        .height(Size::px(BADGE))
        .corner_radius(BADGE / 2.0)
        .background_style(ShapeStyle::Color(Rgba { a: 0.9, ..fill }))
        .border(
            Border::new()
                .width(1.5)
                .alignment(BorderAlignment::Outer)
                .fill(color(WHITE)),
        )
        .center()
        .child(
            Text::new(text)
                .font_size(8.0)
                .font_weight(FontWeight::from(700))
                .foreground_style(ShapeStyle::Color(WHITE)),
        )
        .into_element()
}

pub fn label_of(number: u8) -> String {
    match number >= SIDE_KEY_FIRST {
        true => format!("L{}", number - SIDE_KEY_FIRST + 1),
        false => number.to_string(),
    }
}

fn placed(child: Element, left: f32, top: f32, layer: i16) -> Element {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .layer(layer)
        .child(child)
        .into_element()
}

pub fn mini(kind: MouseKind) -> Element {
    let boxed = TOP_BOXES[index(kind)];
    let height = 26.0;
    let width = (height * boxed.2 / boxed.3).round();
    rect()
        .width(Size::px(28.0))
        .height(Size::px(28.0))
        .center()
        .child(svg_image(
            mouse_svg(kind, true, &[], accent()),
            width,
            height,
        ))
        .into_element()
}

pub fn small(kind: MouseKind, lit: &[u8]) -> Element {
    let (top, side) = (TOP_BOXES[index(kind)], SIDE_BOXES[index(kind)]);
    let (top_width, side_width) = (90.0, 150.0);
    HStack::new()
        .spacing(SPACE_3)
        .cross_align(Alignment::End)
        .child(svg_image(
            mouse_svg(kind, true, lit, accent()),
            top_width,
            height_of(top, top_width),
        ))
        .child(svg_image(
            mouse_svg(kind, false, lit, accent()),
            side_width,
            height_of(side, side_width),
        ))
        .into_element()
}

#[derive(PartialEq)]
pub struct MouseDrawing {
    pub kind: MouseKind,
    pub lit: Vec<u8>,
    pub tilts: bool,
}

impl Component for MouseDrawing {
    fn render(&self) -> impl IntoElement {
        let accent = accent();
        let at = index(self.kind);
        let (top, side) = (TOP_BOXES[at], SIDE_BOXES[at]);
        let top_height = height_of(top, TOP_WIDTH);
        let side_height = height_of(side, SIDE_WIDTH);
        let side_top = top_height - side_height;
        let mut children = vec![
            placed(
                svg_image(
                    mouse_svg(self.kind, true, &self.lit, accent),
                    TOP_WIDTH,
                    top_height,
                )
                .into_element(),
                0.0,
                0.0,
                DRAWING_LAYER,
            ),
            placed(
                svg_image(
                    mouse_svg(self.kind, false, &self.lit, accent),
                    SIDE_WIDTH,
                    side_height,
                )
                .into_element(),
                TOP_WIDTH + GAP,
                side_top,
                DRAWING_LAYER,
            ),
        ];
        let scale = TOP_WIDTH / top.2;
        for (number, x, y) in SPOTS[at] {
            if [TILT, THUMB_WHEEL].contains(number) && !self.tilts {
                continue;
            }
            children.push(placed(
                badge(label_of(*number), self.lit.contains(number)),
                (x - top.0) * scale - BADGE / 2.0,
                (y - top.1) * scale - BADGE / 2.0,
                BADGE_LAYER,
            ));
        }
        if self.kind == MouseKind::Mmo {
            let side_scale = SIDE_WIDTH / side.2;
            let lit = self.lit.iter().any(|number| *number >= SIDE_KEY_FIRST);
            children.push(placed(
                badge(label_of(SIDE_KEY_FIRST), lit),
                TOP_WIDTH + GAP + (SIDE_KEYS_SPOT.0 - side.0) * side_scale,
                side_top + (SIDE_KEYS_SPOT.1 - side.1) * side_scale - BADGE,
                BADGE_LAYER,
            ));
        }
        rect()
            .padding(Gaps::new(
                BADGE_OVERHANG,
                0.0,
                BADGE_OVERHANG,
                BADGE_OVERHANG,
            ))
            .child(
                rect()
                    .width(Size::px(TOP_WIDTH + GAP + SIDE_WIDTH))
                    .height(Size::px(top_height))
                    .children(children),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lit_button_shows_its_group_and_the_accent_takes_every_drawn_tone() {
        let red = Rgba::rgb8(0xff, 0x00, 0x00);
        let svg = mouse_svg(MouseKind::Sides, true, &[4], red);
        assert!(svg.contains(r#"id="b4">"#) && svg.contains(r#"id="b5" opacity="0""#));
        assert!(DRAWN_ACCENT.iter().all(|(drawn, _)| !svg.contains(drawn)));
        assert!(svg.contains(&tone(red, 0.28)));
        assert_eq!(number_of(2), Some(SIDE_KEY_FIRST));
        assert_eq!(label_of(number_of(13).unwrap()), "L12");
    }
}
