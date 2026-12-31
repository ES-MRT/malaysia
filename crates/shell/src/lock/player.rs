use bk::canvas::Canvas;
use bk::prelude::*;
use config::LockPlayer;
use design::{
    LOCK_PLAYER_ART, LOCK_PLAYER_ART_RADIUS, LOCK_PLAYER_ART_SHADOW, LOCK_PLAYER_ART_SHADOW_INK,
    LOCK_PLAYER_ARTIST, LOCK_PLAYER_BACKDROP_BLUR, LOCK_PLAYER_BACKDROP_OVERSCAN,
    LOCK_PLAYER_BACKDROP_SATURATION, LOCK_PLAYER_BACKDROP_SHADE, LOCK_PLAYER_BACKDROP_SLICE,
    LOCK_PLAYER_DISC, LOCK_PLAYER_PIVOT, LOCK_PLAYER_PLAY, LOCK_PLAYER_PROGRESS, LOCK_PLAYER_SKIP,
    LOCK_PLAYER_SMALL_WAVEFORM, LOCK_PLAYER_TITLE, LOCK_PLAYER_VEIL, LOCK_PLAYER_VEIL_BLUR,
    LOCK_PLAYER_VEIL_RADIUS, LOCK_PLAYER_VEIL_REACH, LOCK_PLAYER_VOLUME,
};
use freya_engine::prelude::{
    BlurStyle, FilterMode, MaskFilter, Paint, RRect, SamplingOptions, SkImage, SkRect, TileMode,
    blur, color_filters, raster_n32_premul,
};
use services::bus::{Feed, Live};
use services::lock_layout::{PlacedPlayer, put};
use torin::prelude::Area;

use super::INK;

use crate::shared::feeds::mpris::Playing;
use crate::shared::player::music::{Form, Music, filling, placed};
use crate::shared::player::now_playing::picture;
use crate::shared::player::turntable::{squared, tint};
use crate::shared::player::waveform::{WideWaveform, use_from_artwork};

const ART: Form = Form {
    art: Some([0.0, 0.0, LOCK_PLAYER_ART, LOCK_PLAYER_ART_RADIUS]),
    disc: Some(LOCK_PLAYER_DISC),
    pivot: Some(LOCK_PLAYER_PIVOT),
    ..Form::EMPTY
};
const FACTS: Form = Form {
    lines: Some([LOCK_PLAYER_TITLE, LOCK_PLAYER_ARTIST]),
    waveform: Some(LOCK_PLAYER_SMALL_WAVEFORM),
    progress: Some(LOCK_PLAYER_PROGRESS),
    play: Some(LOCK_PLAYER_PLAY),
    skip: Some(LOCK_PLAYER_SKIP),
    volume: Some(LOCK_PLAYER_VOLUME),
    ..Form::EMPTY
};
const BLURS_OUT: f32 = 3.0;
const LUMINANCE: [f32; 3] = [0.213, 0.715, 0.072];

#[derive(PartialEq)]
pub(super) struct Player {
    pub(super) live: Live<Playing>,
    pub(super) look: LockPlayer,
    pub(super) placed: PlacedPlayer,
    pub(super) index: usize,
    pub(super) left: f32,
}

impl Component for Player {
    fn render(&self) -> impl IntoElement {
        let (look, index) = (&self.look, self.index);
        let PlacedPlayer {
            scale,
            art,
            facts,
            waveform,
            ..
        } = &self.placed;
        let feed = self.live.feed.read();
        let Feed::Ready(playing) = &*feed else {
            return rect().into_element();
        };
        let music = |form| Music {
            live: self.live,
            form,
            ink: INK,
            scale: *scale,
            calm: false,
        };
        let here = |(display, area): &(usize, Area)| (*display == index).then_some(*area);
        filling()
            .maybe_child(look.wide_waveform.then(|| {
                placed([0.0, waveform.min_y()], [0.0, waveform.height()])
                    .width(Size::fill())
                    .interactive(false)
                    .child(WideWaveform {
                        playing: playing.playing,
                        artwork: picture(playing).cloned(),
                        ink: INK,
                        left: waveform.min_x() - self.left,
                        width: waveform.width(),
                    })
            }))
            .maybe_child(here(facts).filter(|_| !look.tinted).map(soft_veil))
            .maybe_child(here(art).map(|area| {
                let [below, blur] = LOCK_PLAYER_ART_SHADOW;
                let shadow = Shadow::new()
                    .y(below)
                    .blur(blur)
                    .color(color(LOCK_PLAYER_ART_SHADOW_INK));
                put(area)
                    .corner_radius(LOCK_PLAYER_ART_RADIUS * scale)
                    .maybe(!look.vinyl, |cover| cover.shadow(shadow))
                    .child(music(ART.faced(look.vinyl)))
            }))
            .maybe_child(here(facts).map(|area| {
                put(area).child(music(Form {
                    waveform: FACTS.waveform.filter(|_| !look.wide_waveform),
                    ..FACTS
                }))
            }))
            .into_element()
    }
}

