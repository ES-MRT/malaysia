use bk::prelude::*;
use bk::style::continuous_corner;
use config::WidgetSize;
use design::{
    WIDGET_COVER_INK, WIDGET_COVER_LARGE_WAVEFORM, WIDGET_COVER_MEDIUM_ART,
    WIDGET_COVER_MEDIUM_ARTIST, WIDGET_COVER_MEDIUM_PLAY, WIDGET_COVER_MEDIUM_PROGRESS,
    WIDGET_COVER_MEDIUM_SKIP, WIDGET_COVER_MEDIUM_TITLE, WIDGET_COVER_MEDIUM_WAVEFORM,
    WIDGET_COVER_REVEAL_MS, WIDGET_COVER_SHADE, WIDGET_COVER_SHADE_STOPS, WIDGET_GAP,
    WIDGET_RADIUS, WIDGET_RECORD_LARGE_ARTIST, WIDGET_RECORD_LARGE_DISC, WIDGET_RECORD_LARGE_PIVOT,
    WIDGET_RECORD_LARGE_PLAY, WIDGET_RECORD_LARGE_PROGRESS, WIDGET_RECORD_LARGE_SKIP,
    WIDGET_RECORD_LARGE_TITLE, WIDGET_RECORD_LARGE_WAVEFORM, WIDGET_RECORD_MEDIUM_ARTIST,
    WIDGET_RECORD_MEDIUM_DISC, WIDGET_RECORD_MEDIUM_PIVOT, WIDGET_RECORD_MEDIUM_PLAY,
    WIDGET_RECORD_MEDIUM_PROGRESS, WIDGET_RECORD_MEDIUM_SKIP, WIDGET_RECORD_MEDIUM_TITLE,
    WIDGET_RECORD_MEDIUM_WAVEFORM, WIDGET_RECORD_SMALL_ARTIST, WIDGET_RECORD_SMALL_DISC,
    WIDGET_RECORD_SMALL_PIVOT, WIDGET_RECORD_SMALL_PLAY, WIDGET_RECORD_SMALL_TITLE,
    WIDGET_RECORD_SMALL_WAVEFORM, WIDGET_SMALL,
};
use services::bus::{Feed, Live, use_live};

use super::Tones;
use super::light::{OVER_PICTURES, edge_light};

use crate::shared::feeds::mpris::{self, Playing};
use crate::shared::player::music::{Form, Music, filling};
use crate::shared::player::now_playing::{framed, picture};

const SMALL: Form = Form {
    lines: Some([WIDGET_RECORD_SMALL_TITLE, WIDGET_RECORD_SMALL_ARTIST]),
    waveform: Some(WIDGET_RECORD_SMALL_WAVEFORM),
    play: Some(WIDGET_RECORD_SMALL_PLAY),
    pressed_whole: Some(WIDGET_SMALL),
    ..Form::EMPTY
};
const LARGE: Form = Form {
    lines: Some([WIDGET_RECORD_LARGE_TITLE, WIDGET_RECORD_LARGE_ARTIST]),
    waveform: Some(WIDGET_RECORD_LARGE_WAVEFORM),
    progress: Some(WIDGET_RECORD_LARGE_PROGRESS),
    play: Some(WIDGET_RECORD_LARGE_PLAY),
    skip: Some(WIDGET_RECORD_LARGE_SKIP),
    ..Form::EMPTY
};
const MEDIUM_COVER: Form = Form {
    art: Some(WIDGET_COVER_MEDIUM_ART),
    lines: Some([WIDGET_COVER_MEDIUM_TITLE, WIDGET_COVER_MEDIUM_ARTIST]),
    waveform: Some(WIDGET_COVER_MEDIUM_WAVEFORM),
    progress: Some(WIDGET_COVER_MEDIUM_PROGRESS),
    play: Some(WIDGET_COVER_MEDIUM_PLAY),
    skip: Some(WIDGET_COVER_MEDIUM_SKIP),
    ..Form::EMPTY
};
const LARGE_COVER: Form = Form {
    waveform: Some(WIDGET_COVER_LARGE_WAVEFORM),
    ..LARGE
};
const SMALL_VINYL: Form = Form {
    disc: Some(WIDGET_RECORD_SMALL_DISC),
    pivot: Some(WIDGET_RECORD_SMALL_PIVOT),
    ..SMALL
};
const MEDIUM_VINYL: Form = Form {
    disc: Some(WIDGET_RECORD_MEDIUM_DISC),
    pivot: Some(WIDGET_RECORD_MEDIUM_PIVOT),
    lines: Some([WIDGET_RECORD_MEDIUM_TITLE, WIDGET_RECORD_MEDIUM_ARTIST]),
    waveform: Some(WIDGET_RECORD_MEDIUM_WAVEFORM),
    progress: Some(WIDGET_RECORD_MEDIUM_PROGRESS),
    play: Some(WIDGET_RECORD_MEDIUM_PLAY),
    skip: Some(WIDGET_RECORD_MEDIUM_SKIP),
    ..Form::EMPTY
};
const LARGE_VINYL: Form = Form {
    disc: Some(WIDGET_RECORD_LARGE_DISC),
    pivot: Some(WIDGET_RECORD_LARGE_PIVOT),
    ..LARGE
};

