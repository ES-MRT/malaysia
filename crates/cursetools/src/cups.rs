use std::io;
use std::process::{Command, Stdio};

use crate::bus::Feed;

const DRIVERLESS: [&str; 3] = ["ipp://", "ipps://", "dnssd://"];
const REFUSED: [&str; 3] = ["authori", "authenti", "forbidden"];
pub(crate) const DISMISSED: &str = "dismissed";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PrinterState {
    Idle,
    Printing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Printer {
    pub queue: String,
    pub name: String,
    pub location: String,
    pub state: PrinterState,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub queue: String,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub user: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printers {
    pub installed: Vec<Printer>,
    pub nearby: Vec<Nearby>,
    pub default: Option<String>,
    pub papers: Vec<String>,
    pub paper: Option<String>,
}

pub fn read() -> Feed<Printers> {
    match output("lpstat", &["-r"]) {
        Ok(answer) if !answer.contains("not running") => {}
        _ => return Feed::Missing,
    }
    let installed = printers(&output("lpstat", &["-l", "-p"]).unwrap_or_default());
    let nearby = nearby(&output("lpstat", &["-l", "-e"]).unwrap_or_default());
    let default = output("lpstat", &["-d"]).ok().and_then(|answer| {
        let (_, queue) = answer.trim().split_once("destination: ")?;
        Some(queue.to_owned())
    });
    let measured = installed
        .iter()
        .find(|printer| Some(&printer.queue) == default.as_ref())
        .or(installed.first());
    let (papers, paper) =
        measured.map_or_else(Default::default, |printer| papers_of(&printer.queue));
    Feed::Ready(Printers {
        installed,
        nearby,
        default,
        papers,
        paper,
    })
}

pub fn jobs(queue: &str) -> Vec<Job> {
    output("lpstat", &["-o", queue])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some(Job {
                id: fields.next()?.to_owned(),
                user: fields.next()?.to_owned(),
                bytes: fields.next()?.parse().ok()?,
            })
        })
        .collect()
}

pub fn choose_default(queue: &str) -> io::Result<()> {
    output("lpoptions", &["-d", queue]).map(drop)
}

pub fn choose_paper(paper: &str) -> io::Result<()> {
    let media = format!("media={paper}");
    printers(&output("lpstat", &["-l", "-p"])?)
        .iter()
        .filter(|printer| papers_of(&printer.queue).0.iter().any(|size| size == paper))
        .try_for_each(|printer| {
            output("lpoptions", &["-p", &printer.queue, "-o", &media]).map(drop)
        })
}

pub fn cancel(job: &str) -> io::Result<()> {
    output("cancel", &[job]).map(drop)
}

pub fn pause(queue: &str, paused: bool) -> io::Result<()> {
    administer(
        match paused {
            true => "cupsdisable",
            false => "cupsenable",
        },
        &[queue],
    )
}

pub fn add(printer: &Nearby) -> io::Result<()> {
    let arguments = [
        "-p",
        &printer.queue,
        "-E",
        "-v",
        &printer.uri,
        "-m",
        "everywhere",
    ];
    administer("lpadmin", &arguments)
}

pub fn remove(queue: &str) -> io::Result<()> {
    administer("lpadmin", &["-x", queue])
}

fn administer(program: &str, arguments: &[&str]) -> io::Result<()> {
    let Err(error) = output(program, arguments) else {
        return Ok(());
    };
    let reason = error.to_string().to_lowercase();
    if !REFUSED.iter().any(|word| reason.contains(word)) {
        return Err(error);
    }
    match output("pkexec", &[&[program], arguments].concat()) {
        Err(error) if !error.to_string().contains(DISMISSED) => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn output(program: &str, arguments: &[&str]) -> io::Result<String> {
    let output = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()?;
    match output.status.success() {
        true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        false => Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )),
    }
}

