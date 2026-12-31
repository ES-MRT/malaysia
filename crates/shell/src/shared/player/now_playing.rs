use std::path::PathBuf;
use std::time::{Duration, Instant};

use bk::platform::Timers;
use bk::progress::ProgressView;
use bk::style::text;
use bk::styles::{ProgressViewStyle, ShapeStyle, StateValue};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{BODY, Font, HEADLINE, SUBHEADLINE, TITLE_2};
use design::{
    NOW_PLAYING_ARTWORK, NOW_PLAYING_ARTWORK_RADIUS, NOW_PLAYING_GLYPH, NOW_PLAYING_PADDING,
    NOW_PLAYING_PROGRESS_GAP, NOW_PLAYING_SKIP_GLYPH, NOW_PLAYING_TEXT_GAP, NOW_PLAYING_TIME_GAP,
    NOW_PLAYING_TRACK, NOW_PLAYING_TRANSPORT, NOW_PLAYING_TRANSPORT_GAP,
    NOW_PLAYING_TRANSPORT_PITCH, NOW_PLAYING_WIDTH, shell_palette,
};
use freya_core::prelude::*;
use services::bus::{Feed, Live};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Size};

use super::waveform::Waveform;
use crate::localize::tr;
use crate::shared::base::thumbnails::{MAX_PICTURE_BYTES, decoded, file_within};
use crate::shared::feeds::mpris::{self, Playing};
use crate::shared::status::capsule::{self, palette};
use crate::shared::status::item::use_fitted;

const TICK: Duration = Duration::from_secs(1);
const NOTE: f32 = 0.25;

pub(crate) fn panel_size() -> (f32, f32) {
    (
        NOW_PLAYING_WIDTH,
        2.0 * NOW_PLAYING_PADDING
            + NOW_PLAYING_ARTWORK
            + NOW_PLAYING_PROGRESS_GAP
            + NOW_PLAYING_TRACK
            + NOW_PLAYING_TRANSPORT_GAP
            + NOW_PLAYING_TRANSPORT,
    )
}

pub(crate) struct NowPlaying {
    pub(crate) area: Area,
    pub(crate) live: Live<Playing>,
}

impl App for NowPlaying {
    fn render(&self) -> impl IntoElement {
        use_fitted(self.area, panel_size());
        capsule::panel(panel_size()).child(Playback { live: self.live })
    }
}

#[derive(PartialEq)]
pub(crate) struct Playback {
    pub(crate) live: Live<Playing>,
}

impl Component for Playback {
    fn render(&self) -> impl IntoElement {
        let now = use_ticking_clock(self.live);
        let menu = palette();
        let Feed::Ready(playing) = self.live.feed.read().clone() else {
            return rect()
                .expanded()
                .center()
                .child(text(tr!("not-playing"), HEADLINE, menu.fg))
                .into_element();
        };
        let elapsed = playing.elapsed(*now.read());
        let time_slack = (SUBHEADLINE.line_height as f32 - NOW_PLAYING_TRACK).max(0.0) / 2.0;
        let titles = rect()
            .width(Size::flex(1.0))
            .child(
                text(playing.title.clone(), HEADLINE, menu.fg)
                    .text_overflow(TextOverflow::Ellipsis),
            )
            .child(
                text(playing.subtitle.clone(), BODY, menu.shortcut_color)
                    .text_overflow(TextOverflow::Ellipsis),
            );
        rect()
            .expanded()
            .padding(Gaps::new_all(NOW_PLAYING_PADDING))
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(NOW_PLAYING_ARTWORK))
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(NOW_PLAYING_TEXT_GAP)
                    .child(artwork(
                        &playing,
                        NOW_PLAYING_ARTWORK,
                        NOW_PLAYING_ARTWORK_RADIUS,
                    ))
                    .child(titles)
                    .child(Waveform {
                        playing: playing.playing,
                        artwork: playing.artwork.clone(),
                        ink: menu.shortcut_color,
                    }),
            )
            .child(rect().height(Size::px(NOW_PLAYING_PROGRESS_GAP - time_slack)))
            .child(progress(elapsed, playing.length))
            .child(rect().height(Size::px(NOW_PLAYING_TRANSPORT_GAP - time_slack)))
            .child(transport(
                Some(&playing),
                NOW_PLAYING_GLYPH,
                NOW_PLAYING_SKIP_GLYPH,
                true,
                NOW_PLAYING_TRANSPORT,
                NOW_PLAYING_TRANSPORT_PITCH - NOW_PLAYING_TRANSPORT,
            ))
            .into_element()
    }
}

pub(crate) fn use_ticking_clock(live: Live<Playing>) -> State<Instant> {
    let now = use_state(Instant::now);
    use_hook(move || tick(Timers::get(), now, live));
    now
}

