use std::path::PathBuf;

use bk::style::text;
use bk::symbol::{Image, Symbol};
use ctdesign::{CAPTION, HEADLINE, TITLE_2};
use cursetools::bus::{Feed, use_live};
use freya_core::prelude::*;
use malaysia_config::WidgetSize;
use malaysia_design::{WIDGET_COVER, WIDGET_GAP, WIDGET_PADDING, WIDGET_SMALL};
use torin::prelude::{Alignment, Content, Direction, Size};

use super::Tones;
use super::listing::{Tap, covered};
use super::photos::decoded;
use crate::localize::tr;
use crate::menubar::mpris::{self, Playing};
use crate::menubar::tray::{MAX_PICTURE_BYTES, file_within};

#[derive(PartialEq)]
struct Artwork {
    path: Option<PathBuf>,
    side: f32,
    tones: Tones,
}

impl Component for Artwork {
    fn render_key(&self) -> DiffKey {
        (&self.path).into()
    }

    fn render(&self) -> impl IntoElement {
        let path = self.path.clone();
        let shown = use_hook(|| decoded(std::fs::read(path?).ok()?.into()));
        let missing = shown.is_none().then(|| {
            Image::system(Symbol::MusicNote)
                .font(TITLE_2)
                .color(self.tones.secondary)
        });
        covered(shown, self.side, self.tones).maybe_child(missing)
    }
}

fn controls(playing: &Playing, small: bool, tones: Tones) -> Rect {
    let button = |symbol, name: &'static str, method: &'static str| {
        let player = playing.player.clone();
        Tap {
            shown: Image::system(symbol)
                .font(TITLE_2)
                .color(tones.label)
                .into_element(),
            room: (Size::Inner, Size::Inner),
            name: name.to_owned(),
            tapped: (move |()| mpris::control(&player, method)).into(),
        }
    };
    let (symbol, name) = match playing.playing {
        true => (Symbol::Pause, tr!("pause")),
        false => (Symbol::Play, tr!("play")),
    };
    rect()
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .spacing(WIDGET_GAP)
        .maybe_child((!small).then(|| button(Symbol::Backward, tr!("previous-track"), "Previous")))
        .child(button(symbol, name, "PlayPause"))
        .maybe_child((!small).then(|| button(Symbol::Forward, tr!("next-track"), "Next")))
}

#[derive(PartialEq)]
pub struct NowPlaying {
    pub size: WidgetSize,
    pub tones: Tones,
}

impl Component for NowPlaying {
    fn render(&self) -> impl IntoElement {
        let tones = self.tones;
        let small = self.size == WidgetSize::Small;
        let live = use_live::<Playing>();
        use_hook(|| live.start(mpris::watch));
        let feed = live.feed.read();
        let playing = match &*feed {
            Feed::Ready(playing) => Some(playing),
            _ => None,
        };
        let (title, subtitle) = match playing {
            Some(playing) => (playing.title.clone(), playing.subtitle.clone()),
            None => (tr!("not-playing").to_owned(), String::new()),
        };
        let words = rect()
            .width(Size::fill())
            .child(
                text(title, HEADLINE, tones.label)
                    .width(Size::fill())
                    .text_overflow(TextOverflow::Ellipsis),
            )
            .child(
                text(subtitle, CAPTION, tones.secondary)
                    .width(Size::fill())
                    .text_overflow(TextOverflow::Ellipsis),
            );
        let artwork = |side| Artwork {
            path: playing
                .and_then(|playing| playing.artwork.clone())
                .filter(|path| file_within(path, MAX_PICTURE_BYTES)),
            side,
            tones,
        };
        let controls = playing.map(|playing| controls(playing, small, tones));
        if small {
            return rect()
                .expanded()
                .main_align(Alignment::SpaceBetween)
                .child(
                    rect()
                        .width(Size::fill())
                        .direction(Direction::Horizontal)
                        .content(Content::flex())
                        .child(artwork(WIDGET_COVER[0]))
                        .child(rect().width(Size::flex(1.0)))
                        .maybe_child(controls),
                )
                .child(words);
        }
        rect()
            .expanded()
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .spacing(WIDGET_GAP)
            .child(artwork(WIDGET_SMALL - 2.0 * WIDGET_PADDING))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .main_align(Alignment::SpaceBetween)
                    .child(words)
                    .maybe_child(controls),
            )
    }
}
