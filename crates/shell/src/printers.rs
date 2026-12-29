use bk::indicator::CapacityIndicator;
use bk::prelude::*;
use services::cups::{Job, JobState, Printer, PrinterState, Trouble};

use crate::localize::tr;

pub fn trouble_name(trouble: Trouble) -> &'static str {
    match trouble {
        Trouble::Jam => tr!("printer-jam"),
        Trouble::NoPaper => tr!("printer-no-paper"),
        Trouble::LowPaper => tr!("printer-low-paper"),
        Trouble::NoInk => tr!("printer-no-ink"),
        Trouble::LowInk => tr!("printer-low-ink"),
        Trouble::Open => tr!("printer-open"),
        Trouble::MissingTray => tr!("printer-missing-tray"),
        Trouble::Offline => tr!("printer-offline"),
        Trouble::Other => tr!("printer-trouble"),
    }
}

pub fn printer_state(printer: &Printer) -> &'static str {
    match (printer.state, printer.trouble) {
        (
            PrinterState::Paused,
            None | Some(Trouble::LowPaper | Trouble::LowInk | Trouble::Other),
        ) => tr!("printer-paused"),
        (_, Some(trouble)) => trouble_name(trouble),
        (PrinterState::Idle, None) => tr!("printer-idle"),
        (PrinterState::Printing, None) => tr!("printer-printing"),
    }
}

pub fn job_state(job: &Job) -> String {
    match (job.state, job.pages) {
        (JobState::Printing, Some(pages)) if job.printed > 0 => {
            tr!("print-job-page-of", page = job.printed, pages = pages)
        }
        (JobState::Printing, None) if job.printed > 0 => {
            tr!("print-job-page", page = job.printed)
        }
        (JobState::Printing, _) => tr!("printer-printing").to_owned(),
        (JobState::Waiting, _) => tr!("print-job-waiting").to_owned(),
        (JobState::Held, _) => tr!("printer-paused").to_owned(),
        (JobState::Stopped, _) => tr!("print-job-stopped").to_owned(),
        (JobState::Canceled, _) => tr!("print-job-canceled").to_owned(),
        (JobState::Failed, _) => tr!("print-job-failed").to_owned(),
        (JobState::Completed, _) => tr!("print-job-completed").to_owned(),
    }
}

pub fn info(printer: &Printer, state: Option<&'static str>) -> Vec<Row> {
    let facts = [
        (tr!("printer-info-name"), printer.name.as_str()),
        (tr!("printer-info-location"), &printer.location),
        (tr!("printer-info-model"), &printer.model),
        (tr!("printer-info-status"), state.unwrap_or_default()),
    ];
    facts
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(label, value)| Row::value(label, value.to_owned()))
        .chain(supplies(printer))
        .collect()
}

fn supplies(printer: &Printer) -> Vec<Row> {
    printer
        .supplies
        .iter()
        .map(|supply| match supply.level {
            Some(level) => {
                let row = Row::new(supply.name.clone()).control(CapacityIndicator::new(
                    supply.name.clone(),
                    f32::from(level) / 100.0,
                ));
                match supply.low {
                    true => row.detail(tr!("printer-low-ink")),
                    false => row,
                }
            }
            None => Row::value(supply.name.clone(), tr!("printer-level-unknown")),
        })
        .collect()
}
