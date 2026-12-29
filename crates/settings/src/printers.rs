use std::io;
use std::time::Duration;

use bk::app::use_watched;
use bk::indicator::CapacityIndicator;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use config::{JobRows, Printing, domain_path};
use ctdesign::SETTINGS;
use design::PRINT_CENTER_ICON;
use people::spinner;
use services::bus::{Feed, run_in_background};
use services::cups::{self, Jobs, Nearby, Printer, PrinterState, Printers};
use services::poll::use_polled;
use services::printer_pictures::picture;

use crate::controls::{
    GRAY, StoredChoice, StoredSwitch, ask_shell, busy_header, done_sheet, embedded, pane_form,
    symbol, unavailable, use_synced,
};
use crate::localize::tr;

const LOOK_AGAIN: Duration = Duration::from_secs(3);
const PAPERS: [&str; 8] = [
    "na_letter_8.5x11in",
    "na_legal_8.5x14in",
    "na_ledger_11x17in",
    "iso_a3_297x420mm",
    "iso_a4_210x297mm",
    "iso_a5_148x210mm",
    "iso_a6_105x148mm",
    "jis_b5_182x257mm",
];

pub fn pane() -> Pane {
    Pane::new(
        "printers",
        tr!("printers"),
        Symbol::Printer,
        GRAY,
        pane_form(PrinterList),
    )
    .topic(tr!("default-printer"))
    .topic(tr!("default-paper-size"))
    .topic(tr!("add-printer"))
    .topic(tr!("print-center"))
}

fn paper_name(paper: &str) -> String {
    match paper {
        "na_letter_8.5x11in" => tr!("paper-letter").to_owned(),
        "na_legal_8.5x14in" => tr!("paper-legal").to_owned(),
        "na_ledger_11x17in" => tr!("paper-tabloid").to_owned(),
        paper => cups::paper(paper).map_or_else(|| paper.to_owned(), |paper| paper.name),
    }
}

fn state_name(state: PrinterState) -> &'static str {
    match state {
        PrinterState::Idle => tr!("printer-idle"),
        PrinterState::Printing => tr!("printer-printing"),
        PrinterState::Paused => tr!("printer-paused"),
    }
}

