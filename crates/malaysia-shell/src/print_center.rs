use std::time::Duration;

use bk::app::Launch;
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::style::text;
use bk::theme::color;
use bk::views::feedback::Alert;
use bk::views::table::Table;
use ctdesign::CALLOUT;
use cursetools::bus::{Feed, run_in_background};
use cursetools::cups::{self, Job, JobState, Jobs, Printer, PrinterState};
use cursetools::poll::use_polled;
use malaysia_design::{
    PRINT_CENTER_DOCUMENT, PRINT_CENTER_HEIGHT, PRINT_CENTER_MIN_HEIGHT, PRINT_CENTER_MIN_WIDTH,
    PRINT_CENTER_STATUS, PRINT_CENTER_WIDTH,
};
use torin::prelude::{Content, Gaps, Position};

use crate::localize::tr;
use crate::printers::{job_state, printer_state};

const APP_ID: &str = "org.malaysia.PrintCenter";
const LOOK_AGAIN: Duration = Duration::from_secs(1);
const WAITING: usize = 0;

type Queues = (Vec<Printer>, Vec<Job>, Vec<Job>);

pub fn run(queue: Option<String>) -> Result<(), RunError> {
    if let Ok(Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    Application::new(APP_ID)
        .name(tr!("print-center"))
        .window(tr!("print-center"), move || Center {
            queue: queue.clone(),
        })
        .options(|window| {
            window
                .size((PRINT_CENTER_WIDTH, PRINT_CENTER_HEIGHT))
                .min_size(Some((PRINT_CENTER_MIN_WIDTH, PRINT_CENTER_MIN_HEIGHT)))
                .window_style(WindowStyle::HiddenTitleBar)
        })
        .run()
}

fn read() -> std::io::Result<Queues> {
    Ok((
        cups::printers()?,
        cups::jobs(None, Jobs::Waiting)?,
        cups::jobs(None, Jobs::Finished)?,
    ))
}

#[derive(PartialEq)]
struct Center {
    queue: Option<String>,
}

fn tell(
    mut failed: State<String>,
    mut alerting: State<bool>,
    job: impl FnOnce() -> std::io::Result<()> + Send + 'static,
) {
    run_in_background(job, move |done| {
        if let Err(error) = done {
            failed.set(error.to_string());
            alerting.set(true);
        }
    });
}

fn action(
    symbol: Symbol,
    label: &'static str,
    enabled: bool,
    act: impl Fn() + 'static,
) -> ToolbarItem {
    let button = IconButton::new(symbol, label)
        .disabled(!enabled)
        .on_press(move |_| act());
    ToolbarItem::new(ToolbarItemPlacement::PrimaryAction, button).help(label)
}

impl Component for Center {
    fn render(&self) -> impl IntoElement {
        let told = use_polled(
            LOOK_AGAIN,
            || Feed::Loading,
            || read().map_or(Feed::Missing, Feed::Ready),
        );
        let failed = use_state(String::new);
        let alerting = use_state(|| false);
        let mut asked = use_state(|| self.queue.clone());
        let mut printer_at = use_state(|| 0);
        let which = use_state(|| WAITING);
        let mut selected = use_state(Vec::<usize>::new);
        let mut chosen = use_state(|| None::<i32>);

        let missing = matches!(&*told.read(), Feed::Missing);
        let (printers, waiting, finished) = match &*told.read() {
            Feed::Ready(told) => told.clone(),
            _ => Queues::default(),
        };
        let wanted = asked.peek().clone();
        if let Some(queue) = wanted
            && let Some(at) = printers.iter().position(|printer| printer.queue == queue)
        {
            printer_at.set(at + 1);
            asked.set(None);
        }
        let printer = printer_at
            .read()
            .checked_sub(1)
            .and_then(|at| printers.get(at))
            .or(printers.first().filter(|_| printers.len() == 1))
            .cloned();
        let shown = match *which.read() {
            WAITING => waiting,
            _ => finished,
        };
        let jobs: Vec<Job> = shown
            .into_iter()
            .filter(|job| {
                printer
                    .as_ref()
                    .is_none_or(|printer| printer.queue == job.queue)
            })
            .collect();

        let ids: Vec<i32> = jobs.iter().map(|job| job.id).collect();
        let row = chosen
            .read()
            .and_then(|id| ids.iter().position(|each| *each == id));
        let mut drawn = use_state(Vec::<i32>::new);
        if *drawn.peek() != ids {
            drawn.set(ids);
            selected.set_if_modified(row.into_iter().collect());
        }
        use_side_effect(move || {
            let row = selected.read().first().copied();
            chosen.set_if_modified(row.and_then(|row| drawn.peek().get(row).copied()));
        });
        let job = row.map(|row| jobs[row].clone());

        let paused = printer
            .as_ref()
            .is_some_and(|printer| printer.state == PrinterState::Paused);
        let queue = printer.as_ref().map(|printer| printer.queue.clone());
        let pause = match paused {
            true => action(Symbol::Play, tr!("print-resume-printer"), true, {
                let queue = queue.clone();
                move || {
                    if let Some(queue) = queue.clone() {
                        tell(failed, alerting, move || cups::pause(&queue, false));
                    }
                }
            }),
            false => action(
                Symbol::Pause,
                tr!("print-pause-printer"),
                queue.is_some(),
                move || {
                    if let Some(queue) = queue.clone() {
                        tell(failed, alerting, move || cups::pause(&queue, true));
                    }
                },
            ),
        };
        let id = job.as_ref().map(|job| job.id);
        let held = job.as_ref().is_some_and(|job| job.state == JobState::Held);
        let holds = job
            .as_ref()
            .is_some_and(|job| matches!(job.state, JobState::Waiting | JobState::Held));
        let removes = holds
            || job
                .as_ref()
                .is_some_and(|job| matches!(job.state, JobState::Printing | JobState::Stopped));
        let hold = action(
            match held {
                true => Symbol::PlayCircle,
                false => Symbol::PauseCircle,
            },
            match held {
                true => tr!("print-resume-job"),
                false => tr!("print-hold-job"),
            },
            holds,
            move || {
                if let Some(id) = id {
                    tell(failed, alerting, move || match held {
                        true => cups::release(id),
                        false => cups::hold(id),
                    });
                }
            },
        );
        let remove = move || {
            if let Some(id) = id.filter(|_| removes) {
                tell(failed, alerting, move || cups::cancel(id));
            }
        };
        let bar = Titlebar::new()
            .title(tr!("print-center"))
            .toolbar(pause)
            .toolbar(ToolbarSpacer::fixed())
            .toolbar(hold)
            .toolbar(action(
                Symbol::Trash,
                tr!("print-remove-job"),
                removes,
                remove,
            ));

        let popup = printers.iter().fold(
            PopUpButton::new(tr!("print-printer"), printer_at).item(tr!("print-all-printers")),
            |popup, printer| popup.item(printer.name.clone()),
        );
        let states = SegmentedControl::new(tr!("print-jobs"), which)
            .segment(tr!("print-jobs-waiting"))
            .segment(tr!("print-jobs-completed"));
        let palette = Palette::current();
        let status = match (missing, &printer) {
            (true, _) => tr!("print-unavailable"),
            (_, Some(printer)) => printer_state(printer),
            _ => "",
        };
        let empty = jobs.is_empty().then(|| {
            let label = match *which.read() {
                WAITING => tr!("print-no-jobs"),
                _ => tr!("print-no-finished"),
            };
            rect()
                .position(Position::new_absolute().top(0.0).left(0.0))
                .expanded()
                .center()
                .interactive(false)
                .child(text(label, BODY, palette.secondary_label))
        });
        let table = Table::new(
            tr!("print-jobs"),
            [
                tr!("print-column-document"),
                tr!("print-column-status"),
                tr!("print-column-printer"),
                tr!("print-column-owner"),
                tr!("print-column-size"),
            ],
        )
        .rows(
            jobs.iter()
                .map(|job| {
                    let printer = printers.iter().find(|printer| printer.queue == job.queue);
                    vec![
                        job.name.clone(),
                        job_state(job),
                        printer.map_or_else(|| job.queue.clone(), |printer| printer.name.clone()),
                        job.user.clone(),
                        tr!("print-kilobytes", size = job.kilobytes),
                    ]
                })
                .collect(),
        )
        .icons(|_| Image::system(Symbol::Document))
        .column_width(0, PRINT_CENTER_DOCUMENT)
        .column_width(1, PRINT_CENTER_STATUS)
        .selection(selected);
        VStack::new()
            .expanded()
            .content(Content::flex())
            .background(color(palette.window_background))
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                let command = event.modifiers.intersects(Modifiers::META);
                match &event.key {
                    Key::Named(NamedKey::Backspace | NamedKey::Delete) => remove(),
                    Key::Character(letter) if command && letter.eq_ignore_ascii_case("w") => {
                        WindowControls::get().close()
                    }
                    _ => {}
                }
            })
            .child(bar)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(SPACE_2)
                    .padding(Gaps::new_symmetric(SPACE_2, SPACE_3))
                    .child(popup)
                    .child(rect().width(Size::flex(1.0)).child(text(
                        status,
                        CALLOUT,
                        palette.secondary_label,
                    )))
                    .child(states),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(table)
                    .maybe_child(empty),
            )
            .alert(alerting, move || {
                Alert::new(tr!("print-center-failed"), failed.read().clone()).single_button()
            })
    }
}
