use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use bk::animation::use_reduced_motion;
use bk::backdrop::image_palette;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use ctappearance::backdrop::{ImagePalette, Oklab};
use ctdesign::Rgba;
use design::{
    LOCK_PLAYER_WAVEFORM_BAR, LOCK_PLAYER_WAVEFORM_CHROMA, LOCK_PLAYER_WAVEFORM_STEP,
    LOCK_PLAYER_WAVEFORM_TAPER, WAVEFORM_BAR, WAVEFORM_BARS, WAVEFORM_GAP, WAVEFORM_HEIGHT,
    WAVEFORM_LIGHTNESS, WAVEFORM_PAUSED_OPACITY, WAVEFORM_TAPER,
};
use freya_core::prelude::*;
use freya_engine::prelude::{Color4f, Paint, RRect, SkRect};
use futures_channel::oneshot;
use simple::sound::{Listener, Spectrum};
use torin::prelude::Size;

use super::tray::{MAX_PICTURE_BYTES, file_within};

pub(super) const DRAWN_EVERY: Duration = Duration::from_millis(33);

pub(crate) const WAVEFORM_WIDTH: f32 =
    WAVEFORM_BARS as f32 * (WAVEFORM_BAR + WAVEFORM_GAP) - WAVEFORM_GAP;

struct Sound {
    listener: Listener,
    spectrum: Spectrum,
}

thread_local! {
    static SOUND: RefCell<Weak<RefCell<Sound>>> = const { RefCell::new(Weak::new()) };
}

fn sound() -> Option<Rc<RefCell<Sound>>> {
    SOUND.with_borrow_mut(|shared| {
        shared.upgrade().or_else(|| {
            let sound = Rc::new(RefCell::new(Sound {
                listener: Listener::start("Malaysia").ok()?,
                spectrum: Spectrum::new(WAVEFORM_BARS),
            }));
            *shared = Rc::downgrade(&sound);
            Some(sound)
        })
    })
}

fn heard_while(playing: bool, heard: Option<Rc<RefCell<Sound>>>) -> Option<Rc<RefCell<Sound>>> {
    playing.then(|| heard.or_else(sound)).flatten()
}

impl Sound {
    fn bars(&mut self) -> &[f32] {
        self.listener.pour(&mut self.spectrum);
        self.spectrum.bars(Instant::now())
    }
}

fn band_and_reach(bar: usize) -> (usize, f32) {
    let from_centre = (2 * bar).abs_diff(WAVEFORM_BARS - 1) / 2;
    let right = usize::from(bar >= WAVEFORM_BARS / 2);
    (
        2 * from_centre + right,
        1.0 - WAVEFORM_TAPER * from_centre as f32,
    )
}

struct Bars {
    sound: Option<Rc<RefCell<Sound>>>,
    ink: Rgba,
}

impl Drawing for Bars {
    fn draw(&mut self, context: &mut CanvasContext, _: f32) {
        let mut sound = self.sound.as_ref().map(|sound| sound.borrow_mut());
        let heights = sound.as_deref_mut().map(Sound::bars);
        let Rgba { r, g, b, a } = self.ink;
        let mut paint = Paint::new(Color4f::new(r, g, b, a), None);
        paint.set_anti_alias(true);
        for bar in 0..WAVEFORM_BARS {
            let (band, reach) = band_and_reach(bar);
            let level = heights.map_or(0.0, |heights| heights[band]);
            let height = WAVEFORM_BAR + (WAVEFORM_HEIGHT - WAVEFORM_BAR) * level * reach;
            let shape = SkRect::from_xywh(
                bar as f32 * (WAVEFORM_BAR + WAVEFORM_GAP),
                (context.height - height) / 2.0,
                WAVEFORM_BAR,
                height,
            );
            context.canvas.draw_rrect(
                RRect::new_rect_xy(shape, WAVEFORM_BAR / 2.0, WAVEFORM_BAR / 2.0),
                &paint,
            );
        }
    }
}

fn artwork_palette(artwork: &Path) -> Option<ImagePalette> {
    image_palette(&std::fs::read(artwork).ok()?.into())
}

