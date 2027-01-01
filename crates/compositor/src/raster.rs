use std::f32::consts::TAU;

use ctdesign::Rgba;
use design::pointers::{Paint, Pointer, RECOLORED_SHADOW, Recolor, Shadow};
use zeno::{Cap, Fill, Join, Mask, Stroke, Style, Transform};

const BLUR_PASSES: usize = 3;

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub scale: f32,
}

pub fn draw(
    pointer: &Pointer,
    recolored: Option<[Rgba; 2]>,
    step: u32,
    canvas: &Canvas,
) -> Vec<u8> {
    let recolored = recolored.filter(|_| !matches!(pointer.recolor, Recolor::Ignores));
    let [fill, outline] = match (recolored, &pointer.recolor) {
        (None, _) => [pointer.fill, pointer.outline],
        (Some([fill, outline]), Recolor::Swaps) => [outline, fill],
        (Some(colors), _) => colors,
    };
    let scaled = Transform::scale(canvas.scale, canvas.scale);
    let turned = pointer.turn.as_ref().map_or(scaled, |turn| {
        let (x, y) = turn.center;
        let (sine, cosine) = (TAU * step as f32 / turn.steps as f32).sin_cos();
        let [sine, cosine] = [sine, cosine].map(|part| part * canvas.scale);
        Transform::new(
            cosine,
            sine,
            -sine,
            cosine,
            x * (canvas.scale - cosine) + y * sine,
            y * (canvas.scale - cosine) - x * sine,
        )
    });
    let mut pixels = vec![[0.0_f32; 4]; canvas.width * canvas.height];
    for layer in pointer.layers {
        if recolored.is_some() && layer.hidden_when_recolored {
            continue;
        }
        let transform = layer.turns_within.map_or(scaled, |_| turned);
        let mut stroke = Stroke::new(layer.line);
        stroke.join(Join::Round).cap(match layer.flat_ends {
            true => Cap::Butt,
            false => Cap::Round,
        });
        let filled = layer
            .filled
            .then(|| canvas.cover(layer.path, Fill::NonZero.into(), transform));
        let lined = (layer.line > 0.0).then(|| canvas.cover(layer.path, stroke.into(), transform));
        let bounds = layer
            .turns_within
            .map(|disc| canvas.cover(disc, Fill::NonZero.into(), scaled));
        let covered = |mask: &Option<Vec<u8>>, index: usize, without: f32| {
            mask.as_ref()
                .map_or(without, |mask| f32::from(mask[index]) / 255.0)
        };
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let clear = (1.0 - covered(&filled, index, 0.0)) * (1.0 - covered(&lined, index, 0.0));
            let alpha = (1.0 - clear) * covered(&bounds, index, 1.0) * layer.opacity;
            if alpha == 0.0 {
                continue;
            }
            let color = match layer.paint {
                Paint::Fill => fill,
                Paint::Outline => outline,
                Paint::Flat(color) => color,
                Paint::Fade(top, bottom, above, below) => {
                    let y = ((index / canvas.width) as f32 + 0.5) / canvas.scale;
                    above.mix(below, (y - top) / (bottom - top))
                }
            };
            for (under, over) in pixel.iter_mut().zip([color.b, color.g, color.r, 1.0]) {
                *under += (over - *under) * alpha;
            }
        }
    }
    let shadow = match recolored {
        Some(_) => pointer.shadow.map(|_| RECOLORED_SHADOW),
        None => pointer.shadow,
    };
    if let Some(shadow) = shadow {
        canvas.shade(&mut pixels, shadow);
    }
    pixels
        .iter()
        .flatten()
        .map(|channel| (channel * 255.0).round() as u8)
        .collect()
}

pub fn symbol(svg: &str, ink: Rgba, canvas: &Canvas) -> Vec<u8> {
    let scaled = Transform::scale(canvas.scale, canvas.scale);
    let mut cover = vec![0.0_f32; canvas.width * canvas.height];
    for path in svg.split("<path ").skip(1) {
        let mut values = path.split('"').skip(1).step_by(2);
        let opacity: Option<f32> = values.next().and_then(|opacity| opacity.parse().ok());
        let Some((opacity, drawn)) = opacity.zip(values.next()) else {
            continue;
        };
        let mask = canvas.cover(drawn, Fill::NonZero.into(), scaled);
        for (under, over) in cover.iter_mut().zip(mask) {
            *under += (1.0 - *under) * opacity * f32::from(over) / 255.0;
        }
    }
    cover
        .into_iter()
        .flat_map(|alpha| [ink.r, ink.g, ink.b, 1.0].map(|channel| channel * alpha))
        .map(|channel| (channel * 255.0).round() as u8)
        .collect()
}

impl Canvas {
    fn cover(&self, path: &str, style: Style, transform: Transform) -> Vec<u8> {
        Mask::new(path)
            .style(style)
            .transform(Some(transform))
            .size(self.width as u32, self.height as u32)
            .render()
            .0
    }