fn in_background(action: &'static str, job: impl FnOnce() -> io::Result<()> + Send + 'static) {
    std::thread::spawn(move || {
        if let Err(error) = job() {
            eprintln!("{action}: {error}");
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
struct Failure {
    reason: State<String>,
    shown: State<bool>,
}

impl Failure {
    fn watch(
        mut self,
        job: impl FnOnce() -> io::Result<()> + Send + 'static,
        done: impl FnOnce() + 'static,
    ) {
        run_in_background(job, move |result| {
            done();
            if let Err(error) = result {
                self.reason.set(error.to_string());
                self.shown.set(true);
            }
        });
    }
}

#[derive(PartialEq)]
struct Picker {
    label: &'static str,
    items: Vec<(String, String)>,
    chosen: Option<usize>,
    choose: Callback<String, ()>,
}

impl Component for Picker {
    fn render(&self) -> impl IntoElement {
        let (items, choose) = (self.items.clone(), self.choose.clone());
        let selection = use_synced(self.chosen.unwrap_or(items.len()), move |chosen: usize| {
            if let Some((id, _)) = items.get(chosen).cloned() {
                choose.call(id);
            }
            Ok(())
        });
        let popup = self.items.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, name)| popup.item(name.clone()),
        );
        match self.chosen {
            Some(_) => popup,
            None => popup.disabled_item(tr!("none")),
        }
    }
}

fn print_center(kept: &Printing) -> Section {
    let switches = [
        (
            Printing::SHOW_SIDEBAR,
            tr!("print-center-sidebar"),
            kept.show_sidebar,
        ),
        (
            Printing::SHOW_PRINTER_ICONS,
            tr!("print-center-icons"),
            kept.show_printer_icons,
        ),
        (
            Printing::SHOW_EVERYONES_JOBS,
            tr!("print-center-everyone"),
            kept.show_everyones_jobs,
        ),
        (
            Printing::SHOW_COMPLETED_JOBS,
            tr!("print-center-completed"),
            kept.show_completed_jobs,
        ),
    ];
    switches
        .into_iter()
        .fold(
            Section::titled(tr!("print-center")),
            |section, (key, label, on)| {
                section.row(Row::new(label).control(StoredSwitch {
                    domain: Printing::DOMAIN,
                    key,
                    label,
                    on,
                }))
            },
        )
        .row(Row::new(tr!("print-center-rows")).control(StoredChoice {
            domain: Printing::DOMAIN,
            key: Printing::JOB_ROWS,
            label: tr!("print-center-rows"),
            choices: vec![
                ("large", tr!("print-center-rows-large")),
                ("compact", tr!("print-center-rows-compact")),
            ],
            chosen: usize::from(kept.job_rows == JobRows::Compact),
        }))
}

#[derive(PartialEq)]
struct PrinterList;

impl Component for PrinterList {
    fn render(&self) -> impl IntoElement {
        let printers = use_polled(LOOK_AGAIN, || Feed::Loading, cups::read);
        let kept = use_watched(|| vec![domain_path(Printing::DOMAIN)], Printing::load);
        let failure = Failure {
            reason: use_hook(|| State::create_global(String::new())),
            shown: use_hook(|| State::create_global(false)),
        };
        let mut removing = use_state(|| None::<String>);
        use_side_effect(move || {
            let Some(queue) = removing.read().clone() else {
                return;
            };
            failure.watch(move || cups::remove(&queue), || {});
        });
        let mut shown = use_state(|| None::<String>);
        let mut showing = use_state(|| false);
        let mut adding = use_state(|| false);
        let confirming = use_state(|| false);
        let Printers {
            installed,
            default,
            papers,
            paper,
            ..
        } = match printers.read().clone() {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("printers-unavailable")).into_element(),
            Feed::Ready(printers) => printers,
        };
        let is_default = |printer: &Printer| Some(&printer.queue) == default.as_ref();
        let mut form = embedded(Form::new());
        if !installed.is_empty() {
            let mut defaults = Section::new().row(
                Row::new(tr!("default-printer")).control(Picker {
                    label: tr!("default-printer"),
                    items: installed
                        .iter()
                        .map(|printer| (printer.queue.clone(), printer.name.clone()))
                        .collect(),
                    chosen: installed.iter().position(is_default),
                    choose: Callback::new(|queue: String| {
                        in_background("default printer", move || cups::choose_default(&queue))
                    }),
                }),
            );
            let offered: Vec<&str> = PAPERS
                .into_iter()
                .filter(|size| papers.iter().any(|paper| paper == size))
                .collect();
            if !offered.is_empty() {
                defaults = defaults.row(
                    Row::new(tr!("default-paper-size")).control(Picker {
                        label: tr!("default-paper-size"),
                        items: offered
                            .iter()
                            .map(|size| (String::from(*size), paper_name(size)))
                            .collect(),
                        chosen: offered
                            .iter()
                            .position(|size| Some(*size) == paper.as_deref()),
                        choose: Callback::new(|paper: String| {
                            in_background("default paper size", move || cups::choose_paper(&paper))
                        }),
                    }),
                );
            }
            form = form.section(defaults);
        }
        let mut list = Section::titled(tr!("printers-section"));
        if installed.is_empty() {
            list = list.row(Row::new(tr!("no-printers")));
        }
        for printer in &installed {
            let state = state_name(printer.state);
            let queue = printer.queue.clone();
            list = list.row(
                Row::new(printer.name.clone())
                    .icon(Image::data(picture(printer)).frame(PRINT_CENTER_ICON, PRINT_CENTER_ICON))
                    .detail(match is_default(printer) {
                        true => tr!("printer-default", state = state),
                        false => state.to_owned(),
                    })
                    .control(
                        IconButton::new(Symbol::InfoCircle, tr!("printer-details"))
                            .style(|style| IconButtonStyle {
                                size: (SETTINGS.form_more, SETTINGS.form_more),
                                icon_size: SETTINGS.form_more,
                                ..style
                            })
                            .on_press(move |_| {
                                shown.set(Some(queue.clone()));
                                showing.set(true);
                            }),
                    ),
            );
        }
        let add = HStack::new()
            .child(Spacer::new())
            .child(Button::new(tr!("add-printer")).on_press(move |_| adding.set(true)));
        let named = move || {
            let queue = shown.read().clone();
            match &*printers.read() {
                Feed::Ready(printers) => printers
                    .installed
                    .iter()
                    .find(|printer| Some(&printer.queue) == queue.as_ref())
                    .cloned(),
                _ => None,
            }
        };
        rect()
            .width(Size::fill())
            .child(
                form.section(list)
                    .section(Section::new().header(add))
                    .section(print_center(&kept.read())),
            )
            .sheet(showing, move || match named() {
                Some(printer) => PrinterSheet {
                    printer,
                    showing,
                    confirming,
                    failure,
                }
                .into_element(),
                None => done_sheet(embedded(Form::new()), showing),
            })
            .sheet(adding, move || {
                AddSheet {
                    printers,
                    open: adding,
                    failure,
                }
                .into_element()
            })
            .alert(confirming, move || {
                let printer = named();
                let name = printer
                    .as_ref()
                    .map(|printer| printer.name.clone())
                    .unwrap_or_default();
                Alert::new(
                    tr!("remove-printer-question", name = name),
                    tr!("remove-printer-detail"),
                )
                .confirm(tr!("remove-printer-confirm"), move |_| {
                    if let Some(printer) = &printer {
                        removing.set(Some(printer.queue.clone()));
                    }
                })
                .destructive()
            })
            .alert(failure.shown, move || {
                Alert::new(tr!("printer-failed"), failure.reason.read().clone()).single_button()
            })
            .into_element()
    }
}

#[derive(PartialEq)]
struct PrinterSheet {
    printer: Printer,
    showing: State<bool>,
    confirming: State<bool>,
    failure: Failure,
}

impl Component for PrinterSheet {
    fn render(&self) -> impl IntoElement {
        let Printer {
            queue,
            name,
            location,
            model,
            state,
            supplies,
            ..
        } = self.printer.clone();
        let (mut showing, mut confirming, failure) = (self.showing, self.confirming, self.failure);
        let asked = queue.clone();
        let opened = queue.clone();
        let jobs = use_polled(LOOK_AGAIN, Vec::new, move || {
            cups::jobs(Some(&asked), Jobs::Waiting).unwrap_or_default()
        });
        let paused = state == PrinterState::Paused;
        let pausing = Button::new(match paused {
            true => tr!("printer-resume"),
            false => tr!("printer-pause"),
        })
        .on_press(move |_| {
            let queue = queue.clone();
            failure.watch(move || cups::pause(&queue, !paused), || {});
        });
        let mut about = Section::new();
        if !location.is_empty() {
            about = about.row(Row::value(tr!("printer-location"), location));
        }
        if !model.is_empty() {
            about = about.row(Row::value(tr!("printer-model"), model));
        }
        let about = about.row(
            Row::new(tr!("printer-status"))
                .detail(state_name(state))
                .control(pausing),
        );
        let supplies = supplies.iter().fold(
            Section::titled(tr!("printer-supplies")),
            |section, supply| {
                section.row(match supply.level {
                    Some(level) => Row::new(supply.name.clone()).control(CapacityIndicator::new(
                        supply.name.clone(),
                        f32::from(level) / 100.0,
                    )),
                    None => Row::value(supply.name.clone(), tr!("printer-supply-unknown")),
                })
            },
        );
        let has_supplies = !self.printer.supplies.is_empty();
        let jobs = jobs.read();
        let waiting = Section::titled(tr!("printer-queue"));
        let waiting = match jobs.is_empty() {
            true => waiting.row(Row::new(tr!("no-print-jobs"))),
            false => jobs.iter().fold(waiting, |section, job| {
                let id = job.id;
                section.row(
                    Row::new(job.name.clone())
                        .icon(symbol(Symbol::Document))
                        .detail(tr!(
                            "print-job-detail",
                            user = job.user.clone(),
                            size = job.kilobytes
                        ))
                        .control(
                            IconButton::new(Symbol::XMark, tr!("cancel-print-job")).on_press(
                                move |_| in_background("print job", move || cups::cancel(id)),
                            ),
                        ),
                )
            }),
        };
        let waiting = waiting.header(
            HStack::new().child(Spacer::new()).child(
                Button::new(tr!("printer-queue-open"))
                    .on_press(move |_| ask_shell(&["print-center", &opened])),
            ),
        );
        let form = Form::new().section(about).section(waiting);
        VStack::new()
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(symbol(Symbol::Printer))
                    .child(Text::new(name).font(HEADLINE)),
            )
            .child(embedded(match has_supplies {
                true => form.section(supplies),
                false => form,
            }))
            .child(SheetButtons::new(
                tr!("remove-printer"),
                move |_| {
                    showing.set(false);
                    confirming.set(true);
                },
                tr!("done"),
                move |_| showing.set(false),
            ))
    }
}

