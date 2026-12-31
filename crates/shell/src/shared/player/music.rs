use std::time::Duration;

use bk::gesture::TapGesture;
use bk::interaction::use_interaction;
use bk::level::LevelSlider;
use bk::prelude::*;
use design::{
    WAVEFORM_HEIGHT, WIDGET_RADIUS, WIDGET_RECORD_BUTTON_ROOM, WIDGET_RECORD_QUIET,
    WIDGET_RECORD_TIMES, WIDGET_RECORD_TRACK, WIDGET_RECORD_TRACK_OPACITY,
    WIDGET_RECORD_TRACK_ROOM, WIDGET_RECORD_VOLUME_SYMBOL,
};
use services::bus::{Feed, Live, use_live};
use services::lock_layout::{at, put};
use services::sound::{self, Volume};
use torin::prelude::Position;

use super::now_playing::{clock, framed, picture, use_ticking_clock};
use super::waveform::{WAVEFORM_WIDTH, Waveform};
use crate::localize::tr;
use crate::shared::feeds::mpris::{self, Playing};
use crate::shared::look::glass::use_mirror;
use crate::shared::player::titles::Titles;
use crate::shared::player::turntable::Turntable;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Form {
    pub(crate) art: Option<[f32; 4]>,
    pub(crate) disc: Option<[f32; 3]>,
    pub(crate) pivot: Option<[f32; 2]>,
    pub(crate) lines: Option<[[f32; 4]; 2]>,
    pub(crate) waveform: Option<[f32; 3]>,
    pub(crate) progress: Option<[f32; 3]>,
    pub(crate) play: Option<[f32; 3]>,
    pub(crate) skip: Option<[f32; 2]>,
    pub(crate) volume: Option<[f32; 3]>,
    pub(crate) pressed_whole: Option<f32>,
}

impl Form {
    pub(crate) const EMPTY: Form = Form {
        art: None,
        disc: None,
        pivot: None,
        lines: None,
        waveform: None,
        progress: None,
        play: None,
        skip: None,
        volume: None,
        pressed_whole: None,
    };

    pub(crate) fn faced(self, vinyl: bool) -> Form {
        match vinyl {
            true => Form { art: None, ..self },
            false => Form { disc: None, ..self },
        }
    }
}

pub(crate) fn placed([left, top]: [f32; 2], [width, height]: [f32; 2]) -> Rect {
    put(at(left, top, width, height))
}

pub(crate) fn filling() -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .expanded()
}

#[derive(Clone)]
pub(crate) struct PasswordTakesKeys;

#[derive(PartialEq)]
pub(crate) struct Press {
    pub(crate) name: String,
    pub(crate) area: [f32; 4],
    pub(crate) radius: f32,
    pub(crate) shown: Element,
    pub(crate) pressed: Callback<(), ()>,
}

impl Component for Press {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let password_takes_keys = use_hook(|| try_consume_context::<PasswordTakesKeys>().is_some());
        let [left, top, width, height] = self.area;
        let [tapped, keyed, asked] = [(); 3].map(|()| self.pressed.clone());
        let button = interaction
            .attach(placed([left, top], [width, height]), true)
            .a11y_focusable(!password_takes_keys)
            .corner_radius(self.radius)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.name.clone())
            .a11y_builder(|node| node.add_action(AccessibilityAction::Click))
            .on_accessibility_action(move |event: Event<AccessibilityActionEventData>| {
                if event.action == AccessibilityAction::Click {
                    asked.call(());
                }
            })
            .on_key_down(move |event: Event<KeyboardEventData>| {
                if interaction.keyboard_focused() && event.is_press_event() {
                    event.prevent_default();
                    event.stop_propagation();
                    keyed.call(());
                }
            })
            .gesture(TapGesture::new().on_ended(move |_| tapped.call(())))
            .child(self.shown.clone());
        interaction.focus_ring(button, self.radius)
    }
}

#[derive(PartialEq)]
pub(crate) struct Music {
    pub(crate) live: Live<Playing>,
    pub(crate) form: Form,
    pub(crate) ink: Rgba,
    pub(crate) scale: f32,
    pub(crate) calm: bool,
}

