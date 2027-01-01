use std::path::Path;
use std::time::Instant;

use bk::animation::use_reduced_motion;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use bk::prelude::*;
use bk::theme::resolved;
use design::{
    WIDGET_RECORD_ARM, WIDGET_RECORD_GAP, WIDGET_RECORD_GROOVE, WIDGET_RECORD_LIFT_MS,
    WIDGET_RECORD_RIM, WIDGET_RECORD_SHADOW, WIDGET_RECORD_SPINDLE, WIDGET_RECORD_TURNS_PER_MINUTE,
    WIDGET_RECORD_VINYL, shell_palette,
};
use freya_engine::prelude::{
    BlurStyle, Canvas as SkCanvas, Color4f, Colors, FilterMode, Gradient, Interpolation,
    MaskFilter, MipmapMode, Paint, PaintCap, PaintStyle, RRect, SamplingOptions, SkImage, SkRect,
    TileMode, raster_n32_premul, shaders,
};

use crate::shared::base::thumbnails::encoded;
use crate::shared::feeds::mpris::Playing;
use crate::shared::player::music::placed;
use crate::shared::player::now_playing::picture;
use crate::shared::player::waveform::{DRAWN_EVERY, use_from_artwork};

const REACH: f32 = 1.9;
const PLATE: f32 = 1.3;
const LABEL: f32 = 0.4;
const SQUARED: i32 = 512;
const GROOVES: [f32; 3] = [LABEL + 0.022, 0.0072, 0.97];
const GROOVE_WIDTH: f32 = 0.003;
const GROOVE_OPACITY: [f32; 2] = [0.025, 0.05];
const TRACKS_APART: usize = 31;
const TRACK_GAP: f32 = 0.0083;
const RIM: f32 = 0.014;
const SPINDLE: [f32; 2] = [0.042, 0.028];
const DISC_SHADOW: [f32; 2] = [0.08, 0.05];
const SHEEN_TURNED: f32 = -157.6;
const SHEEN: [[f32; 2]; 7] = [
    [0.0, 0.0],
    [0.07, 0.26],
    [0.14, 0.0],
    [0.5, 0.0],
    [0.57, 0.17],
    [0.64, 0.0],
    [1.0, 0.0],
];
const ARM: f32 = 0.78;
const LIFTED: f32 = 1.14;
const FIRST_GROOVE: f32 = 0.94;
const LAST_GROOVE: f32 = LABEL + 0.08;
const ARM_WIDTH: f32 = 0.042;
const ARM_THINNEST: f32 = 2.0;
const ARM_BASE: [f32; 2] = [0.16, 0.08];
const ARM_HEAD: [f32; 4] = [-0.16, -0.055, 0.22, 0.11];
const ARM_HEAD_RADIUS: f32 = 0.025;
const ARM_SHADOW: [f32; 2] = [0.035, 0.04];

pub(crate) fn tint(Rgba { r, g, b, a }: Rgba) -> Color4f {
    Color4f::new(r, g, b, a)
}

pub(crate) fn squared(artwork: &Path) -> Option<SkImage> {
    let picture = encoded(&std::fs::read(artwork).ok()?)?;
    let (width, height) = (picture.width() as f32, picture.height() as f32);
    let side = width.min(height);
    let mut surface = raster_n32_premul((SQUARED, SQUARED))?;
    let canvas = surface.canvas();
    canvas.scale((SQUARED as f32 / side, SQUARED as f32 / side));
    canvas.draw_image_with_sampling_options(
        &picture,
        ((side - width) / 2.0, (side - height) / 2.0),
        SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
        None,
    );
    Some(surface.image_snapshot())
}

pub(crate) fn filled(ink: Rgba) -> Paint {
    let mut paint = Paint::new(tint(ink), None);
    paint.set_anti_alias(true);
    paint
}

pub(crate) fn line(ink: Rgba, width: f32) -> Paint {
    let mut paint = filled(ink);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(width);
    paint
}