fn lit(color: Oklab) -> Rgba {
    Oklab {
        l: WAVEFORM_LIGHTNESS,
        ..color
    }
    .to_rgba()
}

pub(crate) fn use_from_artwork<T: Clone + Send + 'static>(
    artwork: Option<&PathBuf>,
    read: impl FnOnce(&Path) -> Option<T> + Send + 'static,
) -> Option<T> {
    let mut found = use_state(|| None::<T>);
    let mut asked = use_state(|| None::<PathBuf>);
    if asked.peek().as_ref() != artwork {
        asked.set(artwork.cloned());
        match artwork.cloned() {
            Some(artwork) => {
                let (sender, receiver) = oneshot::channel();
                let picture = artwork.clone();
                std::thread::spawn(move || {
                    let _ = sender.send(read(&picture));
                });
                spawn(async move {
                    if let Ok(shown) = receiver.await
                        && asked.peek().as_ref() == Some(&artwork)
                    {
                        found.set(shown);
                    }
                });
            }
            None => found.set(None),
        }
    }
    found.read().clone()
}

#[derive(PartialEq)]
pub(crate) struct Waveform {
    pub(crate) playing: bool,
    pub(crate) artwork: Option<PathBuf>,
    pub(crate) ink: Rgba,
}

impl Component for Waveform {
    fn render(&self) -> impl IntoElement {
        let artwork = self
            .artwork
            .as_ref()
            .filter(|artwork| file_within(artwork, MAX_PICTURE_BYTES));
        let tint = use_from_artwork(artwork, artwork_palette)
            .map_or(self.ink, |palette| lit(Oklab::from_rgba(palette.vivid)));
        let bars = use_drawing(|| Bars {
            sound: None,
            ink: tint,
        });
        {
            let mut bars = bars.borrow_mut();
            bars.sound = heard_while(self.playing, bars.sound.take());
            bars.ink = Rgba {
                a: tint.a * opacity(self.playing),
                ..tint
            };
        }
        rect()
            .width(Size::px(WAVEFORM_WIDTH))
            .height(Size::px(WAVEFORM_HEIGHT))
            .child(
                AnimatedCanvas::new(bars)
                    .minimum_interval(DRAWN_EVERY)
                    .paused(!self.playing),
            )
    }
}

fn opacity(playing: bool) -> f32 {
    match playing {
        true => 1.0,
        false => WAVEFORM_PAUSED_OPACITY,
    }
}

const PITCH: f32 = LOCK_PLAYER_WAVEFORM_STEP[1];

fn bars_shown(left: f32, bars: usize, display: f32) -> Range<usize> {
    let first = (-left / PITCH).floor().max(0.0) as usize;
    let end = ((display - left) / PITCH).ceil().max(0.0) as usize;
    first.min(bars)..end.min(bars)
}

struct WideBars {
    sound: Option<Rc<RefCell<Sound>>>,
    colors: Option<[Oklab; 3]>,
    ink: Rgba,
    opacity: f32,
    left: f32,
    width: f32,
}

impl WideBars {
    fn color(&self, out: f32) -> Rgba {
        let Some([middle, between, edge]) = self.colors else {
            return self.ink;
        };
        let (from, to, along) = match out < 0.5 {
            true => (middle, between, 2.0 * out),
            false => (between, edge, 2.0 * out - 1.0),
        };
        lit(Oklab {
            l: WAVEFORM_LIGHTNESS,
            a: from.a + (to.a - from.a) * along,
            b: from.b + (to.b - from.b) * along,
        })
    }
}

