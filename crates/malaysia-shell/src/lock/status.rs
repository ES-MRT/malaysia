use bk::canvas::Canvas;
use bk::prelude::*;
use bk::style::continuous_corner;
use cursetools::bus::{Feed, Live};
use malaysia_design::{
    LOCK_BUTTON_INK, LOCK_PANEL_BLUR, LOCK_PANEL_GAP, LOCK_PANEL_RADIUS, LOCK_PILL_ARTWORK,
    LOCK_PILL_ARTWORK_RADIUS, LOCK_PILL_HEIGHT, LOCK_PILL_PADDING, LOCK_PILL_VEIL, LOCK_STATUS_GAP,
};
use torin::prelude::{Direction, Gaps, Position};

use super::{INK, Piece, Shapes};
use crate::localize::tr;
use crate::menubar::mpris::Playing;
use crate::menubar::now_playing::{Playback, artwork, panel_size, status_symbol};
use crate::notifications::view::{blur_beneath, veil};

#[derive(PartialEq)]
pub(super) struct NowPlaying {
    pub(super) live: Live<Playing>,
}

impl Component for NowPlaying {
    fn render(&self) -> impl IntoElement {
        let shapes = use_consume::<Shapes>();
        let mut open = use_state(|| false);
        let Feed::Ready(playing) = self.live.feed.read().clone() else {
            shapes.place(Piece::Pill, None);
            shapes.place(Piece::Panel, None);
            return rect().into_element();
        };
        let symbol = status_symbol(&playing);
        let ink = match playing.playing {
            true => INK,
            false => LOCK_BUTTON_INK,
        };
        let shown = *open.read();
        if !shown {
            shapes.place(Piece::Panel, None);
        }
        let pill = rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("now-playing"))
            .height(Size::px(LOCK_PILL_HEIGHT))
            .padding(Gaps::new(
                0.0,
                LOCK_PILL_HEIGHT / 2.0,
                0.0,
                LOCK_PILL_PADDING,
            ))
            .corner_radius(LOCK_PILL_HEIGHT / 2.0)
            .background(color(LOCK_PILL_VEIL))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .spacing(LOCK_STATUS_GAP)
            .on_sized(shapes.measure(Piece::Pill, LOCK_PILL_HEIGHT / 2.0))
            .on_press(move |_| {
                let opened = !*open.peek();
                open.set(opened);
            })
            .child(artwork(
                &playing,
                LOCK_PILL_ARTWORK,
                LOCK_PILL_ARTWORK_RADIUS,
            ))
            .child(Image::system(symbol).size(LOCK_PILL_ARTWORK).color(ink));
        let (width, height) = panel_size();
        rect()
            .cross_align(Alignment::End)
            .spacing(LOCK_PANEL_GAP)
            .child(pill)
            .maybe_child(shown.then(|| {
                rect()
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .layer(Layer::Overlay)
                    .child(
                        rect()
                            .position(Position::new_absolute().left(0.0).top(0.0))
                            .expanded()
                            .child(Canvas::new(
                                0,
                                blur_beneath(LOCK_PANEL_RADIUS, LOCK_PANEL_BLUR),
                            )),
                    )
                    .child(
                        rect()
                            .expanded()
                            .layer(1)
                            .corner_radius(continuous_corner(LOCK_PANEL_RADIUS))
                            .background(color(veil()))
                            .on_sized(shapes.measure(Piece::Panel, LOCK_PANEL_RADIUS))
                            .child(Playback { live: self.live }),
                    )
            }))
            .into_element()
    }
}
