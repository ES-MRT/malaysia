use bk::gesture::TapGesture;
use bk::prelude::*;
use bk::style::continuous_corner;
use design::{
    LOCK_OPEN_SONG_ART, LOCK_OPEN_SONG_ARTIST, LOCK_OPEN_SONG_DISC, LOCK_OPEN_SONG_GRIP,
    LOCK_OPEN_SONG_GRIP_OPACITY, LOCK_OPEN_SONG_PIVOT, LOCK_OPEN_SONG_PLAY,
    LOCK_OPEN_SONG_PROGRESS, LOCK_OPEN_SONG_RADIUS, LOCK_OPEN_SONG_SKIP, LOCK_OPEN_SONG_TITLE,
    LOCK_OPEN_SONG_VOLUME, LOCK_OPEN_SONG_WAVEFORM, LOCK_SONG_ART, LOCK_SONG_ARTIST,
    LOCK_SONG_DISC, LOCK_SONG_RADIUS, LOCK_SONG_TITLE, LOCK_SONG_WAVEFORM,
};
use services::bus::{Feed, Live};
use torin::prelude::Area;

use super::{Piece, plate, use_shape};
use crate::localize::tr;
use crate::shared::feeds::mpris::Playing;
use crate::shared::player::music::{Form, Music, Press, placed};

const CLOSED: Form = Form {
    art: Some(LOCK_SONG_ART),
    disc: Some(LOCK_SONG_DISC),
    lines: Some([LOCK_SONG_TITLE, LOCK_SONG_ARTIST]),
    waveform: Some(LOCK_SONG_WAVEFORM),
    ..Form::EMPTY
};
const OPEN: Form = Form {
    art: Some(LOCK_OPEN_SONG_ART),
    disc: Some(LOCK_OPEN_SONG_DISC),
    pivot: Some(LOCK_OPEN_SONG_PIVOT),
    lines: Some([LOCK_OPEN_SONG_TITLE, LOCK_OPEN_SONG_ARTIST]),
    waveform: Some(LOCK_OPEN_SONG_WAVEFORM),
    progress: Some(LOCK_OPEN_SONG_PROGRESS),
    play: Some(LOCK_OPEN_SONG_PLAY),
    skip: Some(LOCK_OPEN_SONG_SKIP),
    volume: Some(LOCK_OPEN_SONG_VOLUME),
    ..Form::EMPTY
};

#[derive(PartialEq)]
pub(super) struct Song {
    pub(super) live: Live<Playing>,
    pub(super) area: Area,
    pub(super) scale: f32,
    pub(super) open: State<bool>,
    pub(super) vinyl: bool,
    pub(super) over_song: bool,
}

impl Component for Song {
    fn render(&self) -> impl IntoElement {
        let title = match &*self.live.feed.read() {
            Feed::Ready(playing) => Some(playing.title.clone()),
            _ => None,
        };
        match title {
            Some(title) => Plate {
                live: self.live,
                area: self.area,
                scale: self.scale,
                open: self.open,
                vinyl: self.vinyl,
                over_song: self.over_song,
                title,
            }
            .into_element(),
            None => rect().into_element(),
        }
    }
}

#[derive(PartialEq)]
struct Plate {
    live: Live<Playing>,
    area: Area,
    scale: f32,
    open: State<bool>,
    vinyl: bool,
    over_song: bool,
    title: String,
}

impl Component for Plate {
    fn render(&self) -> impl IntoElement {
        let (mut open, scale) = (self.open, self.scale);
        let shown = *open.read();
        let (form, radius) = match shown {
            true => (OPEN, LOCK_OPEN_SONG_RADIUS * scale),
            false => (CLOSED, LOCK_SONG_RADIUS * scale),
        };
        let [veil, ink] = plate(self.over_song);
        let size = [self.area.width(), self.area.height()];
        let closing = Callback::new(move |()| open.set(false));
        let controls = match shown {
            true => rect()
                .child(Cover {
                    scale,
                    pressed: closing.clone(),
                })
                .child(grip(size[0], ink, scale, closing)),
            false => rect().child(Press {
                name: tr!("song-open", title = self.title.clone()),
                area: [0.0, 0.0, size[0], size[1]],
                radius,
                shown: rect().into_element(),
                pressed: Callback::new(move |()| open.set(true)),
            }),
        };
        placed([self.area.min_x(), self.area.min_y()], size)
            .corner_radius(continuous_corner(radius))
            .background(color(veil))
            .on_sized(use_shape(Piece::Song, radius))
            .on_pointer_press(|event: Event<PointerEventData>| event.stop_propagation())
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    open.set_if_modified(false);
                }
            })
            .child(Music {
                live: self.live,
                form: form.faced(self.vinyl),
                ink,
                scale,
                calm: false,
            })
            .child(controls)
    }
}

#[derive(PartialEq)]
struct Cover {
    scale: f32,
    pressed: Callback<(), ()>,
}

impl Component for Cover {
    fn render(&self) -> impl IntoElement {
        let [left, top, side, _] = LOCK_OPEN_SONG_ART.map(|length| length * self.scale);
        let pressed = self.pressed.clone();
        placed([left, top], [side, side])
            .gesture(TapGesture::new().on_ended(move |_| pressed.call(())))
    }
}

fn grip(width: f32, ink: Rgba, scale: f32, pressed: Callback<(), ()>) -> Press {
    let [top, long, thick] = LOCK_OPEN_SONG_GRIP.map(|length| length * scale);
    let area = [
        width / 2.0 - long,
        0.0,
        2.0 * long,
        LOCK_OPEN_SONG_ART[1] * scale,
    ];
    let bar = placed([long / 2.0, top], [long, thick])
        .corner_radius(thick / 2.0)
        .background(color(Rgba {
            a: ink.a * LOCK_OPEN_SONG_GRIP_OPACITY,
            ..ink
        }));
    Press {
        name: tr!("song-close").to_owned(),
        area,
        radius: area[3] / 2.0,
        shown: bar.into_element(),
        pressed,
    }
}