fn groove_width(groove: usize) -> (Rgba, f32) {
    if groove % TRACKS_APART == TRACKS_APART - 1 {
        return (WIDGET_RECORD_GAP, TRACK_GAP);
    }
    let [least, more] = GROOVE_OPACITY;
    let ink = Rgba {
        a: least + more * (groove * 7 % 5) as f32 / 4.0,
        ..WIDGET_RECORD_GROOVE
    };
    (ink, GROOVE_WIDTH)
}

fn plate(pixels: i32) -> Option<SkImage> {
    let mut surface = raster_n32_premul((pixels, pixels))?;
    let canvas = surface.canvas();
    let radius = pixels as f32 / 2.0 / PLATE;
    canvas.translate((pixels as f32 / 2.0, pixels as f32 / 2.0));
    canvas.scale((radius, radius));
    let [blur, below] = DISC_SHADOW;
    let mut shadow = filled(WIDGET_RECORD_SHADOW[0]);
    shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur, None));
    canvas.draw_circle((0.0, below), 1.0, &shadow);
    let vinyl = WIDGET_RECORD_VINYL.map(tint);
    let gradient = Gradient::new(
        Colors::new(&vinyl, None, TileMode::Clamp, None),
        Interpolation::default(),
    );
    let mut disc = filled(WIDGET_RECORD_VINYL[1]);
    disc.set_shader(shaders::radial_gradient(((0.0, 0.0), 1.0), &gradient, None));
    canvas.draw_circle((0.0, 0.0), 1.0, &disc);
    let [first, step, last] = GROOVES;
    for groove in 0..((last - first) / step) as usize {
        let (ink, width) = groove_width(groove);
        canvas.draw_circle((0.0, 0.0), first + step * groove as f32, &line(ink, width));
    }
    let light = SHEEN.map(|[_, opacity]| {
        tint(Rgba {
            a: opacity,
            ..WIDGET_RECORD_GROOVE
        })
    });
    let stops = SHEEN.map(|[at, _]| at);
    let gradient = Gradient::new(
        Colors::new(&light, Some(&stops), TileMode::Clamp, None),
        Interpolation::default(),
    );
    let mut sheen = line(WIDGET_RECORD_GROOVE, 1.0 - LABEL);
    sheen.set_shader(shaders::sweep_gradient(
        (0.0, 0.0),
        (0.0, 360.0),
        &gradient,
        None,
    ));
    canvas.rotate(SHEEN_TURNED, None);
    canvas.draw_circle((0.0, 0.0), (1.0 + LABEL) / 2.0, &sheen);
    Some(surface.image_snapshot())
}

fn arm([x, y]: [f32; 2], played: f32, lowered: f32) -> (f32, f32) {
    let away = x.hypot(y);
    let length = ARM * away;
    let groove = FIRST_GROOVE + (LAST_GROOVE - FIRST_GROOVE) * played;
    let reached = LIFTED + (groove - LIFTED) * lowered;
    let bend = (away * away + length * length - reached * reached) / (2.0 * away * length);
    ((-y).atan2(-x) - bend.clamp(-1.0, 1.0).acos(), length)
}

struct Deck {
    playing: Option<Playing>,
    label: Option<SkImage>,
    bare: [Rgba; 2],
    plate: Option<(i32, SkImage)>,
    radius: f32,
    pivot: Option<[f32; 2]>,
    lowered: f32,
    turned: f32,
}