fn printers(listed: &str) -> Vec<Printer> {
    let mut found: Vec<Printer> = Vec::new();
    for line in listed.lines() {
        if let Some((queue, state)) = line
            .strip_prefix("printer ")
            .and_then(|rest| rest.split_once(' '))
        {
            found.push(Printer {
                queue: queue.to_owned(),
                name: queue.replace('_', " "),
                location: String::new(),
                state: match state {
                    state if state.starts_with("now printing") => PrinterState::Printing,
                    state if state.starts_with("disabled") => PrinterState::Paused,
                    _ => PrinterState::Idle,
                },
            });
        }
        let Some(printer) = found.last_mut() else {
            continue;
        };
        match line.trim().split_once(": ") {
            Some(("Description", name)) => printer.name = name.to_owned(),
            Some(("Location", location)) => printer.location = location.to_owned(),
            _ => {}
        }
    }
    found
}

fn nearby(listed: &str) -> Vec<Nearby> {
    listed
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let queue = fields.next()?.to_owned();
            let network = fields.next()? == "network";
            let uri = fields.nth(1)?.to_owned();
            let driverless = DRIVERLESS.iter().any(|scheme| uri.starts_with(scheme));
            (network && driverless).then_some(Nearby { queue, uri })
        })
        .collect()
}

fn papers_of(queue: &str) -> (Vec<String>, Option<String>) {
    papers(&output("lpoptions", &["-p", queue, "-l"]).unwrap_or_default())
}

fn papers(options: &str) -> (Vec<String>, Option<String>) {
    let sizes = options
        .lines()
        .find(|line| line.starts_with("PageSize/"))
        .and_then(|line| line.split_once(": "))
        .map_or("", |(_, sizes)| sizes);
    let chosen = sizes
        .split_whitespace()
        .find_map(|size| size.strip_prefix('*'))
        .map(str::to_owned);
    let offered = sizes
        .split_whitespace()
        .map(|size| size.trim_start_matches('*').to_owned())
        .collect();
    (offered, chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printers_are_read_with_their_state_name_and_place() {
        let listed = "printer Office is idle.  enabled since Wed 23 Dec 2026 10:00:00\n\tForm mounted:\n\tDescription: HP LaserJet: 3rd floor\n\tLocation: Hall\nprinter Home_Epson disabled since Wed 23 Dec 2026 10:00:00 -\n\tPaused\nprinter Lab now printing Lab-7.  enabled since Wed 23 Dec 2026 10:00:00\n";
        let of = |queue: &str, name: &str, location: &str, state| Printer {
            queue: queue.into(),
            name: name.into(),
            location: location.into(),
            state,
        };
        assert_eq!(
            printers(listed),
            [
                of(
                    "Office",
                    "HP LaserJet: 3rd floor",
                    "Hall",
                    PrinterState::Idle
                ),
                of("Home_Epson", "Home Epson", "", PrinterState::Paused),
                of("Lab", "Lab", "", PrinterState::Printing),
            ]
        );
    }

    #[test]
    fn only_driverless_printers_that_are_not_installed_can_be_added() {
        let listed = "Office permanent ipp://localhost/printers/Office ipp://10.0.0.2/ipp/print\nEpson_ET network none ipps://Epson%20ET._ipps._tcp.local/\nOld network none socket://10.0.0.9:9100\n";
        assert_eq!(
            nearby(listed),
            [Nearby {
                queue: "Epson_ET".into(),
                uri: "ipps://Epson%20ET._ipps._tcp.local/".into(),
            }]
        );
    }

    #[test]
    fn the_chosen_paper_is_the_one_with_a_star() {
        let options = "ColorModel/Output Mode: *Gray RGB\nPageSize/Media Size: A5 *A4 Letter\n";
        let (offered, chosen) = papers(options);
        assert_eq!(offered, ["A5", "A4", "Letter"]);
        assert_eq!(chosen.as_deref(), Some("A4"));
    }
}
