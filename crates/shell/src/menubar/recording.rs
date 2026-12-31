use std::pin::pin;
use std::time::Duration;

use bk::extension::connection;
use bk::platform::PopupHandle;
use bk::style::text;
use bk::styles::{ShapeStyle, SystemColor};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use ctdesign::HEADLINE;
use design::{
    ACTIVITY_ICON, ACTIVITY_PADDING_Y, MENUBAR_CAPSULE_CONTENT, MENUBAR_CAPSULE_COUNT_GAP,
    MENUBAR_CAPSULE_INK,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use futures_util::future::{Either, select};
use services::bus::{Feed, Live, get};
use torin::prelude::{Area, Gaps};

use super::activity::{button, panel_size, row};
use super::printing::tinted;
use crate::localize::tr;
use crate::shared::base::bus::{Named, properties};
use crate::shared::orders::{RECORDER, Recorded, SCREENSHOT};
use crate::shared::player::now_playing::clock;
use crate::shared::status::capsule;
use crate::shared::status::item::{label_width, use_fitted};

const RECORD: &[u8] = include_bytes!("../control_center/symbols/cc-record.svg");

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Recording {
    id: u32,
    recorded: Duration,
    paused: bool,
}

impl Recording {
    fn told((id, recorded, paused): Recorded) -> Recording {
        Recording {
            id,
            recorded: Duration::from_millis(recorded),
            paused,
        }
    }

    fn time(&self) -> String {
        clock(self.recorded, "")
    }

    fn state(&self, side: f32) -> Image {
        let mark = match self.paused {
            true => Image::system(Symbol::Pause),
            false => Image::data(RECORD).rendering_mode(TemplateRenderingMode::Template),
        };
        let tint = match self.paused {
            true => ShapeStyle::Color(MENUBAR_CAPSULE_INK),
            false => ShapeStyle::System(SystemColor::Red),
        };
        tinted(mark, side, tint)
    }
}

pub(super) fn watch(sender: UnboundedSender<Feed<Vec<Recording>>>) {
    async_io::block_on(async {
        if let Err(error) = follow(&sender).await {
            eprintln!("the recordings are not followed: {error}");
            let _ = sender.unbounded_send(Feed::Missing);
        }
    });
}

async fn follow(sender: &UnboundedSender<Feed<Vec<Recording>>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let mut toolbar = Named::follow(&bus, SCREENSHOT.path, SCREENSHOT.name).await?;
    loop {
        let mut changed = pin!(toolbar.changed());
        loop {
            let read =
                properties(&bus, SCREENSHOT.name, SCREENSHOT.path, SCREENSHOT.interface).await;
            let told = read.and_then(|read| get::<Vec<Recorded>>(&read, "Recordings"));
            let recordings: Vec<_> = told
                .unwrap_or_default()
                .into_iter()
                .map(Recording::told)
                .collect();
            let next_second = recordings
                .iter()
                .filter(|recording| !recording.paused)
                .map(|recording| 1000 - recording.recorded.subsec_millis())
                .min();
            if sender.unbounded_send(Feed::Ready(recordings)).is_err() {
                return Ok(());
            }
            let tick = match next_second {
                Some(left) => async_io::Timer::after(Duration::from_millis(left.into())),
                None => async_io::Timer::never(),
            };
            match select(changed.as_mut(), tick).await {
                Either::Left((None, _)) => return Ok(()),
                Either::Left(_) => break,
                Either::Right(_) => {}
            }
        }
    }
}

pub(super) fn others(capturing: &[String], recordings: usize) -> Vec<String> {
    let mut ours = 0;
    let mut others = capturing.to_vec();
    others.retain(|program| {
        let own = program == RECORDER && ours < recordings;
        ours += usize::from(own);
        !own
    });
    others
}

pub(super) fn compact(recordings: &[Recording]) -> Option<(f32, Rect)> {
    let recording = recordings.first()?;
    let time = recording.time();
    let widest = time.replace(|digit: char| digit.is_ascii_digit(), "0");
    let width =
        MENUBAR_CAPSULE_CONTENT + MENUBAR_CAPSULE_COUNT_GAP + label_width(&widest, HEADLINE);
    let content = rect()
        .spacing(MENUBAR_CAPSULE_COUNT_GAP)
        .child(recording.state(MENUBAR_CAPSULE_CONTENT))
        .child(text(time, HEADLINE, MENUBAR_CAPSULE_INK));
    Some((width, content))
}

fn ask(asked: impl FnOnce() -> zbus::Result<()> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(error) = asked() {
            eprintln!("the recording goes on as it was: {error}");
        }
    });
}

pub(super) struct Recordings {
    pub(super) area: Area,
    pub(super) live: Live<Vec<Recording>>,
}

impl App for Recordings {
    fn render(&self) -> impl IntoElement {
        let live = self.live;
        let recordings = match &*live.feed.read() {
            Feed::Ready(recordings) => recordings.clone(),
            _ => Vec::new(),
        };
        let size = panel_size(recordings.len());
        use_fitted(self.area, size);
        let panel = capsule::panel(size);
        use_side_effect(move || {
            if matches!(&*live.feed.read(), Feed::Ready(recordings) if recordings.is_empty()) {
                PopupHandle::get().close();
            }
        });
        let rows = recordings
            .into_iter()
            .enumerate()
            .map(|(index, recording)| {
                let Recording { id, paused, .. } = recording;
                let (symbol, label, line) = match paused {
                    true => (
                        Symbol::Play,
                        tr!("resume-recording"),
                        tr!("recording-paused", time = recording.time()),
                    ),
                    false => (Symbol::Pause, tr!("pause-recording"), recording.time()),
                };
                let icon = recording.state(ACTIVITY_ICON).into_element();
                let pause = button(symbol, label, move || {
                    ask(move || SCREENSHOT.call("PauseRecording", &(id, !paused)).map(drop))
                });
                let stop = button(Symbol::StopFill, tr!("stop-recording"), move || {
                    ask(move || SCREENSHOT.call("StopRecording", &(id,)).map(drop))
                });
                row(
                    index,
                    Some(icon),
                    tr!("cc-screen-recording").to_owned(),
                    line,
                )
                .child(pause)
                .child(stop)
                .into_element()
            });
        panel
            .padding(Gaps::new_symmetric(ACTIVITY_PADDING_Y, 0.0))
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_with_its_own_capsule_leaves_the_replay_and_the_other_programs_in_the_stop_item()
    {
        let capturing = [RECORDER, "obs", RECORDER].map(str::to_owned);
        assert_eq!(others(&capturing, 0), capturing);
        assert_eq!(others(&capturing, 1), ["obs", RECORDER]);
        assert_eq!(others(&capturing[..1], 1), [""; 0]);
    }
}