impl Deck {
    fn draw_label(&self, canvas: &SkCanvas, scale: f32) {
        let inside = SkRect::from_xywh(-LABEL, -LABEL, 2.0 * LABEL, 2.0 * LABEL);
        let Some(label) = &self.label else {
            canvas.draw_circle((0.0, 0.0), LABEL, &filled(self.bare[0]));
            canvas.draw_circle((0.0, 0.0), LABEL, &line(WIDGET_RECORD_RIM, RIM));
            canvas.save();
            canvas.scale((1.0 / self.radius, 1.0 / self.radius));
            let note = Image::system(Symbol::MusicNote).size(self.radius * LABEL);
            if let Some(note) = note.resolve(scale) {
                note.draw(canvas, (0.0, 0.0), self.bare[1]);
            }
            canvas.restore();
            return;
        };
        canvas.save();
        canvas.rotate(self.turned, None);
        canvas.clip_rrect(RRect::new_oval(inside), None, true);
        canvas.draw_image_rect_with_sampling_options(
            label,
            None,
            inside,
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear),
            &Paint::default(),
        );
        canvas.restore();
        canvas.draw_circle((0.0, 0.0), LABEL, &line(WIDGET_RECORD_RIM, RIM));
        for (radius, ink) in SPINDLE.into_iter().zip(WIDGET_RECORD_SPINDLE) {
            canvas.draw_circle((0.0, 0.0), radius, &filled(ink));
        }
    }

    fn draw_arm(&self, canvas: &SkCanvas, pivot: [f32; 2]) {
        let played = self
            .playing
            .as_ref()
            .map_or(0.0, |playing| match playing.length.is_zero() {
                true => 0.0,
                false => {
                    let elapsed = playing.elapsed(Instant::now()).as_secs_f32();
                    (elapsed / playing.length.as_secs_f32()).min(1.0)
                }
            });
        let (angle, length) = arm(pivot, played, self.lowered);
        let [x, y] = pivot;
        let tip = (x + length * angle.cos(), y + length * angle.sin());
        let width = ARM_WIDTH.max(ARM_THINNEST / self.radius);
        let [left, top, wide, high] = ARM_HEAD;
        let head = RRect::new_rect_xy(
            SkRect::from_xywh(left, top, wide, high),
            ARM_HEAD_RADIUS,
            ARM_HEAD_RADIUS,
        );
        let [base, stick, shell, cap] = WIDGET_RECORD_ARM;
        let draw = |[base, stick, shell]: [Paint; 3]| {
            canvas.draw_circle((x, y), ARM_BASE[0], &base);
            canvas.draw_line((x, y), tip, &stick);
            canvas.save();
            canvas.translate(tip);
            canvas.rotate(angle.to_degrees(), None);
            canvas.draw_rrect(head, &shell);
            canvas.restore();
        };
        let round = |mut paint: Paint| {
            paint.set_stroke_cap(PaintCap::Round);
            paint
        };
        let [blur, below] = ARM_SHADOW;
        let soft = |mut paint: Paint| {
            paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur, None));
            paint
        };
        let shadow = WIDGET_RECORD_SHADOW[1];
        canvas.save();
        canvas.translate((0.0, below));
        draw([filled(shadow), round(line(shadow, width)), filled(shadow)].map(soft));
        canvas.restore();
        draw([filled(base), round(line(stick, width)), filled(shell)]);
        canvas.draw_circle((x, y), ARM_BASE[1], &filled(cap));
    }
}

impl Drawing for Deck {
    fn draw(&mut self, context: &mut CanvasContext, delta: f32) {
        let turns_per_second = WIDGET_RECORD_TURNS_PER_MINUTE / 60.0;
        self.turned = (self.turned + 360.0 * turns_per_second * delta) % 360.0;
        let pixels = (2.0 * PLATE * self.radius * context.scale).ceil() as i32;
        if self.plate.as_ref().is_none_or(|(size, _)| *size != pixels) {
            self.plate = plate(pixels).map(|plate| (pixels, plate));
        }
        let canvas = context.canvas;
        canvas.save();
        canvas.translate((context.width / 2.0, context.height / 2.0));
        canvas.scale((self.radius, self.radius));
        if let Some((_, plate)) = &self.plate {
            canvas.draw_image_rect_with_sampling_options(
                plate,
                None,
                SkRect::from_xywh(-PLATE, -PLATE, 2.0 * PLATE, 2.0 * PLATE),
                SamplingOptions::from(FilterMode::Linear),
                &Paint::default(),
            );
        }
        self.draw_label(canvas, context.scale);
        if let Some(pivot) = self.pivot {
            self.draw_arm(canvas, pivot);
        }
        canvas.restore();
    }
}