impl Component for Music {
    fn render(&self) -> impl IntoElement {
        let Music {
            live,
            form,
            ink,
            scale,
            calm,
        } = *self;
        let feed = live.feed.read();
        let playing = match &*feed {
            Feed::Ready(playing) => Some(playing),
            _ => None,
        };
        let (title, artist) = match playing {
            Some(playing) => (playing.title.clone(), playing.subtitle.clone()),
            None => (tr!("not-playing").to_owned(), String::new()),
        };
        filling()
            .maybe_child(form.art.map(|art| {
                let [left, top, side, radius] = art.map(|length| length * scale);
                placed([left, top], [side, side])
                    .interactive(false)
                    .child(framed(playing.and_then(picture), side, radius))
            }))
            .maybe_child(form.disc.map(|disc| Turntable {
                playing: playing.cloned(),
                disc: disc.map(|length| length * scale),
                pivot: form.pivot.map(|pivot| pivot.map(|length| length * scale)),
                calm,
            }))
            .maybe_child(
                form.waveform
                    .zip(playing)
                    .map(|(at, playing)| bars(playing, at, ink, scale)),
            )
            .maybe_child(form.lines.map(|lines| Titles {
                texts: [title, artist],
                lines,
                ink,
                scale,
            }))
            .maybe_child(form.progress.zip(playing).map(|(bar, playing)| Progress {
                live,
                playing: playing.clone(),
                bar,
                ink,
                scale,
            }))
            .children(
                playing
                    .into_iter()
                    .flat_map(|playing| buttons(playing, form, ink, scale)),
            )
            .maybe_child(form.volume.map(|bar| Loudness { bar, ink, scale }))
    }
}

fn bars(playing: &Playing, [left, middle, zoom]: [f32; 3], ink: Rgba, scale: f32) -> Rect {
    let zoom = zoom * scale;
    let (width, height) = (WAVEFORM_WIDTH * zoom, WAVEFORM_HEIGHT * zoom);
    placed(
        [left * scale, middle * scale - height / 2.0],
        [width, height],
    )
    .interactive(false)
    .center()
    .child(rect().scale(zoom).child(Waveform {
        playing: playing.playing,
        artwork: playing.artwork.clone(),
        ink,
    }))
}

fn buttons(playing: &Playing, form: Form, ink: Rgba, scale: f32) -> Vec<Element> {
    let Some([x, y, size]) = form.play else {
        return Vec::new();
    };
    let button = |x: f32, size: f32, symbol: Symbol, name: &'static str, method: &'static str| {
        let room = size + WIDGET_RECORD_BUTTON_ROOM;
        let whole = form.pressed_whole.map(|side| [0.0, 0.0, side, side]);
        let area = whole
            .unwrap_or([x - room / 2.0, y - room / 2.0, room, room])
            .map(|length| length * scale);
        let player = playing.player.clone();
        Press {
            name: name.to_owned(),
            area,
            radius: match whole {
                Some(_) => WIDGET_RADIUS * scale,
                None => room * scale / 2.0,
            },
            shown: placed(
                [
                    (x - room / 2.0) * scale - area[0],
                    (y - room / 2.0) * scale - area[1],
                ],
                [room * scale; 2],
            )
            .center()
            .child(Image::system(symbol).size(size * scale).color(ink))
            .into_element(),
            pressed: Callback::new(move |()| mpris::control(&player, method)),
        }
        .into_element()
    };
    let (symbol, name) = match playing.playing {
        true => (Symbol::Pause, tr!("pause")),
        false => (Symbol::Play, tr!("play")),
    };
    let play = button(x, size, symbol, name, "PlayPause");
    match form.skip {
        Some([away, size]) => vec![
            button(
                x - away,
                size,
                Symbol::Backward,
                tr!("previous-track"),
                "Previous",
            ),
            play,
            button(x + away, size, Symbol::Forward, tr!("next-track"), "Next"),
        ],
        None => vec![play],
    }
}

fn level([left, top, width]: [f32; 3], scale: f32) -> Rect {
    let above = (WIDGET_RECORD_TRACK_ROOM - WIDGET_RECORD_TRACK) / 2.0;
    placed(
        [left * scale, (top - above) * scale],
        [width * scale, WIDGET_RECORD_TRACK_ROOM * scale],
    )
}

fn slider(name: impl Into<String>, value: State<f32>, ink: Rgba, scale: f32) -> LevelSlider {
    let track = Rgba {
        a: ink.a * WIDGET_RECORD_TRACK_OPACITY,
        ..ink
    };
    LevelSlider::new(name.into(), value).style(move |style| LevelSliderStyle {
        height: WIDGET_RECORD_TRACK_ROOM * scale,
        track_height: WIDGET_RECORD_TRACK * scale,
        knob_size: None,
        track: StateValue::new(ShapeStyle::Color(track)),
        fill: StateValue::new(ShapeStyle::Color(ink)),
        ..style
    })
}