fn soft_veil(facts: Area) -> Rect {
    let [across, down] = LOCK_PLAYER_VEIL_REACH;
    let room = BLURS_OUT * LOCK_PLAYER_VEIL_BLUR;
    let (width, height) = (facts.width() + 2.0 * across, facts.height() + 2.0 * down);
    put(facts.inflate(across + room, down + room))
        .interactive(false)
        .child(Canvas::new(
            u64::from(width.to_bits()) << 32 | u64::from(height.to_bits()),
            move |context| {
                let mut paint = Paint::new(tint(LOCK_PLAYER_VEIL), None);
                paint.set_mask_filter(MaskFilter::blur(
                    BlurStyle::Normal,
                    LOCK_PLAYER_VEIL_BLUR,
                    None,
                ));
                let shape = SkRect::from_xywh(room, room, width, height);
                context.canvas.draw_rrect(
                    RRect::new_rect_xy(shape, LOCK_PLAYER_VEIL_RADIUS, LOCK_PLAYER_VEIL_RADIUS),
                    &paint,
                );
            },
        ))
}

fn saturated(amount: f32) -> [f32; 20] {
    let mut matrix = [0.0; 20];
    for row in 0..3 {
        for (column, share) in LUMINANCE.into_iter().enumerate() {
            let own = f32::from(row == column);
            matrix[row * 5 + column] = share + (own - share) * amount;
        }
    }
    matrix[18] = 1.0;
    matrix
}

fn bathed(artwork: &SkImage, displays: usize) -> Option<SkImage> {
    let [slice, height] = LOCK_PLAYER_BACKDROP_SLICE;
    let width = slice * displays as f32;
    let side = width + 2.0 * LOCK_PLAYER_BACKDROP_OVERSCAN;
    let mut surface = raster_n32_premul((width as i32, height as i32))?;
    let mut paint = Paint::default();
    paint.set_color_filter(color_filters::matrix_row_major(
        &saturated(LOCK_PLAYER_BACKDROP_SATURATION),
        None,
    ));
    paint.set_image_filter(blur(
        (LOCK_PLAYER_BACKDROP_BLUR, LOCK_PLAYER_BACKDROP_BLUR),
        TileMode::Clamp,
        None,
        None,
    ));
    let canvas = surface.canvas();
    canvas.draw_image_rect_with_sampling_options(
        artwork,
        None,
        SkRect::from_xywh(
            -LOCK_PLAYER_BACKDROP_OVERSCAN,
            (height - side) / 2.0,
            side,
            side,
        ),
        SamplingOptions::from(FilterMode::Linear),
        &paint,
    );
    canvas.draw_paint(&Paint::new(tint(LOCK_PLAYER_BACKDROP_SHADE), None));
    Some(surface.image_snapshot())
}

#[derive(PartialEq)]
pub(super) struct SongBackdrop {
    pub(super) live: Live<Playing>,
    pub(super) index: usize,
    pub(super) count: usize,
}

impl Component for SongBackdrop {
    fn render_key(&self) -> DiffKey {
        (&self.count).into()
    }

    fn render(&self) -> impl IntoElement {
        let (index, count) = (self.index, self.count);
        let feed = self.live.feed.read();
        let playing = match &*feed {
            Feed::Ready(playing) => Some(playing),
            _ => None,
        };
        let bath = use_from_artwork(playing.and_then(picture), move |artwork| {
            bathed(&squared(artwork)?, count)
        });
        let picture = bath.as_ref().map_or(0, SkImage::unique_id);
        let shown = playing.map(|_| {
            Canvas::new(u64::from(picture) << 32 | index as u64, move |context| {
                let Some(bath) = &bath else {
                    let shade = Paint::new(tint(LOCK_PLAYER_BACKDROP_SHADE), None);
                    context.canvas.draw_paint(&shade);
                    return;
                };
                let [slice, height] = LOCK_PLAYER_BACKDROP_SLICE;
                let stretch = (context.width / slice, context.height / height);
                context.canvas.scale(stretch);
                context.canvas.draw_image_with_sampling_options(
                    bath,
                    (-slice * index as f32, 0.0),
                    SamplingOptions::from(FilterMode::Linear),
                    None,
                );
            })
        });
        filling().layer(-1).interactive(false).maybe_child(shown)
    }
}
