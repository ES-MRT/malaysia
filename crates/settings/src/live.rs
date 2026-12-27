use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bk::prelude::*;
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;

const PIXELS_PER_POINT: f32 = 2.0;
const FRAME: Duration = Duration::from_millis(33);
const LONGEST_STEP: Duration = Duration::from_millis(50);

pub trait Stage: Clone + PartialEq + Send + 'static {
    type Drawing;

    fn open(&self) -> Option<Self::Drawing>;
    fn follow(&self, drawing: &mut Self::Drawing);
    fn picture(drawing: &mut Self::Drawing, delta: f32) -> Option<Vec<u8>>;
    fn moving(&self) -> bool;
    fn size(&self) -> (f32, f32);
    fn key(&self) -> DiffKey;

    fn pixels(&self) -> (u32, u32) {
        let (width, height) = self.size();
        (
            (width * PIXELS_PER_POINT) as u32,
            (height * PIXELS_PER_POINT) as u32,
        )
    }
}

#[derive(Clone, PartialEq)]
pub struct Live<S>(pub S);

impl<S: Stage> Component for Live<S> {
    fn render_key(&self) -> DiffKey {
        self.0.key()
    }

    fn render(&self) -> impl IntoElement {
        let mut shown = use_state(|| None::<Bytes>);
        let mut asked = use_state(|| self.0.clone());
        let asking = use_hook(|| {
            let mut stage = self.0.clone();
            let (asking, asks) = channel::<S>();
            let (sender, mut pictures) = unbounded();
            std::thread::spawn(move || {
                let Some(mut drawing) = stage.open() else {
                    return;
                };
                let mut drawn = Instant::now();
                let mut delta = Duration::ZERO;
                while let Some(picture) = S::picture(&mut drawing, delta.as_secs_f32()) {
                    if sender.unbounded_send(Bytes::from(picture)).is_err() {
                        return;
                    }
                    let asked = match stage.moving() {
                        true => asks.recv_timeout(FRAME.saturating_sub(drawn.elapsed())),
                        false => asks.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    let asked = match asked {
                        Err(RecvTimeoutError::Disconnected) => return,
                        asked => asked.ok(),
                    };
                    if let Some(newest) = asks.try_iter().last().or(asked) {
                        newest.follow(&mut drawing);
                        stage = newest;
                    }
                    delta = match stage.moving() {
                        true => drawn.elapsed().min(LONGEST_STEP),
                        false => Duration::ZERO,
                    };
                    drawn = Instant::now();
                }
            });
            spawn(async move {
                while let Some(picture) = pictures.next().await {
                    shown.set(Some(picture));
                }
            });
            asking
        });
        if *asked.peek() != self.0 {
            asked.set(self.0.clone());
            let _ = asking.send(self.0.clone());
        }
        let ((width, height), (across, down)) = (self.0.size(), self.0.pixels());
        let picture = shown.read().clone();
        rect().maybe_child(
            picture.map(|picture| Image::rgba(across, down, picture).frame(width, height)),
        )
    }
}