#[derive(PartialEq)]
struct Progress {
    live: Live<Playing>,
    playing: Playing,
    bar: [f32; 3],
    ink: Rgba,
    scale: f32,
}

impl Component for Progress {
    fn render(&self) -> impl IntoElement {
        let (live, length, scale) = (self.live, self.playing.length, self.scale);
        let now = use_ticking_clock(live);
        let mut held = use_state(|| false);
        let mut sought = use_state(|| None::<f32>);
        let elapsed = match *sought.read() {
            Some(fraction) => length.mul_f32(fraction),
            None => self.playing.elapsed(*now.read()),
        };
        let fraction = match length.is_zero() {
            true => 0.0,
            false => elapsed.as_secs_f32() / length.as_secs_f32(),
        };
        let value = use_mirror(
            sought.read().unwrap_or(fraction),
            Callback::new(move |wanted: f32| match *held.peek() {
                true => sought.set(Some(wanted)),
                false => mpris::seek(live, wanted),
            }),
        );
        let [left, top, width] = self.bar;
        let [below, height, size] = WIDGET_RECORD_TIMES;
        let quiet = Rgba {
            a: self.ink.a * WIDGET_RECORD_QUIET,
            ..self.ink
        };
        let time = |time: Duration, sign| {
            text(clock(time, sign), BODY, quiet)
                .font_size(size * scale)
                .font_weight(500)
        };
        rect()
            .child(
                level(self.bar, scale)
                    .on_pointer_down(move |event: Event<PointerEventData>| {
                        if event.is_primary() {
                            event.stop_propagation();
                            held.set(true);
                        }
                    })
                    .on_global_pointer_up(move |_| {
                        held.set_if_modified(false);
                        if let Some(fraction) = sought.take() {
                            mpris::seek(live, fraction);
                        }
                    })
                    .child(
                        slider(
                            tr!(
                                "song-position",
                                at = clock(elapsed, ""),
                                of = clock(length, "")
                            ),
                            value,
                            self.ink,
                            scale,
                        )
                        .disabled(length.is_zero()),
                    ),
            )
            .child(
                placed(
                    [left * scale, (top + below - height / 2.0) * scale],
                    [width * scale, height * scale],
                )
                .interactive(false)
                .direction(Direction::Horizontal)
                .main_align(Alignment::SpaceBetween)
                .cross_align(Alignment::Center)
                .child(time(elapsed, ""))
                .child(time(length.saturating_sub(elapsed), "−")),
            )
    }
}

#[derive(PartialEq)]
struct Loudness {
    bar: [f32; 3],
    ink: Rgba,
    scale: f32,
}

impl Component for Loudness {
    fn render(&self) -> impl IntoElement {
        let recording = use_live::<Vec<String>>();
        let live = use_live::<Volume>();
        use_hook(|| {
            if let Some(recordings) = recording.listen() {
                live.start(move |volumes| sound::watch(volumes, recordings));
            }
        });
        let volume = match &*live.feed.read() {
            Feed::Ready(volume) => Some(*volume),
            _ => None,
        };
        let value = use_mirror(
            volume.map_or(0.0, |volume| volume.level),
            Callback::new(sound::set_level),
        );
        let quietest = match volume.is_some_and(|volume| volume.muted) {
            true => Symbol::SpeakerSlashFill,
            false => Symbol::SpeakerFill,
        };
        let (scale, ink) = (self.scale, self.ink);
        let [left, top, width] = self.bar;
        let [before, after, size] = WIDGET_RECORD_VOLUME_SYMBOL;
        let speaker = |symbol, left: f32| {
            let top = top + (WIDGET_RECORD_TRACK - size) / 2.0;
            placed([left * scale, top * scale], [size * scale; 2])
                .center()
                .child(Image::system(symbol).size(size * scale).color(ink))
        };
        rect()
            .child(speaker(quietest, left - before))
            .child(
                level(self.bar, scale)
                    .child(slider(tr!("sound"), value, ink, scale).disabled(volume.is_none())),
            )
            .child(speaker(Symbol::SpeakerWave3Fill, left + width + after))
    }
}
