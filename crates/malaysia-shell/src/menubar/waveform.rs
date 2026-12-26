use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use bk::backdrop::image_palette;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use ctappearance::backdrop::Oklab;
use ctdesign::Rgba;
use freya_core::prelude::*;
use freya_engine::prelude::{Color4f, Paint, RRect, SkRect};
use futures_channel::oneshot;
use malaysia_design::{
    WAVEFORM_BAR, WAVEFORM_BARS, WAVEFORM_GAP, WAVEFORM_HEIGHT, WAVEFORM_LIGHTNESS,
    WAVEFORM_PAUSED_OPACITY, WAVEFORM_TAPER,
};
use simple::sound::{Listener, Spectrum};
use torin::prelude::Size;

use super::tray::{MAX_PICTURE_BYTES, file_within};

const DRAWN_EVERY: Duration = Duration::from_millis(33);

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
        let heights = sound.as_deref_mut().map(|Sound { listener, spectrum }| {
            listener.pour(spectrum);
            spectrum.bars(Instant::now())
        });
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

fn artwork_tint(artwork: &Path) -> Option<Rgba> {
    let picture = std::fs::read(artwork).ok()?;
    let vivid = image_palette(&picture.into())?.vivid;
    Some(
        Oklab {
            l: WAVEFORM_LIGHTNESS,
            ..Oklab::from_rgba(vivid)
        }
        .to_rgba(),
    )
}

fn use_artwork_tint(artwork: Option<&PathBuf>) -> Option<Rgba> {
    let mut tint = use_state(|| None::<(PathBuf, Rgba)>);
    let mut asked = use_state(|| None::<PathBuf>);
    if asked.peek().as_ref() != artwork {
        asked.set(artwork.cloned());
        if let Some(artwork) = artwork.cloned() {
            let (sender, receiver) = oneshot::channel();
            let picture = artwork.clone();
            std::thread::spawn(move || {
                let _ = sender.send(artwork_tint(&picture));
            });
            spawn(async move {
                if let Ok(Some(found)) = receiver.await {
                    tint.set(Some((artwork, found)));
                }
            });
        }
    }
    tint.read()
        .as_ref()
        .filter(|(of, _)| Some(of) == artwork)
        .map(|(_, tint)| *tint)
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
        let tint = use_artwork_tint(artwork).unwrap_or(self.ink);
        let bars = use_drawing(|| Bars {
            sound: None,
            ink: tint,
        });
        {
            let mut bars = bars.borrow_mut();
            bars.sound = match (self.playing, bars.sound.take()) {
                (true, None) => sound(),
                (playing, heard) => heard.filter(|_| playing),
            };
            bars.ink = Rgba {
                a: match self.playing {
                    true => tint.a,
                    false => tint.a * WAVEFORM_PAUSED_OPACITY,
                },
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

#[cfg(test)]
mod tests {
    use super::*;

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
