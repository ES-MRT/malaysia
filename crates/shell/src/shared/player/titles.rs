use bk::animation::use_reduced_motion;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, ResolvedText, SystemFont, use_drawing};
use bk::prelude::*;
use design::{
    WIDGET_MARQUEE_GAP, WIDGET_MARQUEE_REST_MS, WIDGET_MARQUEE_SPEED, WIDGET_RECORD_QUIET,
};
use freya_engine::prelude::{Colors, Gradient, Interpolation, Paint, SkRect, TileMode, shaders};

use crate::shared::player::music::placed;
use crate::shared::player::turntable::tint;
use crate::shared::player::waveform::DRAWN_EVERY;

const ASCENT: f32 = 1.1;
const DESCENT: f32 = 0.4;
const FADES: [f32; 2] = [0.07, 0.9];
const FADE_IN: f32 = 12.0;

fn marquee_offsets(run: f32, turns: [f32; 2]) -> [f32; 2] {
    let rest = WIDGET_MARQUEE_REST_MS as f32 / 1000.0;
    let cycle = rest + turns[0].max(turns[1]) / WIDGET_MARQUEE_SPEED;
    let moved = (run % cycle - rest).max(0.0) * WIDGET_MARQUEE_SPEED;
    turns.map(|turn| match moved < turn {
        true => moved,
        false => 0.0,
    })
}

#[derive(Clone)]
struct Line {
    text: ResolvedText,
    at: [f32; 2],
    room: f32,
    turn: f32,
    ink: Rgba,
}

impl Line {
    fn draw(&self, context: &CanvasContext, offset: f32) {
        let canvas = context.canvas;
        let ([left, top], turn) = (self.at, self.turn);
        let mut paint = Paint::new(tint(self.ink), None);
        paint.set_anti_alias(true);
        if turn == 0.0 {
            return self.text.draw(canvas, (left, top), &paint);
        }
        let shown = 1.0 - (offset / FADE_IN).min((turn - offset) / FADE_IN).min(1.0);
        let faded = |share: f32| {
            tint(Rgba {
                a: self.ink.a * share,
                ..self.ink
            })
        };
        let colors = [faded(shown), faded(1.0), faded(1.0), faded(0.0)];
        let stops = [0.0, FADES[0], FADES[1], 1.0];
        let gradient = Gradient::new(
            Colors::new(&colors, Some(&stops), TileMode::Clamp, None),
            Interpolation::default(),
        );
        paint.set_shader(shaders::linear_gradient(
            ((left, 0.0), (left + self.room, 0.0)),
            &gradient,
            None,
        ));
        paint.set_alpha_f(1.0);
        canvas.save();
        let row = SkRect::from_xywh(left, top, self.room, self.text.height);
        canvas.clip_rect(row, None, Some(true));
        self.text.draw(canvas, (left - offset, top), &paint);
        if offset > 0.0 {
            self.text.draw(canvas, (left - offset + turn, top), &paint);
        }
        canvas.restore();
    }
}

struct Marquee {
    lines: [Line; 2],
    scale: f32,
    run: f32,
}

impl Drawing for Marquee {
    fn draw(&mut self, context: &mut CanvasContext, delta: f32) {
        self.run += delta;
        let turns = self.lines.each_ref().map(|line| line.turn);
        context.canvas.save();
        context.canvas.scale((self.scale, self.scale));
        for (line, offset) in self.lines.iter().zip(marquee_offsets(self.run, turns)) {
            line.draw(context, offset);
        }
        context.canvas.restore();
    }
}

#[derive(PartialEq)]
pub(crate) struct Titles {
    pub(crate) texts: [String; 2],
    pub(crate) lines: [[f32; 4]; 2],
    pub(crate) ink: Rgba,
    pub(crate) scale: f32,
}

impl Component for Titles {
    fn render_key(&self) -> DiffKey {
        (&self.texts).into()
    }

    fn render(&self) -> impl IntoElement {
        let still = *use_reduced_motion().read();
        let [
            [left, title, title_size, room],
            [_, artist, artist_size, artist_room],
        ] = self.lines;
        let top = title - ASCENT * title_size;
        let bottom = artist + DESCENT * artist_size;
        let line = |text: &str, [x, baseline, size, room]: [f32; 4], weight, opacity: f32| {
            let text = SystemFont::new(size)
                .weight(weight)
                .resolve(text, f32::INFINITY);
            Line {
                at: [x - left, baseline - text.baseline - top],
                turn: match text.width > room {
                    true => text.width + WIDGET_MARQUEE_GAP,
                    false => 0.0,
                },
                room,
                ink: Rgba {
                    a: self.ink.a * opacity,
                    ..self.ink
                },
                text,
            }
        };
        let lines = [
            line(&self.texts[0], self.lines[0], 700, 1.0),
            line(&self.texts[1], self.lines[1], 400, WIDGET_RECORD_QUIET),
        ];
        let runs = lines.iter().any(|line| line.turn > 0.0);
        let marquee = use_drawing(|| Marquee {
            lines: lines.clone(),
            scale: self.scale,
            run: 0.0,
        });
        {
            let mut marquee = marquee.borrow_mut();
            (marquee.lines, marquee.scale) = (lines, self.scale);
        }
        placed(
            [left * self.scale, top * self.scale],
            [
                room.max(artist_room) * self.scale,
                (bottom - top) * self.scale,
            ],
        )
        .interactive(false)
        .a11y_role(AccessibilityRole::Label)
        .a11y_alt(self.texts.join(", "))
        .child(
            AnimatedCanvas::new(marquee)
                .minimum_interval(DRAWN_EVERY)
                .paused(still || !runs),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_titles_leave_together_run_one_turn_each_and_rest() {
        let rest = WIDGET_MARQUEE_REST_MS as f32 / 1000.0;
        let turns = [340.0, 170.0];
        let after = |seconds: f32| marquee_offsets(rest + seconds, turns);
        assert_eq!(marquee_offsets(rest * 0.9, turns), [0.0, 0.0]);
        assert_eq!(after(1.0), [WIDGET_MARQUEE_SPEED; 2]);
        let past_the_short_one = 171.0 / WIDGET_MARQUEE_SPEED;
        let [long, short] = after(past_the_short_one);
        assert!((long - 171.0).abs() < 0.01);
        assert_eq!(short, 0.0);
        assert_eq!(after(341.0 / WIDGET_MARQUEE_SPEED), [0.0, 0.0]);
        assert_eq!(marquee_offsets(100.0, [0.0, 0.0]), [0.0, 0.0]);
    }
}
