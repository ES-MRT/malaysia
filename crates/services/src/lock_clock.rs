use std::hash::{DefaultHasher, Hash, Hasher};

use bk::canvas::Canvas;
use bk::prelude::*;
use config::{ClockTypeface, MenuBar};
use freya_engine::prelude::{Color4f, Paint, PathBuilder, SkPath, SkPoint};

use crate::numerals::{self, numeral};

pub fn time(hour: u32, minute: u32, full_day: bool) -> String {
    let hour = if full_day { hour } else { (hour + 11) % 12 + 1 };
    format!("{hour}:{minute:02}")
}

pub fn large_clock(
    (hour, minute): (u32, u32),
    typeface: ClockTypeface,
    weight: f32,
    height: f32,
    ink: Rgba,
) -> Rect {
    let time = time(hour, minute, MenuBar::load().clock_24_hour);
    large_numerals(&time, typeface, weight, height, ink)
}

pub fn large_numerals(
    text: &str,
    typeface: ClockTypeface,
    weight: f32,
    height: f32,
    ink: Rgba,
) -> Rect {
    let mut revision = DefaultHasher::new();
    (text, typeface, weight.to_bits()).hash(&mut revision);
    let Rgba { r, g, b, a } = ink;
    [height, r, g, b, a].map(f32::to_bits).hash(&mut revision);
    let mut paint = Paint::new(Color4f::new(r, g, b, a), None);
    paint.set_anti_alias(true);

    let scale = height / numerals::HEIGHT;
    let mut width = 0.0;
    let placed: Vec<(f32, SkPath)> = text
        .chars()
        .map(|character| {
            let numeral = numeral(character, typeface, weight);
            let left = width + numeral.sides[0];
            width = left + numeral.width + numeral.sides[1];
            (left, path(&numeral.ink))
        })
        .collect();
    rect()
        .width(Size::px(width * scale))
        .height(Size::px(height))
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

fn path(outlines: &[Vec<numerals::Point>]) -> SkPath {
    let mut path = PathBuilder::new();
    for outline in outlines {
        let points: Vec<SkPoint> = outline.iter().map(|[x, y]| SkPoint::new(*x, *y)).collect();
        path.add_polygon(&points, true);
    }
    path.detach()
}
