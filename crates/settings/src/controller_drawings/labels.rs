use bk::prelude::*;
use ctdesign::Rgba;
use torin::prelude::Position;

use super::charts::{
    GATE, GATE_HEIGHT, GATE_WIDTH, SLOT_HEIGHT, SLOT_WIDTH, gate_svg, slot_step, slot_svg,
};
use super::pads::{FACE_PIECES, FIT, kind, pad_svg};
use super::{Face, Light, Look, Pad, Piece, Shoulders};
use crate::controls::{BLACK, WHITE};

const INK: Rgba = Rgba::rgb8(0x1d, 0x1d, 0x1f);
const PALE: Rgba = Rgba::rgb8(0xf2, 0xf2, 0xf7);
const FAINT: Rgba = Rgba {
    a: 127.0 / 255.0,
    ..BLACK
};

fn letters(face: Face) -> Option<[&'static str; 4]> {
    match face {
        Face::Xbox => Some(["A", "X", "B", "Y"]),
        Face::Nintendo => Some(["B", "Y", "A", "X"]),
        Face::Numbers => Some(["3", "4", "2", "1"]),
        Face::PlayStation => None,
    }
}

fn trigger_names(face: Face) -> [&'static str; 2] {
    match face {
        Face::Xbox => ["LT", "RT"],
        Face::Nintendo => ["ZL", "ZR"],
        Face::PlayStation | Face::Numbers => ["L2", "R2"],
    }
}

fn word(
    text: &'static str,
    (left, top): (f32, f32),
    (width, line): (f32, f32),
    size: f32,
    weight: i32,
    color: Rgba,
) -> Element {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .layer(1)
        .width(Size::px(width))
        .height(Size::px(line))
        .center()
        .child(
            Text::new(text)
                .font_size(size)
                .font_weight(FontWeight::from(weight))
                .foreground_style(ShapeStyle::Color(color)),
        )
        .into_element()
}

fn label(text: &'static str, (x, y): (f32, f32), size: f32, color: Rgba) -> Element {
    let line = (size * 1.25).round();
    word(
        text,
        (x - 12.0, y - line / 2.0),
        (24.0, line),
        size,
        700,
        color,
    )
}

fn drawing(svg: String, width: f32, height: f32) -> Element {
    rect()
        .position(Position::new_absolute())
        .child(Image::data(svg.into_bytes()).frame(width, height))
        .into_element()
}

#[derive(PartialEq)]
pub struct PadDrawing {
    pub pad: Pad,
    pub width: f32,
    pub look: Look,
    pub light: Light,
}

impl Component for PadDrawing {
    fn render(&self) -> impl IntoElement {
        let kind = kind(self.pad);
        let look = self.look;
        let unit = self.width / 300.0;
        let scale = unit * FIT.2 as f32;
        let place = |x: f64, y: f64| {
            (
                FIT.0 as f32 * unit + x as f32 * scale,
                FIT.1 as f32 * unit + y as f32 * scale,
            )
        };
        let mut words = Vec::new();
        if let Some(letters) = letters(kind.face) {
            let size = (kind.face_radius as f32 * 1.15 * scale).round().max(5.0);
            let pale = kind.dark || kind.face_fill.is_some() || kind.face_colors.is_some();
            for (index, (x, y)) in kind.face_buttons.into_iter().enumerate() {
                let color = if pale || look.lit.contains(FACE_PIECES[index]) {
                    PALE
                } else {
                    INK
                };
                words.push(label(letters[index], place(x, y), size, color));
            }
        }
        let centres = match &kind.shoulders {
            Shoulders::Boxed(boxes) => [boxes[0], boxes[1]]
                .map(|(x, y, width, height)| (x + width / 2.0, y + height / 2.0 + 1.0)),
            Shoulders::Traced(sides) => sides.each_ref().map(|side| (side.x, side.top - 5.5)),
        };
        let size = (7.6 * scale).round().max(5.0);
        let triggers = [
            (Piece::LeftTrigger, look.left_trigger),
            (Piece::RightTrigger, look.right_trigger),
        ];
        for ((name, (x, y)), (piece, level)) in trigger_names(kind.face)
            .into_iter()
            .zip(centres)
            .zip(triggers)
        {
            let pressed = look.lit.contains(piece) || level.is_some_and(|level| level > 0.5);
            words.push(label(
                name,
                place(x, y),
                size,
                if pressed { WHITE } else { INK },
            ));
        }
        let height = (self.width * 2.0 / 3.0 * 10.0).round() / 10.0;
        rect()
            .width(Size::px(self.width))
            .height(Size::px(height))
            .child(drawing(
                pad_svg(self.pad, &look, self.light),
                self.width,
                height,
            ))
            .children(words)
    }
}

#[derive(PartialEq)]
pub struct GateChart {
    pub gear: &'static str,
    pub scale: f32,
    pub accent: Rgba,
}

impl Component for GateChart {
    fn render(&self) -> impl IntoElement {
        let scale = self.scale;
        let (width, height) = (GATE_WIDTH * scale, GATE_HEIGHT * scale);
        let size = (12.0 * scale).round().max(6.0);
        let line = (size * 1.3).round();
        let labels = GATE
            .into_iter()
            .filter(|(name, ..)| *name != "N")
            .map(|(name, x, y)| {
                let on = name == self.gear;
                let y = match (on, y < 75.0) {
                    (true, _) => y,
                    (false, true) => y - 22.0,
                    (false, false) => y + 22.0,
                };
                word(
                    name,
                    (x * scale - 10.0, y * scale - line / 2.0),
                    (20.0, line),
                    size,
                    700,
                    if on { WHITE } else { FAINT },
                )
            });
        rect()
            .width(Size::px(width))
            .height(Size::px(height))
            .child(drawing(gate_svg(self.gear, self.accent), width, height))
            .children(labels)
    }
}

#[derive(PartialEq)]
pub struct SlotChart {
    pub letters: &'static [&'static str],
    pub selected: usize,
    pub accent: Rgba,
}

impl Component for SlotChart {
    fn render(&self) -> impl IntoElement {
        let step = slot_step(self.letters.len());
        let labels = self.letters.iter().enumerate().map(|(index, letter)| {
            let (weight, color) = if index == self.selected {
                (700, self.accent)
            } else {
                (500, FAINT)
            };
            word(
                letter,
                (38.0, 12.0 + step * index as f32),
                (18.0, 16.0),
                13.0,
                weight,
                color,
            )
        });
        rect()
            .width(Size::px(SLOT_WIDTH))
            .height(Size::px(SLOT_HEIGHT))
            .child(drawing(
                slot_svg(self.letters.len(), self.selected, self.accent),
                SLOT_WIDTH,
                SLOT_HEIGHT,
            ))
            .children(labels)
    }
}
