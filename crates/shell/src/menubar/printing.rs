use std::sync::OnceLock;
use std::thread::{self, Thread};
use std::time::Duration;

use bk::platform::PopupHandle;
use bk::progress::ProgressRing;
use bk::styles::{ImageStyle, ProgressRingStyle, ShapeStyle, StateValue, SystemColor};
use bk::symbol::{Image, Symbol};
use design::{
    ACTIVITY_BUTTON, ACTIVITY_BUTTON_FILL, ACTIVITY_ICON, ACTIVITY_PADDING_Y,
    MENUBAR_CAPSULE_CONTENT, MENUBAR_CAPSULE_GAP, MENUBAR_CAPSULE_INK,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use services::bus::{Feed, Live};
use services::cups::{self, Job, JobState, Jobs, Printer, PrinterState};
use torin::prelude::{Area, Gaps, Position};

use super::activity::{button, panel_size, row};
use crate::localize::tr;
use crate::shared::base::apps::open_shell;
use crate::shared::base::printers::{job_state, printer_state};
use crate::shared::orders::PRINT_CENTER;
use crate::shared::status::capsule::{self, palette};
use crate::shared::status::item::use_fitted;

const WHILE_PRINTING: Duration = Duration::from_secs(2);
const ENDED_FOR: Duration = Duration::from_secs(5);
const AT_REST: Duration = Duration::from_secs(10);

static WATCHING: OnceLock<Thread> = OnceLock::new();

#[derive(Clone, Default, PartialEq)]
pub(super) struct Printing {
    printers: Vec<Printer>,
    pub(super) jobs: Vec<Job>,
}

fn ended(job: &Job) -> bool {
    matches!(job.state, JobState::Completed | JobState::Failed)
}

fn read(before: &[Job]) -> std::io::Result<Printing> {
    let mut jobs = cups::jobs(None, Jobs::Waiting)?;
    if jobs.is_empty() && !before.iter().all(ended) {
        jobs = cups::jobs(None, Jobs::Finished)?;
        jobs.retain(|job| ended(job) && before.iter().any(|earlier| earlier.id == job.id));
    }
    let mut printers = match jobs.is_empty() {
        true => Vec::new(),
        false => cups::printers()?,
    };
    printers.retain(|printer| jobs.iter().any(|job| job.queue == printer.queue));
    Ok(Printing { printers, jobs })
}

pub(super) fn watch(sender: UnboundedSender<Feed<Printing>>) {
    let _ = WATCHING.set(thread::current());
    let mut before = Vec::new();
    loop {
        let printing = read(&before).unwrap_or_default();
        before.clone_from(&printing.jobs);
        let wait = match printing.jobs.first() {
            None => AT_REST,
            Some(job) if ended(job) => ENDED_FOR,
            Some(_) => WHILE_PRINTING,
        };
        if sender.unbounded_send(Feed::Ready(printing)).is_err() {
            return;
        }
        thread::park_timeout(wait);
    }
}

pub(crate) fn look_again() {
    if let Some(watching) = WATCHING.get() {
        watching.unpark();
    }
}

fn cancel(job: i32) {
    thread::spawn(move || {
        if let Err(error) = cups::cancel(job) {
            eprintln!("the print job was not canceled: {error}");
        }
        look_again();
    });
}

impl Printing {
    fn printer(&self, job: &Job) -> Option<&Printer> {
        self.printers
            .iter()
            .find(|printer| printer.queue == job.queue)
    }

    fn troubled(&self, job: &Job) -> bool {
        job.state == JobState::Failed
            || self
                .printer(job)
                .is_some_and(|printer| printer.trouble.is_some())
    }

    fn paused(&self, job: &Job) -> bool {
        job.state == JobState::Held
            || self
                .printer(job)
                .is_some_and(|printer| printer.state == PrinterState::Paused)
    }

    fn foremost(&self) -> Option<&Job> {
        self.jobs
            .iter()
            .find(|job| self.troubled(job))
            .or_else(|| self.jobs.iter().find(|job| job.state == JobState::Printing))
            .or(self.jobs.first())
    }

    fn line(&self, job: &Job) -> String {
        let Some(printer) = self.printer(job) else {
            return job_state(job);
        };
        let state = match printer.trouble.is_some() || printer.state == PrinterState::Paused {
            true if !ended(job) => printer_state(printer).to_owned(),
            _ => job_state(job),
        };
        format!("{} — {state}", printer.name)
    }
}

fn ring(job: &Job, troubled: bool, size: f32) -> ProgressRing {
    let printed = job.printed as f32 / job.pages.unwrap_or(1).max(1) as f32;
    ProgressRing::new(tr!("printer-printing"), printed).style(move |style| ProgressRingStyle {
        size,
        stroke: style.stroke * size / style.size,
        track: StateValue::new(ShapeStyle::Color(ACTIVITY_BUTTON_FILL)),
        fill: match troubled {
            true => StateValue::new(ShapeStyle::System(SystemColor::Yellow)),
            false => style.fill.clone(),
        },
        ..style
    })
}

pub(super) fn tinted(image: Image, side: f32, tint: ShapeStyle) -> Image {
    image.size(side).style(move |style| ImageStyle {
        foreground: StateValue::new(tint.clone()),
        ..style
    })
}

fn mark(symbol: Symbol, tint: ShapeStyle) -> Element {
    tinted(Image::system(symbol), MENUBAR_CAPSULE_CONTENT, tint).into_element()
}

pub(super) const COMPACT_WIDTH: f32 = 2.0 * MENUBAR_CAPSULE_CONTENT + MENUBAR_CAPSULE_GAP;

pub(super) fn compact(printing: &Printing) -> Option<(&'static str, Rect)> {
    let job = printing.foremost()?;
    let ink = ShapeStyle::Color(MENUBAR_CAPSULE_INK);
    let (alt, state) = if printing.troubled(job) {
        let yellow = ShapeStyle::System(SystemColor::Yellow);
        (
            tr!("print-attention"),
            mark(Symbol::ExclamationMarkCircleFill, yellow),
        )
    } else if printing.paused(job) {
        (
            tr!("printer-paused"),
            mark(Symbol::PauseCircle, ink.clone()),
        )
    } else if job.state == JobState::Completed {
        let green = ShapeStyle::System(SystemColor::Green);
        (
            tr!("print-job-completed"),
            mark(Symbol::CheckmarkCircle, green),
        )
    } else {
        (
            tr!("printer-printing"),
            ring(job, false, MENUBAR_CAPSULE_CONTENT).into_element(),
        )
    };
    let content = rect()
        .spacing(MENUBAR_CAPSULE_GAP)
        .child(mark(Symbol::Printer, ink))
        .child(state);
    Some((alt, content))
}

pub(super) struct Printouts {
    pub(super) area: Area,
    pub(super) live: Live<Printing>,
}

impl App for Printouts {
    fn render(&self) -> impl IntoElement {
        let live = self.live;
        let printing = match &*live.feed.read() {
            Feed::Ready(printing) => printing.clone(),
            _ => Printing::default(),
        };
        let size = panel_size(printing.jobs.len());
        use_fitted(self.area, size);
        let panel = capsule::panel(size);
        use_side_effect(move || {
            if matches!(&*live.feed.read(), Feed::Ready(printing) if printing.jobs.is_empty()) {
                PopupHandle::get().close();
            }
        });
        let rows = printing.jobs.iter().enumerate().map(|(index, job)| {
            let (id, queue) = (job.id, job.queue.clone());
            let icon = Image::system(Symbol::Document)
                .size(ACTIVITY_ICON)
                .color(palette().fg)
                .into_element();
            let stop = (!ended(job)).then(|| {
                let label = tr!("print-remove-job", name = job.name.clone());
                button(Symbol::XMark, label, move || cancel(id)).child(
                    rect()
                        .position(Position::new_absolute().top(0.0).left(0.0))
                        .child(ring(job, printing.troubled(job), ACTIVITY_BUTTON)),
                )
            });
            row(index, Some(icon), job.name.clone(), printing.line(job))
                .maybe_child(stop)
                .on_press(move |_| {
                    open_shell(&[PRINT_CENTER, &queue]);
                    PopupHandle::get().close();
                })
                .into_element()
        });
        panel
            .padding(Gaps::new_symmetric(ACTIVITY_PADDING_Y, 0.0))
            .children(rows)
    }
}
