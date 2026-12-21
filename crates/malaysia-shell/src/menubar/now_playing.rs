use std::time::{Duration, Instant};

use bk::platform::Timers;
use bk::progress::ProgressView;
use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, over_glass, resolved};
use ctdesign::{CAPTION_2, HEADLINE, SPACE_1, SUBHEADLINE, TITLE_2};
use cursetools::bus::{Feed, Live};
use freya_core::prelude::*;
use malaysia_design::{
    CONTROL_CENTER_GAP, NOW_PLAYING_ARTWORK, NOW_PLAYING_PADDING, NOW_PLAYING_WIDTH, shell_palette,
};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Size};

use super::mpris::{self, Playing};
use super::status::{closes_on_escape, use_fitted};
use crate::localize::tr;

const TICK: Duration = Duration::from_secs(1);

pub(crate) fn panel_size() -> (f32, f32) {
    (
        NOW_PLAYING_WIDTH,
        NOW_PLAYING_ARTWORK + 2.0 * NOW_PLAYING_PADDING,
    )
}

pub(super) struct NowPlaying {
    pub(super) area: Area,
    pub(super) live: Live<Playing>,
}

impl App for NowPlaying {
    fn render(&self) -> impl IntoElement {
        use_fitted(self.area, panel_size());
        rect()
            .expanded()
            .on_global_key_down(closes_on_escape)
            .child(Playback { live: self.live })
    }
}

#[derive(PartialEq)]
pub(crate) struct Playback {
    pub(crate) live: Live<Playing>,
}

impl Component for Playback {
    fn render(&self) -> impl IntoElement {
        let now = use_ticking_clock();
        let Feed::Ready(playing) = self.live.feed.read().clone() else {
            return rect()
                .expanded()
                .center()
                .child(text(
                    tr!("not-playing"),
                    HEADLINE,
                    over_glass(resolved().menu).fg,
                ))
                .into_element();
        };
        let elapsed = playing.elapsed(*now.read());
        rect()
            .expanded()
            .padding(Gaps::new_all(NOW_PLAYING_PADDING))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .spacing(NOW_PLAYING_PADDING)
            .child(artwork(&playing, NOW_PLAYING_ARTWORK, CONTROL_CENTER_GAP))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::flex())
                    .child(text(
                        playing.title.clone(),
                        HEADLINE,
                        over_glass(resolved().menu).fg,
                    ))
                    .child(text(
                        playing.subtitle.clone(),
                        SUBHEADLINE,
                        over_glass(resolved().menu).shortcut_color,
                    ))
                    .child(rect().height(Size::flex(1.0)))
                    .child(transport(Some(&playing), TITLE_2))
                    .child(rect().height(Size::flex(1.0)))
                    .child(progress(elapsed, playing.length)),
            )
            .into_element()
    }
}

fn use_ticking_clock() -> State<Instant> {
    let now = use_state(Instant::now);
    use_hook(move || tick(Timers::get(), now));
    now
}

fn tick(timers: Timers, mut now: State<Instant>) {
    let Some(mut shown) = now.try_write() else {
        return;
    };
    *shown = Instant::now();
    drop(shown);
    let next = timers.clone();
    next.after(TICK, move || tick(timers.clone(), now));
}

pub(crate) fn artwork(playing: &Playing, side: f32, radius: f32) -> Element {
    let shell = shell_palette(&resolved());
    let picture = playing.artwork.as_ref().filter(|path| path.exists());
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(radius)
        .overflow(Overflow::Clip)
        .background(color(shell.tile))
        .center()
        .child(match picture {
            Some(path) => {
                let read = path.clone();
                Image::deferred(path, Symbol::MusicNote, move || {
                    std::fs::read(&read).ok().map(Into::into)
                })
                .frame(side, side)
                .into_element()
            }
            None => Image::system(Symbol::MusicNote)
                .font(TITLE_2)
                .color(over_glass(resolved().menu).shortcut_color)
                .into_element(),
        })
        .into_element()
}

pub(super) fn transport(playing: Option<&Playing>, font: ctdesign::Font) -> Element {
    let menu = over_glass(resolved().menu);
    let ink = match playing {
        Some(_) => menu.fg,
        None => menu.disabled_fg,
    };
    let button = |symbol: Symbol, label: &'static str, method: &'static str| {
        let player = playing.map(|playing| playing.player.clone());
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label)
            .maybe(player.is_some(), |button| {
                button.on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    if let Some(player) = &player {
                        mpris::control(player, method)
                    }
                })
            })
            .child(Image::system(symbol).font(font).color(ink))
            .into_element()
    };
    let (symbol, label) = match playing.is_some_and(|playing| playing.playing) {
        true => (Symbol::Pause, tr!("pause")),
        false => (Symbol::Play, tr!("play")),
    };
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .main_align(Alignment::SpaceAround)
        .cross_align(Alignment::Center)
        .child(button(Symbol::Backward, tr!("previous-track"), "Previous"))
        .child(button(symbol, label, "PlayPause"))
        .child(button(Symbol::Forward, tr!("next-track"), "Next"))
        .into_element()
}

fn progress(elapsed: Duration, length: Duration) -> Element {
    let menu = over_glass(resolved().menu);
    let fraction = match length.is_zero() {
        true => 0.0,
        false => elapsed.as_secs_f32() / length.as_secs_f32(),
    };
    let times = rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .child(text(clock(elapsed, ""), CAPTION_2, menu.shortcut_color))
        .child(rect().width(Size::flex(1.0)))
        .child(text(
            clock(length.saturating_sub(elapsed), "−"),
            CAPTION_2,
            menu.shortcut_color,
        ));
    rect()
        .width(Size::fill())
        .spacing(SPACE_1)
        .child(ProgressView::determinate(
            tr!("now-playing"),
            fraction.clamp(0.0, 1.0),
        ))
        .child(times)
        .into_element()
}

fn clock(time: Duration, sign: &str) -> String {
    let seconds = time.as_secs();
    format!("{sign}{:02}:{:02}", seconds / 60, seconds % 60)
}
