pub mod charts;
mod kinds;
pub mod labels;
pub mod pads;
pub mod wheels;

use std::hash::{DefaultHasher, Hash, Hasher};

use ctdesign::Rgba;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pad {
    Xbox360,
    XboxOne,
    Elite,
    DualShock4,
    DualSense,
    SwitchPro,
    Switch2Pro,
    Steam2026,
    Steam2015,
    Generic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Accent(Rgba),
    Multicolor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    South,
    West,
    East,
    North,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Up,
    Down,
    Left,
    Right,
    Home,
    Touchpad,
    LeftPad,
    RightPad,
    Mute,
    Small(u8),
}

const NAMED: [Piece; 19] = [
    Piece::South,
    Piece::West,
    Piece::East,
    Piece::North,
    Piece::LeftShoulder,
    Piece::RightShoulder,
    Piece::LeftTrigger,
    Piece::RightTrigger,
    Piece::LeftStick,
    Piece::RightStick,
    Piece::Up,
    Piece::Down,
    Piece::Left,
    Piece::Right,
    Piece::Home,
    Piece::Touchpad,
    Piece::LeftPad,
    Piece::RightPad,
    Piece::Mute,
];

impl Piece {
    fn bit(self) -> u32 {
        let index = match self {
            Piece::Small(index) => NAMED.len() + usize::from(index),
            named => NAMED
                .iter()
                .position(|piece| *piece == named)
                .unwrap_or_default(),
        };
        1 << index
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pieces(u32);

impl Pieces {
    pub fn contains(self, piece: Piece) -> bool {
        self.0 & piece.bit() != 0
    }
}

impl FromIterator<Piece> for Pieces {
    fn from_iter<I: IntoIterator<Item = Piece>>(pieces: I) -> Self {
        Self(pieces.into_iter().fold(0, |bits, piece| bits | piece.bit()))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub lit: Pieces,
    pub left_stick: (f32, f32),
    pub right_stick: (f32, f32),
    pub left_trigger: Option<f32>,
    pub right_trigger: Option<f32>,
}

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Xbox,
    Nintendo,
    PlayStation,
    Numbers,
}

#[derive(Clone, Copy)]
enum DpadStyle {
    Disc,
    Facet,
    Cross,
    Keys,
}

#[derive(Clone, Copy)]
struct Stick {
    x: f64,
    y: f64,
    well: f64,
    cap: f64,
}

#[derive(Clone, Copy)]
struct Dpad {
    x: f64,
    y: f64,
    arm: f64,
    width: f64,
    style: DpadStyle,
}

struct Shoulder {
    x: f64,
    top: f64,
    bumper: &'static str,
    light: &'static str,
    shadow: &'static str,
}

enum Shoulders {
    Traced([Shoulder; 2]),
    Boxed([(f64, f64, f64, f64); 4]),
}

struct Kind {
    outline: &'static str,
    fill: &'static str,
    dark: bool,
    dark_wells: bool,
    face: Face,
    face_colors: Option<[&'static str; 4]>,
    face_fill: Option<&'static str>,
    dpad_base: Option<&'static str>,
    dpad_fill: Option<&'static str>,
    well: Option<&'static str>,
    bumpers: bool,
    sticks: [Option<Stick>; 2],
    dpad: Option<Dpad>,
    face_buttons: [(f64, f64); 4],
    face_radius: f64,
    home: Option<(f64, f64, f64)>,
    small: &'static [(f64, f64, f64, f64, f64)],
    shoulders: Shoulders,
    extra_lit: &'static [Piece],
    extra: &'static [&'static str],
    extra_icon: &'static str,
    over: &'static str,
    multicolor: (&'static str, Option<[&'static str; 4]>),
}

type Stop<'a> = (f64, &'a str, Option<f64>);

const CENTRED: (f64, f64, f64) = (0.5, 0.5, 0.5);

#[derive(Default)]
struct Shades(Vec<(&'static str, String)>);

impl Shades {
    fn add(&mut self, tag: &'static str, attributes: String, stops: &[Stop]) -> String {
        let mut body = attributes + ">";
        for (offset, color, opacity) in stops {
            body += &format!(r#"<stop offset="{offset}" stop-color="{color}""#);
            if let Some(opacity) = opacity {
                body += &format!(r#" stop-opacity="{opacity}""#);
            }
            body += "/>";
        }
        let index = match self
            .0
            .iter()
            .position(|seen| seen.0 == tag && seen.1 == body)
        {
            Some(index) => index,
            None => {
                self.0.push((tag, body));
                self.0.len() - 1
            }
        };
        format!("url(#§{index})")
    }

    fn linear(&mut self, stops: &[Stop]) -> String {
        self.add(
            "linearGradient",
            r#"x1="0" y1="0" x2="0" y2="1""#.into(),
            stops,
        )
    }

    fn sideways(&mut self, stops: &[Stop]) -> String {
        self.add(
            "linearGradient",
            r#"x1="0" y1="0" x2="1" y2="0""#.into(),
            stops,
        )
    }

    fn radial(&mut self, stops: &[Stop], (cx, cy, r): (f64, f64, f64)) -> String {
        self.add(
            "radialGradient",
            format!(r#"cx="{cx}" cy="{cy}" r="{r}""#),
            stops,
        )
    }

    fn ball(&mut self, color: &str) -> String {
        let (light, shade) = (tone(color, 0.5), tone(color, -0.42));
        self.radial(
            &[
                (0.0, &light, None),
                (0.55, color, None),
                (1.0, &shade, None),
            ],
            (0.38, 0.3, 0.8),
        )
    }

    fn slab(&mut self, color: &str) -> String {
        let (light, shade) = (tone(color, 0.28), tone(color, -0.3));
        self.linear(&[(0.0, &light, None), (1.0, &shade, None)])
    }

    fn svg(self, body: &str, width: f32, height: f32) -> String {
        let mut drawing = String::from("<defs>");
        for (index, (tag, rest)) in self.0.iter().enumerate() {
            drawing += &format!(r#"<{tag} id="§{index}" {rest}</{tag}>"#);
        }
        drawing += "</defs>";
        drawing += body;
        let mut hasher = DefaultHasher::new();
        drawing.hash(&mut hasher);
        let mark = format!("g{:07x}", hasher.finish() & 0xfff_ffff);
        document(width, height, &drawing.replace('§', &mark))
    }
}

fn document(width: f32, height: f32, body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{body}</svg>"#
    )
}

fn tone(color: &str, amount: f64) -> String {
    let target = if amount > 0.0 { 255.0 } else { 0.0 };
    let channel = |at: usize| {
        let value = f64::from(u8::from_str_radix(&color[at..at + 2], 16).unwrap_or_default());
        (value + (target - value) * amount.abs()).round_ties_even()
    };
    format!(
        "#{:02x}{:02x}{:02x}",
        channel(1) as u8,
        channel(3) as u8,
        channel(5) as u8
    )
}

fn rounded(value: f64, places: usize) -> f64 {
    format!("{value:.places$}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests;
