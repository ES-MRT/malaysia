use bk::canvas::Canvas;
use bk::extension::Runtime;
use bk::prelude::*;
use bk::style::continuous_corner;
use config::Wallpaper;
use ctdesign::MENUBAR_HEIGHT;
use design::{
    LOCK_PANEL_BLUR, LOCK_PANEL_GAP, LOCK_PANEL_RADIUS, LOCK_PILL_ARTWORK,
    LOCK_PILL_ARTWORK_RADIUS, LOCK_PILL_HEIGHT, LOCK_PILL_PADDING, LOCK_PILL_VEIL, LOCK_STATUS_GAP,
    LOCK_STATUS_TOP, MENUBAR_INSET_X,
};
use services::bus::{Feed, Live};
use torin::prelude::{Direction, Gaps, Position};
use wayland_client::protocol::wl_keyboard::{self, WlKeyboard};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, QueueHandle};

use super::{INK, Piece, Shapes};
use crate::localize::tr;
use crate::shared::feeds::mpris::Playing;
use crate::shared::look::ink::{ink_over_wallpaper, use_bar_luma};
use crate::shared::look::veil::{blur_beneath, veil};
use crate::shared::player::now_playing::{Playback, artwork, panel_size};
use crate::shared::player::waveform::Waveform;
use crate::shared::status::greeting::Minimal;

thread_local! {
    static INPUT_SOURCE: State<usize> = State::create_global(0);
}

struct Typing;

pub(super) fn follow_input_source(seat: &WlSeat, qh: &QueueHandle<Runtime>) {
    seat.get_keyboard(qh, Typing);
}

impl Dispatch<WlKeyboard, Typing> for Runtime {
    fn event(
        _: &mut Self,
        _: &WlKeyboard,
        event: wl_keyboard::Event,
        _: &Typing,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_keyboard::Event::Modifiers { group, .. } = event {
            let mut source = INPUT_SOURCE.with(|source| *source);
            source.set_if_modified(group as usize);
        }
    }
}

#[derive(PartialEq)]
pub(super) struct StatusBar {
    pub(super) playing: Option<Live<Playing>>,
    pub(super) over_song: bool,
}

impl Component for StatusBar {
    fn render(&self) -> impl IntoElement {
        let opened = use_state(|| None);
        let bar_luma = use_bar_luma();
        let own_wallpaper = use_hook(Wallpaper::has_own_on_lock);
        let luma = (*bar_luma.read()).filter(|_| !self.over_song && !own_wallpaper);
        let (ink, pill) = ink_over_wallpaper(luma).unwrap_or((INK, Rgba::TRANSPARENT));
        rect()
            .position(Position::new_absolute().right(MENUBAR_INSET_X).top(0.0))
            .direction(Direction::Horizontal)
            .spacing(LOCK_STATUS_GAP)
            .maybe_child(self.playing.map(|live| {
                rect()
                    .padding(Gaps::new(LOCK_STATUS_TOP, 0.0, 0.0, 0.0))
                    .child(NowPlaying { live })
            }))
            .child(
                rect()
                    .a11y_role(AccessibilityRole::MenuBar)
                    .height(Size::px(MENUBAR_HEIGHT as f32))
                    .child(Minimal {
                        opened,
                        ink,
                        pill,
                        input_source: *INPUT_SOURCE.with(|source| *source).read(),
                    }),
            )
    }
}

#[derive(PartialEq)]
struct NowPlaying {
    live: Live<Playing>,
}

impl Component for NowPlaying {
    fn render(&self) -> impl IntoElement {
        let shapes = use_consume::<Shapes>();
        let mut open = use_state(|| false);
        use_drop({
            let shapes = shapes.clone();
            move || {
                shapes.place(Piece::Pill, None);
                shapes.place(Piece::Panel, None);
            }
        });
        let Feed::Ready(playing) = self.live.feed.read().clone() else {
            shapes.place(Piece::Pill, None);
            shapes.place(Piece::Panel, None);
            return rect().into_element();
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
            .child(Waveform {
                playing: playing.playing,
                artwork: playing.artwork.clone(),
                ink: INK,
            });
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