impl Drawing for WideBars {
    fn draw(&mut self, context: &mut CanvasContext, _: f32) {
        let mut sound = self.sound.as_ref().map(|sound| sound.borrow_mut());
        let heights = sound.as_deref_mut().map(Sound::bars);
        let bars = (self.width / PITCH).round() as usize;
        let thickness = PITCH * LOCK_PLAYER_WAVEFORM_BAR;
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        for bar in bars_shown(self.left, bars, context.width) {
            let out = (2 * bar + 1).abs_diff(bars) as f32 / bars as f32;
            let level = heights.map_or(0.0, |heights| {
                let band = out * (heights.len() - 1) as f32;
                let (low, high) = (heights[band as usize], heights[band.ceil() as usize]);
                low + (high - low) * band.fract()
            });
            let reach = level * (1.0 - LOCK_PLAYER_WAVEFORM_TAPER * out);
            let height = thickness + (context.height - thickness) * reach;
            let Rgba { r, g, b, a } = self.color(out);
            paint.set_color4f(Color4f::new(r, g, b, a * self.opacity), None);
            let shape = SkRect::from_xywh(
                self.left + bar as f32 * PITCH + (PITCH - thickness) / 2.0,
                (context.height - height) / 2.0,
                thickness,
                height,
            );
            context.canvas.draw_rrect(
                RRect::new_rect_xy(shape, thickness / 2.0, thickness / 2.0),
                &paint,
            );
        }
    }
}

fn wide_colors(palette: ImagePalette) -> [Oklab; 3] {
    let chroma = |color: &Oklab| color.a.hypot(color.b);
    let mut colors = palette.colors.map(Oklab::from_rgba);
    colors.sort_by(|one, other| chroma(other).total_cmp(&chroma(one)));
    let [gray, vivid] = LOCK_PLAYER_WAVEFORM_CHROMA;
    let [_, between, edge] = colors.map(|color| match chroma(&color) {
        faint if faint > gray && faint < vivid => Oklab {
            l: color.l,
            a: color.a * vivid / faint,
            b: color.b * vivid / faint,
        },
        _ => color,
    });
    [Oklab::from_rgba(palette.vivid), between, edge]
}

#[derive(PartialEq)]
pub(crate) struct WideWaveform {
    pub(crate) playing: bool,
    pub(crate) artwork: Option<PathBuf>,
    pub(crate) ink: Rgba,
    pub(crate) left: f32,
    pub(crate) width: f32,
}

impl Component for WideWaveform {
    fn render(&self) -> impl IntoElement {
        let moves = self.playing && !*use_reduced_motion().read();
        let colors = use_from_artwork(self.artwork.as_ref(), artwork_palette).map(wide_colors);
        let bars = use_drawing(|| WideBars {
            sound: None,
            colors,
            ink: self.ink,
            opacity: 1.0,
            left: self.left,
            width: self.width,
        });
        {
            let mut bars = bars.borrow_mut();
            bars.sound = heard_while(moves, bars.sound.take());
            bars.colors = colors;
            bars.ink = self.ink;
            bars.opacity = opacity(self.playing);
            (bars.left, bars.width) = (self.left, self.width);
        }
        rect().expanded().child(
            AnimatedCanvas::new(bars)
                .minimum_interval(DRAWN_EVERY)
                .paused(!moves),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wide_waveform_goes_on_in_the_next_display_with_no_bar_lost_at_the_edge() {
        let bars = 100;
        let at = |left: f32, bar: usize| left + bar as f32 * PITCH;
        let (first, next) = (
            bars_shown(40.0, bars, 1366.0),
            bars_shown(40.0 - 1366.0, bars, 1920.0),
        );
        assert_eq!((first.start, next.end), (0, bars));
        assert!(next.start < first.end && first.end - next.start <= 1);
        let shared = next.start;
        assert_eq!(at(40.0, shared) - 1366.0, at(40.0 - 1366.0, shared));
        assert!(at(40.0, shared) < 1366.0 && at(40.0, shared + 1) > 1366.0);
        assert_eq!(bars_shown(2000.0, bars, 1920.0), 0..0);
        assert_eq!(bars_shown(-3000.0, bars, 1920.0), bars..bars);
    }

    #[test]
    fn the_lowest_pitches_take_the_middle_bars_and_the_outer_bars_reach_less() {
        let placed: Vec<(usize, f32)> = (0..WAVEFORM_BARS).map(band_and_reach).collect();
        let bands: Vec<usize> = placed.iter().map(|(band, _)| *band).collect();
        assert_eq!(bands, [4, 2, 0, 1, 3, 5]);
        assert_eq!(placed[2].1, 1.0);
        assert!(placed[1].1 < 1.0 && placed[0].1 < placed[1].1);
        assert_eq!(placed[0].1, placed[5].1);
    }
}