fn tick(timers: Timers, mut now: State<Instant>, live: Live<Playing>) {
    let Some(mut shown) = now.try_write() else {
        return;
    };
    let at = Instant::now();
    *shown = at;
    drop(shown);
    let second_ends_in = match &*live.feed.peek() {
        Feed::Ready(playing) => playing.second_ends_in(at),
        _ => None,
    };
    let wait = second_ends_in.unwrap_or(TICK).clamp(TICK / 20, TICK);
    let next = timers.clone();
    next.after(wait, move || tick(timers.clone(), now, live));
}

pub(crate) fn picture(playing: &Playing) -> Option<&PathBuf> {
    playing
        .artwork
        .as_ref()
        .filter(|path| file_within(path, MAX_PICTURE_BYTES))
}

pub(crate) fn artwork(playing: &Playing, side: f32, radius: f32) -> Element {
    framed(picture(playing), side, radius)
}

pub(crate) fn framed(
    picture: Option<&PathBuf>,
    side: f32,
    radius: impl Into<CornerRadius>,
) -> Element {
    let shell = shell_palette(&resolved());
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(radius)
        .overflow(Overflow::Clip)
        .background(color(shell.tile))
        .center()
        .child(match picture {
            Some(path) => Cover {
                path: path.clone(),
                side,
            }
            .into_element(),
            None => note(side),
        })
        .into_element()
}

fn note(side: f32) -> Element {
    Image::system(Symbol::MusicNote)
        .font(TITLE_2)
        .font_size((side * NOTE).max(TITLE_2.size as f32))
        .color(palette().shortcut_color)
        .into_element()
}

#[derive(PartialEq)]
struct Cover {
    path: PathBuf,
    side: f32,
}

impl Component for Cover {
    fn render_key(&self) -> DiffKey {
        (&self.path).into()
    }

    fn render(&self) -> impl IntoElement {
        let shown = use_hook(|| decoded(std::fs::read(&self.path).ok()?.into()));
        match shown {
            Some(shown) => image(shown)
                .width(Size::px(self.side))
                .height(Size::px(self.side))
                .aspect_ratio(AspectRatio::Max)
                .image_cover(ImageCover::Center)
                .into_element(),
            None => note(self.side),
        }
    }
}

pub(crate) fn transport(
    playing: Option<&Playing>,
    play: Font,
    skip: Font,
    previous: bool,
    side: f32,
    gap: f32,
) -> Element {
    let menu = palette();
    let ink = match playing {
        Some(_) => menu.fg,
        None => menu.disabled_fg,
    };
    let button = |symbol: Symbol, font: Font, label: &'static str, method: &'static str| {
        let player = playing.map(|playing| playing.player.clone());
        rect()
            .width(Size::px(side))
            .height(Size::px(side))
            .center()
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
        .main_align(Alignment::Center)
        .spacing(gap)
        .maybe_child(
            previous.then(|| button(Symbol::Backward, skip, tr!("previous-track"), "Previous")),
        )
        .child(button(symbol, play, label, "PlayPause"))
        .child(button(Symbol::Forward, skip, tr!("next-track"), "Next"))
        .into_element()
}

fn progress(elapsed: Duration, length: Duration) -> Element {
    let menu = palette();
    let fraction = match length.is_zero() {
        true => 0.0,
        false => elapsed.as_secs_f32() / length.as_secs_f32(),
    };
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(NOW_PLAYING_TIME_GAP)
        .child(text(clock(elapsed, ""), SUBHEADLINE, menu.shortcut_color))
        .child(rect().width(Size::flex(1.0)).child(
            ProgressView::determinate(tr!("now-playing"), fraction.clamp(0.0, 1.0)).style(
                move |style| ProgressViewStyle {
                    height: NOW_PLAYING_TRACK,
                    frame_height: NOW_PLAYING_TRACK,
                    fill: StateValue::new(ShapeStyle::Color(menu.shortcut_color)),
                    ..style
                },
            ),
        ))
        .child(text(
            clock(length.saturating_sub(elapsed), "−"),
            SUBHEADLINE,
            menu.shortcut_color,
        ))
        .into_element()
}

pub(crate) fn clock(time: Duration, sign: &str) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{sign}{minutes}:{seconds:02}"),
        _ => format!("{sign}{hours}:{minutes:02}:{seconds:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_have_no_leading_zero_and_show_hours_only_past_one_hour() {
        assert_eq!(clock(Duration::from_secs(24), ""), "0:24");
        assert_eq!(clock(Duration::from_secs(47 * 60 + 59), "−"), "−47:59");
        assert_eq!(clock(Duration::from_secs(3723), ""), "1:02:03");
    }
}