    fn shade(&self, pixels: &mut [[f32; 4]], shadow: Shadow) {
        let sigma = shadow.sigma * self.scale;
        let alpha: Vec<f32> = pixels.iter().map(|pixel| pixel[3]).collect();
        let soft = blurred_sideways(
            &blurred_sideways(&alpha, self.width, sigma),
            self.height,
            sigma,
        );
        let drop = shadow.drop * self.scale;
        let (whole, part) = (drop as usize, drop.fract());
        let above = |index: usize, rows: usize| {
            index
                .checked_sub(rows * self.width)
                .map_or(0.0, |index| soft[index])
        };
        for (index, pixel) in pixels.iter_mut().enumerate() {
            let cast = above(index, whole) * (1.0 - part) + above(index, whole + 1) * part;
            pixel[3] += cast * shadow.opacity * (1.0 - pixel[3]);
        }
    }
}

fn blurred_sideways(source: &[f32], width: usize, sigma: f32) -> Vec<f32> {
    let height = source.len() / width;
    let variance = sigma * sigma / BLUR_PASSES as f32;
    let radius = (((12.0 * variance + 1.0).sqrt() - 1.0) / 2.0).floor();
    let span = 2.0 * radius + 1.0;
    let edge = span * (variance - radius * (radius + 1.0) / 3.0)
        / (2.0 * ((radius + 1.0) * (radius + 1.0) - variance));
    let reach = radius as usize;
    let mut turned = vec![0.0; source.len()];
    let mut line = vec![0.0; width];
    let mut smooth = vec![0.0; width];
    for (row, values) in source.chunks_exact(width).enumerate() {
        line.copy_from_slice(values);
        for _ in 0..BLUR_PASSES {
            let at = |index: usize| line.get(index).copied().unwrap_or(0.0);
            let before = |index: usize, back: usize| {
                index.checked_sub(back).map_or(0.0, |index| line[index])
            };
            let mut sum: f32 = line.iter().take(reach + 1).sum();
            for (index, value) in smooth.iter_mut().enumerate() {
                let (entering, leaving) = (at(index + reach + 1), before(index, reach + 1));
                *value = (sum + edge * (entering + leaving)) / (span + 2.0 * edge);
                sum += entering - before(index, reach);
            }
            std::mem::swap(&mut line, &mut smooth);
        }
        for (column, value) in line.iter().enumerate() {
            turned[column * height + row] = *value;
        }
    }
    turned
}

#[cfg(test)]
mod tests {
    use super::*;
    use design::pointers::{
        ARROW, BLACK, CLOSED_HAND, COLUMN_RESIZE, NOT_ALLOWED, POINTING_HAND, PROGRESS, WAIT, WHITE,
    };

    const RED: Rgba = Rgba::rgb8(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb8(0, 0, 255);

    fn pixel(
        pointer: &Pointer,
        recolored: Option<[Rgba; 2]>,
        step: u32,
        (x, y): (usize, usize),
    ) -> Rgba {
        let scale = 4;
        let canvas = Canvas {
            width: pointer.size.0 as usize * scale,
            height: pointer.size.1 as usize * scale,
            scale: scale as f32,
        };
        let drawn = draw(pointer, recolored, step, &canvas);
        let at = (y * scale * canvas.width + x * scale) * 4;
        Rgba::rgb8(drawn[at + 2], drawn[at + 1], drawn[at])
    }

    #[test]
    fn the_chosen_colors_fill_the_hand_too_and_change_places_in_not_allowed() {
        let chosen = Some([RED, BLUE]);
        assert_eq!(pixel(&ARROW, None, 0, (7, 11)), BLACK);
        assert_eq!(pixel(&ARROW, chosen, 0, (7, 11)), RED);
        assert_eq!(pixel(&POINTING_HAND, None, 0, (16, 19)), WHITE);
        assert_eq!(pixel(&POINTING_HAND, chosen, 0, (16, 19)), RED);
        assert_eq!(pixel(&CLOSED_HAND, chosen, 0, (16, 17)), RED);
        assert_eq!(pixel(&NOT_ALLOWED, chosen, 0, (7, 11)), BLUE);
        assert_eq!(pixel(&COLUMN_RESIZE, chosen, 0, (15, 12)), RED);
    }

    #[test]
    fn the_wait_ball_turns_and_keeps_its_own_colors_and_the_arrow_beside_it_stays_still() {
        let chosen = Some([RED, BLUE]);
        let rim = (18, 11);
        assert_ne!(pixel(&WAIT, None, 0, rim), pixel(&WAIT, None, 10, rim));
        assert_eq!(pixel(&WAIT, None, 3, rim), pixel(&WAIT, chosen, 3, rim));
        assert_eq!(pixel(&PROGRESS, chosen, 0, (7, 11)), BLACK);
        assert_eq!(pixel(&PROGRESS, chosen, 4, (7, 11)), BLACK);
    }

    #[test]
    fn a_blur_keeps_the_amount_of_shadow_and_its_spread() {
        for sigma in [0.95_f32, 1.9, 7.6] {
            let mut dot = vec![0.0; 101];
            dot[50] = 1.0;
            let soft = blurred_sideways(&dot, 101, sigma);
            let amount: f32 = soft.iter().sum();
            let spread: f32 = soft
                .iter()
                .enumerate()
                .map(|(index, value)| value * (index as f32 - 50.0).powi(2))
                .sum();
            assert!((amount - 1.0).abs() < 1e-3);
            assert!((spread.sqrt() - sigma).abs() < 0.02 * sigma);
        }
    }
}
