use std::hash::{DefaultHasher, Hash, Hasher};

use std::cell::RefCell;

use bk::canvas::Canvas;
use bk::prelude::*;
use config::{ClockTypeface, LockCustom, LockScreen};
use design::{LOCK_CLOCK_TINT, LOCK_DATE_INK, LOCK_TIME_INK};
use freya_engine::prelude::{
    Color4f, Font as SkFont, FontArguments, FontHinting, FontMgr, FontStyle, Matrix, Paint,
    PathBuilder, SkPath, SkPoint, SkRect, Slant, Typeface, VariationCoordinate, VariationPosition,
    Weight, Width,
};

use crate::numerals::{self, numeral};

pub fn time(hour: u32, minute: u32, full_day: bool) -> String {
    let hour = if full_day { hour } else { (hour + 11) % 12 + 1 };
    format!("{hour}:{minute:02}")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Digits {
    pub own_font: Option<String>,
    pub typeface: ClockTypeface,
    pub weight: f32,
    pub stretch: f32,
}

impl Digits {
    pub fn of(settings: &LockScreen) -> Digits {
        let custom = settings.shown_custom();
        let digits = Digits {
            own_font: custom.clock_font,
            typeface: settings.clock_typeface,
            weight: settings.clock_weight,
            stretch: 1.0,
        };
        match digits.can_stretch() {
            true => digits.stretched(custom.clock_stretch),
            false => digits,
        }
    }

    pub fn stretched(&self, stretch: f32) -> Digits {
        Digits {
            stretch,
            ..self.clone()
        }
    }

    pub fn can_stretch(&self) -> bool {
        self.own_font.is_none() && self.typeface.stretches()
    }

    pub fn width(&self, text: &str) -> f32 {
        self.placed(text).1 / numerals::HEIGHT
    }

    fn placed(&self, text: &str) -> Numerals {
        let own = self.own_font.as_ref();
        let own = own.and_then(|family| kept_own_numerals(text, family, self.weight));
        own.unwrap_or_else(|| {
            let mut width = 0.0;
            let placed = text.chars().map(|character| {
                let numeral = numeral(character, self.typeface, self.weight, self.stretch);
                let left = width + numeral.sides[0];
                width = left + numeral.width + numeral.sides[1];
                (left, path(&numeral.ink))
            });
            (placed.collect(), width)
        })
    }
}

pub fn large_numerals(text: &str, digits: &Digits, height: f32, ink: Rgba) -> Rect {
    let mut revision = DefaultHasher::new();
    (text, digits.typeface, &digits.own_font).hash(&mut revision);
    let Rgba { r, g, b, a } = ink;
    [digits.weight, digits.stretch, height, r, g, b, a]
        .map(f32::to_bits)
        .hash(&mut revision);
    let mut paint = Paint::new(Color4f::new(r, g, b, a), None);
    paint.set_anti_alias(true);

    let scale = height / numerals::HEIGHT;
    let (placed, width) = digits.placed(text);
    rect()
        .width(Size::px(width * scale))
        .height(Size::px(height * digits.stretch))
        .child(Canvas::new(revision.finish(), move |context| {
            context.canvas.scale((scale, scale));
            context.canvas.translate((0.0, numerals::OVERSHOOT));
            for (left, ink) in &placed {
                context.canvas.save();
                context.canvas.translate((*left, 0.0));
                context.canvas.draw_path(ink, &paint);
                context.canvas.restore();
            }
        }))
}

pub fn inks(custom: &LockCustom) -> [Rgba; 2] {
    let paint = |[red, green, blue]: [u8; 3], alpha| Rgba::rgba8(red, green, blue, alpha);
    match (custom.clock_solid, custom.clock_color) {
        (true, color) => [color.map_or(Rgba::rgb8(255, 255, 255), |color| paint(color, 1.0)); 2],
        (false, Some(color)) => [paint(color, LOCK_CLOCK_TINT); 2],
        (false, None) => [LOCK_DATE_INK, LOCK_TIME_INK],
    }
}

type Numerals = (Vec<(f32, SkPath)>, f32);

struct Kept {
    text: String,
    family: String,
    weight: f32,
    numerals: Option<Numerals>,
}

thread_local! {
    static FONTS: RefCell<FontMgr> = RefCell::new(FontMgr::default());
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

fn kept_own_numerals(text: &str, family: &str, weight: f32) -> Option<Numerals> {
    KEPT.with_borrow_mut(|kept| {
        let fresh = kept.as_ref().is_some_and(|kept| {
            (kept.text.as_str(), kept.family.as_str(), kept.weight) == (text, family, weight)
        });
        if !fresh {
            *kept = Some(Kept {
                text: text.to_owned(),
                family: family.to_owned(),
                weight,
                numerals: own_numerals(text, family, weight),
            });
        }
        kept.as_ref().and_then(|kept| kept.numerals.clone())
    })
}

pub fn own_fonts() -> Vec<String> {
    let mut families: Vec<String> = FontMgr::default()
        .family_names()
        .filter(|family| own_numerals("0", family, 400.0).is_some())
        .collect();
    families.sort_by_key(|family| family.to_lowercase());
    families.dedup();
    families
}

pub fn has_one_weight(fonts: &FontMgr, family: &str) -> bool {
    let mut styles = fonts.match_family(family);
    let mut weights = (0..styles.count()).map(|index| styles.style(index).0.weight());
    let first = weights.next();
    let several = weights.any(|weight| Some(weight) != first);
    let varies = || {
        let face = fonts.match_family_style(family, FontStyle::normal());
        let axes = face.and_then(|face| face.variation_design_parameters());
        axes.is_some_and(|axes| {
            axes.iter()
                .any(|axis| axis.tag == ('w', 'g', 'h', 't').into())
        })
    };
    !several && !varies()
}

fn own_face(family: &str, weight: f32) -> Option<Typeface> {
    let style = FontStyle::new(Weight::from(weight as i32), Width::NORMAL, Slant::Upright);
    let face = FONTS.with_borrow_mut(|fonts| {
        fonts.match_family_style(family, style).or_else(|| {
            *fonts = FontMgr::default();
            fonts.match_family_style(family, style)
        })
    })?;
    let axes = face.variation_design_parameters().unwrap_or_default();
    let Some(axis) = axes
        .iter()
        .find(|axis| axis.tag == ('w', 'g', 'h', 't').into())
    else {
        return Some(face);
    };
    let coordinates = [VariationCoordinate {
        axis: axis.tag,
        value: weight.clamp(axis.min, axis.max),
    }];
    let position = VariationPosition {
        coordinates: &coordinates,
    };
    face.clone_with_arguments(&FontArguments::new().set_variation_design_position(position))
}

fn own_numerals(text: &str, family: &str, weight: f32) -> Option<Numerals> {
    let mut font = SkFont::from_typeface(own_face(family, weight)?, 1000.0);
    font.set_hinting(FontHinting::None);
    font.set_subpixel(true);
    let glyph = |character: char| match font.unichar_to_glyph(character as i32) {
        0 => None,
        glyph => Some((glyph, font.get_path(glyph)?)),
    };
    let tight = |path: &SkPath| path.compute_tight_bounds();
    let digits: Option<Vec<SkRect>> = ('0'..='9')
        .map(|digit| glyph(digit).map(|(_, path)| tight(&path)))
        .collect();
    let digits = digits?;
    let top = digits
        .iter()
        .map(|digit| digit.top)
        .fold(f32::MAX, f32::min);
    let bottom = digits
        .iter()
        .map(|digit| digit.bottom)
        .fold(f32::MIN, f32::max);
    let scale = (numerals::HEIGHT - 2.0 * numerals::OVERSHOOT) / (bottom - top);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let mut width = 0.0;
    let placed: Option<Vec<(f32, SkPath)>> = text
        .chars()
        .map(|character| {
            let (id, path) = glyph(character)?;
            let mut advance = [0.0];
            font.get_widths(&[id], &mut advance);
            let ink = tight(&path);
            let down = match character {
                ':' => (top + bottom) / 2.0 - ink.center_y(),
                _ => 0.0,
            };
            let mut place = Matrix::scale((scale, scale));
            place.pre_translate((0.0, down - top));
            let left = width;
            width += advance[0] * scale;
            Some((left, path.with_transform(&place)))
        })
        .collect();
    let placed = placed?;
    let inks = placed.iter().map(|(left, path)| {
        let ink = tight(path);
        (left + ink.left, left + ink.right)
    });
    let (start, end) = inks.fold((0.0, width), |(start, end), (left, right)| {
        (left.min(start), right.max(end))
    });
    let moved = placed.into_iter().map(|(left, path)| (left - start, path));
    Some((moved.collect(), end - start))
}

fn path(outlines: &[Vec<numerals::Point>]) -> SkPath {
    let mut path = PathBuilder::new();
    for outline in outlines {
        let points: Vec<SkPoint> = outline.iter().map(|[x, y]| SkPoint::new(*x, *y)).collect();
        path.add_polygon(&points, true);
    }
    path.detach()
}