#[derive(PartialEq)]
pub(crate) struct Turntable {
    pub(crate) playing: Option<Playing>,
    pub(crate) disc: [f32; 3],
    pub(crate) pivot: Option<[f32; 2]>,
    pub(crate) calm: bool,
}

impl Component for Turntable {
    fn render(&self) -> impl IntoElement {
        let still = *use_reduced_motion().read();
        let plays = self.playing.as_ref().is_some_and(|playing| playing.playing);
        let lowered = use_animated(
            f32::from(plays),
            Animation::Custom {
                duration_ms: WIDGET_RECORD_LIFT_MS,
                curve: |at| at,
            },
        );
        let label = use_from_artwork(self.playing.as_ref().and_then(picture), squared);
        let [x, y, radius] = self.disc;
        let deck = use_drawing(|| Deck {
            playing: None,
            label: None,
            bare: [Rgba::TRANSPARENT; 2],
            plate: None,
            radius,
            pivot: None,
            lowered,
            turned: 0.0,
        });
        {
            let mut deck = deck.borrow_mut();
            deck.playing = self.playing.clone();
            deck.label = label;
            deck.bare = [
                shell_palette(&resolved()).tile,
                Palette::current().secondary_label,
            ];
            deck.radius = radius;
            deck.pivot = self
                .pivot
                .map(|[left, top]| [(left - x) / radius, (top - y) / radius]);
            deck.lowered = lowered;
        }
        let reach = REACH * radius;
        let turning = AnimatedCanvas::new(deck).paused(!plays || still);
        placed([x - reach, y - reach], [2.0 * reach; 2])
            .interactive(false)
            .child(match self.calm {
                true => turning.minimum_interval(DRAWN_EVERY),
                false => turning,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use design::{
        LOCK_OPEN_SONG_DISC, LOCK_OPEN_SONG_PIVOT, LOCK_PLAYER_DISC, LOCK_PLAYER_PIVOT,
        WIDGET_RECORD_LARGE_DISC, WIDGET_RECORD_LARGE_PIVOT, WIDGET_RECORD_MEDIUM_DISC,
        WIDGET_RECORD_MEDIUM_PIVOT, WIDGET_RECORD_SMALL_DISC, WIDGET_RECORD_SMALL_PIVOT,
    };

    #[test]
    fn the_needle_follows_the_song_to_the_label_and_leaves_the_disc_when_lifted() {
        let decks = [
            (WIDGET_RECORD_SMALL_DISC, WIDGET_RECORD_SMALL_PIVOT),
            (WIDGET_RECORD_MEDIUM_DISC, WIDGET_RECORD_MEDIUM_PIVOT),
            (WIDGET_RECORD_LARGE_DISC, WIDGET_RECORD_LARGE_PIVOT),
            (LOCK_OPEN_SONG_DISC, LOCK_OPEN_SONG_PIVOT),
            (LOCK_PLAYER_DISC, LOCK_PLAYER_PIVOT),
        ];
        for ([x, y, radius], [left, top]) in decks {
            let pivot = [(left - x) / radius, (top - y) / radius];
            let from_centre = |played, lowered| {
                let (angle, length) = arm(pivot, played, lowered);
                let tip =
                    [0, 1].map(|axis| pivot[axis] + length * [angle.cos(), angle.sin()][axis]);
                tip[0].hypot(tip[1])
            };
            assert!((from_centre(0.0, 1.0) - FIRST_GROOVE).abs() < 1e-3);
            assert!((from_centre(1.0, 1.0) - LAST_GROOVE).abs() < 1e-3);
            assert!(from_centre(0.5, 0.0) > 1.0);
        }
    }
}