#[derive(PartialEq)]
pub(super) struct Record {
    pub(super) size: WidgetSize,
    pub(super) vinyl: bool,
    pub(super) tones: Tones,
}

impl Component for Record {
    fn render(&self) -> impl IntoElement {
        let live = use_live::<Playing>();
        use_hook(|| live.start(mpris::watch));
        let tones = self.tones;
        let covering = |side, form| {
            FullCover {
                live,
                side,
                form,
                tones,
            }
            .into_element()
        };
        let form = match (self.vinyl, self.size) {
            (false, WidgetSize::Medium) => MEDIUM_COVER,
            (false, WidgetSize::Large) => {
                return covering(2.0 * WIDGET_SMALL + WIDGET_GAP, LARGE_COVER);
            }
            (false, _) => return covering(WIDGET_SMALL, SMALL),
            (true, WidgetSize::Medium) => MEDIUM_VINYL,
            (true, WidgetSize::Large) => LARGE_VINYL,
            (true, _) => SMALL_VINYL,
        };
        Music {
            live,
            form,
            ink: tones.label,
            scale: 1.0,
            calm: true,
        }
        .into_element()
    }
}

#[derive(PartialEq)]
struct FullCover {
    live: Live<Playing>,
    side: f32,
    form: Form,
    tones: Tones,
}

impl Component for FullCover {
    fn render(&self) -> impl IntoElement {
        let (live, tones) = (self.live, self.tones);
        let mut hovered = use_state(|| false);
        let controls = use_focus_state::<()>();
        let window = Platform::get().current_window();
        let by_keyboard = *window.navigation_mode.read() == NavigationMode::Keyboard;
        let revealed = *hovered.read() || by_keyboard && controls.get().is_some();
        let shown = use_animated_opacity(
            f32::from(revealed),
            Animation::Custom {
                duration_ms: WIDGET_COVER_REVEAL_MS,
                curve: |at| at,
            },
        );
        let music = |form, ink| Music {
            live,
            form,
            ink,
            scale: 1.0,
            calm: true,
        };
        let feed = live.feed.read();
        let playing = match &*feed {
            Feed::Ready(playing) => Some(playing),
            _ => None,
        };
        let corner = continuous_corner(WIDGET_RADIUS);
        let cover = rect()
            .expanded()
            .child(framed(playing.and_then(picture), self.side, corner))
            .child(edge_light(1.0 - tones.edge_light));
        if playing.is_none() {
            let words = Form {
                lines: self.form.lines,
                ..Form::EMPTY
            };
            return cover.child(music(words, tones.label));
        }
        let form = match shown > 0.0 {
            true => self.form,
            false => Form {
                lines: None,
                waveform: None,
                progress: None,
                ..self.form
            },
        };
        let shade = WIDGET_COVER_SHADE
            .into_iter()
            .zip(WIDGET_COVER_SHADE_STOPS)
            .fold(LinearGradient::new(), |shade, (ink, at)| {
                shade.stop((color(ink), at))
            });
        cover
            .on_pointer_enter(move |_| hovered.set_if_modified(true))
            .on_pointer_leave(move |_| hovered.set_if_modified(false))
            .child(
                filling()
                    .layer(2 * OVER_PICTURES)
                    .opacity(shown)
                    .corner_radius(corner)
                    .background(shade)
                    .child(music(form, WIDGET_COVER_INK).focused(controls, ())),
            )
    }
}