#[derive(PartialEq)]
struct AddSheet {
    printers: State<Feed<Printers>>,
    open: State<bool>,
    failure: Failure,
}

impl Component for AddSheet {
    fn render(&self) -> impl IntoElement {
        let mut busy = use_hook(|| State::create_global(Vec::<String>::new()));
        let failure = self.failure;
        let nearby = match &*self.printers.read() {
            Feed::Ready(printers) => printers.nearby.clone(),
            _ => Vec::new(),
        };
        let section = Section::new().header(busy_header(
            tr!("nearby-printers"),
            nearby.is_empty(),
            tr!("searching"),
        ));
        let section = match nearby.is_empty() {
            true => section.row(Row::new(tr!("no-nearby-printers"))),
            false => section,
        };
        let section = nearby.into_iter().fold(section, |section, printer| {
            let row = Row::new(printer.queue.replace('_', " ")).icon(symbol(Symbol::Printer));
            section.row(match busy.read().contains(&printer.queue) {
                true => row.control(spinner(tr!("adding-printer"))),
                false => row.control(Button::new(tr!("add")).on_press(move |_| {
                    let printer: Nearby = printer.clone();
                    let queue = printer.queue.clone();
                    busy.write().push(queue.clone());
                    failure.watch(
                        move || cups::add(&printer),
                        move || busy.write().retain(|each| *each != queue),
                    );
                })),
            })
        });
        done_sheet(
            Form::new().section(section.footer(tr!("nearby-printers-footer"))),
            self.open,
        )
    }
}
