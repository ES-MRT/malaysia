use std::collections::HashMap;
use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use crate::bus::Feed;
use crate::command::{DISMISSED, installed, output};
use crate::ipp::{self, Attributes, JOB, MIME, Message, NAME, PRINTER, URI, Value, keyword};

const DRIVERLESS: [&str; 3] = ["ipp://", "ipps://", "dnssd://"];
const REFUSED: [&str; 3] = ["authori", "authenti", "forbidden"];

const PRINT_JOB: u16 = 0x0002;
const CANCEL_JOB: u16 = 0x0008;
const GET_JOBS: u16 = 0x000a;
const GET_PRINTER: u16 = 0x000b;
const HOLD_JOB: u16 = 0x000c;
const RELEASE_JOB: u16 = 0x000d;
const PAUSE_PRINTER: u16 = 0x0010;
const RESUME_PRINTER: u16 = 0x0011;
const GET_DEFAULT: u16 = 0x4001;
const GET_PRINTERS: u16 = 0x4002;
const GET_DOCUMENT: u16 = 0x4027;
pub const MM_PER_INCH: f32 = 25.4;
const LISTED_JOBS: i32 = 100;
const LONGEST_NAME: usize = 255;
const JOB_FACTS: [&str; 11] = [
    "job-id",
    "job-name",
    "job-originating-user-name",
    "job-k-octets",
    "job-state",
    "job-printer-uri",
    "job-printer-state-message",
    "job-impressions",
    "job-impressions-completed",
    "time-at-creation",
    "time-at-completed",
];
const PRINTER_FACTS: [&str; 13] = [
    "printer-name",
    "printer-info",
    "printer-location",
    "printer-make-and-model",
    "printer-state",
    "printer-state-message",
    "printer-state-reasons",
    "marker-names",
    "marker-colors",
    "marker-levels",
    "marker-low-levels",
    "marker-types",
    "printer-type",
];

const STAPLE: i32 = 0x20;
const PUNCH: i32 = 0x100;
const BIND: i32 = 0x400;
const SORT: i32 = 0x800;
const FINISHES: i32 = STAPLE | PUNCH | BIND | SORT;
const TAKES_A3: i32 = 0x2000;
const IS_FAX: i32 = 0x40000;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PrinterKind {
    #[default]
    Inkjet,
    Laser,
    Office,
    Fax,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PrinterState {
    #[default]
    Idle,
    Printing,
    Paused,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Supply {
    pub name: String,
    pub color: String,
    pub level: Option<u8>,
    pub low: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printer {
    pub queue: String,
    pub name: String,
    pub location: String,
    pub model: String,
    pub state: PrinterState,
    pub trouble: Option<Trouble>,
    pub supplies: Vec<Supply>,
    pub kind: PrinterKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    Jam,
    NoPaper,
    LowPaper,
    NoInk,
    LowInk,
    Open,
    MissingTray,
    Offline,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub inches: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub queue: String,
    pub uri: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JobState {
    Waiting,
    Held,
    Printing,
    Stopped,
    Canceled,
    Failed,
    Completed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: i32,
    pub queue: String,
    pub name: String,
    pub user: String,
    pub kilobytes: i32,
    pub state: JobState,
    pub message: String,
    pub printed: i32,
    pub pages: Option<i32>,
    pub created: Option<i32>,
    pub finished: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Jobs {
    Waiting,
    Finished,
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
    let Ok(installed) = printers() else {
        return Feed::Missing;
    };
    let chosen = Chosen::load();
    let default = chosen.default_among(&installed);
    let measured = installed
        .iter()
        .find(|printer| Some(&printer.queue) == default.as_ref())
        .or(installed.first());
    let (papers, paper) = measured.map_or_else(Default::default, |printer| {
        let offered = offered(&printer.queue).unwrap_or_default();
        (
            offered.texts("media-supported"),
            chosen
                .paper(&printer.queue)
                .or_else(|| offered.text("media-default").map(str::to_owned)),
        )
    });
    Feed::Ready(Printers {
        nearby: nearby(&output("lpstat", &["-l", "-e"]).unwrap_or_default()),
        installed,
        default,
        papers,
        paper,
    })
}

pub fn printers() -> io::Result<Vec<Printer>> {
    let asked = asking(&PRINTER_FACTS);
    match call("/", GET_PRINTERS, asked, Attributes::default(), None) {
        Ok(answer) => Ok(answer.group(PRINTER).filter_map(printer).collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn default_printer(installed: &[Printer]) -> Option<String> {
    Chosen::load().default_among(installed)
}

pub fn default_paper(queue: &str) -> Option<String> {
    Chosen::load().paper(queue)
}

pub fn offered(queue: &str) -> io::Result<Attributes> {
    let asked = on_printer(queue).with("requested-attributes", keyword("all"));
    let answer = call("/", GET_PRINTER, asked, Attributes::default(), None)?;
    let mut offered = answer.group(PRINTER).cloned();
    offered.next().ok_or_else(|| io::ErrorKind::NotFound.into())
}

pub fn jobs(queue: Option<&str>, which: Jobs) -> io::Result<Vec<Job>> {
    let which = match which {
        Jobs::Waiting => "not-completed",
        Jobs::Finished => "completed",
    };
    let mut asked = match queue {
        Some(queue) => on_printer(queue),
        None => Attributes::default().with("printer-uri", uri("/")),
    }
    .with("which-jobs", keyword(which))
    .with("limit", Value::Integer(LISTED_JOBS));
    asked.0.extend(asking(&JOB_FACTS).0);
    let answer = call("/", GET_JOBS, asked, Attributes::default(), None)?;
    Ok(answer.group(JOB).filter_map(job).collect())
}

pub fn document(job: i32) -> io::Result<Vec<u8>> {
    let asked = on_job(job).with("document-number", Value::Integer(1));
    let (_, document) = ask("/", GET_DOCUMENT, asked, Attributes::default(), None)?;
    Ok(document)
}

pub fn print(queue: &str, title: &str, file: &Path, options: Attributes) -> io::Result<i32> {
    let title: String = title
        .chars()
        .filter(|letter| !letter.is_control())
        .collect();
    let named = title.floor_char_boundary(LONGEST_NAME);
    let asked = on_printer(queue)
        .with("job-name", Value::Text(NAME, title[..named].to_owned()))
        .with(
            "document-format",
            Value::Text(MIME, "application/octet-stream".into()),
        );
    let answer = call(
        &path_of(queue),
        PRINT_JOB,
        asked,
        options,
        Some(File::open(file)?),
    )?;
    let id = answer.group(JOB).find_map(|job| job.number("job-id"));
    id.ok_or_else(|| io::ErrorKind::InvalidData.into())
}

pub fn paper(name: &str) -> Option<Paper> {
    let mut parts = name.rsplitn(2, '_');
    let (size, named) = (parts.next()?, parts.next()?);
    if named.starts_with("custom") {
        return None;
    }
    let (size, unit) = match size.strip_suffix("mm") {
        Some(size) => (size, 1.0),
        None => (size.strip_suffix("in")?, MM_PER_INCH),
    };
    let (width, height) = size.split_once('x')?;
    let short = named.split_once('_').map_or(named, |(_, name)| name);
    let mut name = short.replace('-', " ");
    name.get_mut(..1)?.make_ascii_uppercase();
    Some(Paper {
        name,
        width: width.parse::<f32>().ok()? * unit,
        height: height.parse::<f32>().ok()? * unit,
        inches: unit == MM_PER_INCH,
    })
}

pub fn choose_default(queue: &str) -> io::Result<()> {
    output("lpoptions", &["-d", queue]).map(drop)
}

pub fn choose_paper(paper: &str) -> io::Result<()> {
    let media = format!("media={paper}");
    printers()?
        .iter()
        .filter(|printer| {
            offered(&printer.queue).is_ok_and(|offered| {
                offered
                    .texts("media-supported")
                    .iter()
                    .any(|size| size == paper)
            })
        })
        .try_for_each(|printer| {
            output("lpoptions", &["-p", &printer.queue, "-o", &media]).map(drop)
        })
}

pub fn cancel(job: i32) -> io::Result<()> {
    manage_job(CANCEL_JOB, job)
}

pub fn hold(job: i32) -> io::Result<()> {
    manage_job(HOLD_JOB, job)
}

pub fn release(job: i32) -> io::Result<()> {
    manage_job(RELEASE_JOB, job)
}

fn manage_job(operation: u16, job: i32) -> io::Result<()> {
    call(
        "/jobs/",
        operation,
        on_job(job),
        Attributes::default(),
        None,
    )
    .map(drop)
}

pub fn pause(queue: &str, paused: bool) -> io::Result<()> {
    let (operation, tool) = match paused {
        true => (PAUSE_PRINTER, "cupsdisable"),
        false => (RESUME_PRINTER, "cupsenable"),
    };
    let paused = call(
        "/admin/",
        operation,
        on_printer(queue),
        Attributes::default(),
        None,
    );
    match paused {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            as_administrator(tool, &[queue])
        }
        result => result.map(drop),
    }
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
    as_administrator(program, arguments)
}

fn as_administrator(program: &str, arguments: &[&str]) -> io::Result<()> {
    let program = installed(program).ok_or(io::ErrorKind::NotFound)?;
    match output(
        "pkexec",
        &[&[&*program.to_string_lossy()], arguments].concat(),
    ) {
        Err(error) if !error.to_string().contains(DISMISSED) => Err(error),
        _ => Ok(()),
    }
}

fn call(
    resource: &str,
    operation: u16,
    asked: Attributes,
    options: Attributes,
    document: Option<File>,
) -> io::Result<Message> {
    ask(resource, operation, asked, options, document).map(|(message, _)| message)
}

fn ask(
    resource: &str,
    operation: u16,
    asked: Attributes,
    options: Attributes,
    document: Option<File>,
) -> io::Result<(Message, Vec<u8>)> {
    let user = user();
    let named = Value::Text(NAME, user.clone());
    let mut asked = asked;
    let target = asked
        .0
        .iter()
        .take_while(|(name, _)| matches!(name.as_str(), "printer-uri" | "job-id"))
        .count();
    asked
        .0
        .insert(target, ("requesting-user-name".into(), vec![named]));
    let mut request = Message::new(operation, asked);
    if !options.0.is_empty() {
        request.groups.push((JOB, options));
    }
    ipp::send(resource, &user, &request, document)
}

pub fn user() -> String {
    unsafe {
        let entry = libc::getpwuid(libc::getuid());
        match entry.is_null() {
            true => String::new(),
            false => CStr::from_ptr((*entry).pw_name)
                .to_string_lossy()
                .into_owned(),
        }
    }
}

fn uri(path: &str) -> Value {
    Value::Text(URI, format!("ipp://localhost{path}"))
}

fn path_of(queue: &str) -> String {
    let escaped: String = queue
        .bytes()
        .map(|byte| match byte {
            byte if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect();
    format!("/printers/{escaped}")
}

fn on_printer(queue: &str) -> Attributes {
    Attributes::default().with("printer-uri", uri(&path_of(queue)))
}

fn on_job(job: i32) -> Attributes {
    Attributes::default()
        .with("printer-uri", uri("/"))
        .with("job-id", Value::Integer(job))
}

fn asking(facts: &[&str]) -> Attributes {
    let mut asked = Attributes::default();
    asked.set(
        "requested-attributes",
        facts.iter().copied().map(keyword).collect(),
    );
    asked
}

fn printer(told: &Attributes) -> Option<Printer> {
    let queue = told.text("printer-name")?.to_owned();
    let said = |name: &str| told.text(name).unwrap_or_default().to_owned();
    let state = match told.number("printer-state") {
        Some(4) => PrinterState::Printing,
        Some(5) => PrinterState::Paused,
        _ => PrinterState::Idle,
    };
    let levels = told.numbers("marker-levels");
    let low = told.numbers("marker-low-levels");
    let colors = told.texts("marker-colors");
    let offers = told.number("printer-type").unwrap_or_default();
    let markers = told.texts("marker-types");
    let kind = match offers {
        _ if offers & IS_FAX != 0 => PrinterKind::Fax,
        _ if offers & TAKES_A3 != 0 && offers & FINISHES != 0 => PrinterKind::Office,
        _ if markers.iter().any(|marker| marker.starts_with("toner")) => PrinterKind::Laser,
        _ => PrinterKind::Inkjet,
    };
    let supplies = told.texts("marker-names").into_iter().enumerate();
    Some(Printer {
        name: match said("printer-info") {
            info if info.is_empty() => queue.replace('_', " "),
            info => info,
        },
        location: said("printer-location"),
        model: said("printer-make-and-model"),
        trouble: trouble(&told.texts("printer-state-reasons")),
        state,
        supplies: supplies
            .map(|(index, name)| {
                let level = levels.get(index).copied().filter(|level| *level >= 0);
                Supply {
                    name,
                    color: colors.get(index).cloned().unwrap_or_default(),
                    level: level.map(|level| level.min(100) as u8),
                    low: level.is_some_and(|level| level <= low.get(index).copied().unwrap_or(0)),
                }
            })
            .collect(),
        kind,
        queue,
    })
}

fn trouble(reasons: &[String]) -> Option<Trouble> {
    const TROUBLES: [(&str, Trouble); 15] = [
        ("media-jam", Trouble::Jam),
        ("cover-open", Trouble::Open),
        ("door-open", Trouble::Open),
        ("interlock-open", Trouble::Open),
        ("input-tray-missing", Trouble::MissingTray),
        ("media-empty", Trouble::NoPaper),
        ("media-needed", Trouble::NoPaper),
        ("toner-empty", Trouble::NoInk),
        ("marker-supply-empty", Trouble::NoInk),
        ("offline", Trouble::Offline),
        ("connecting-to-device", Trouble::Offline),
        ("timed-out", Trouble::Offline),
        ("media-low", Trouble::LowPaper),
        ("toner-low", Trouble::LowInk),
        ("marker-supply-low", Trouble::LowInk),
    ];
    TROUBLES
        .iter()
        .find(|(word, _)| reasons.iter().any(|reason| reason.starts_with(word)))
        .map(|(_, trouble)| *trouble)
        .or_else(|| {
            let error = reasons.iter().any(|reason| reason.ends_with("-error"));
            error.then_some(Trouble::Other)
        })
}

fn job(told: &Attributes) -> Option<Job> {
    let said = |name: &str| told.text(name).unwrap_or_default().to_owned();
    Some(Job {
        id: told.number("job-id")?,
        queue: said("job-printer-uri")
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned(),
        name: said("job-name"),
        user: said("job-originating-user-name"),
        kilobytes: told.number("job-k-octets").unwrap_or_default(),
        state: match told.number("job-state") {
            Some(4) => JobState::Held,
            Some(5) => JobState::Printing,
            Some(6) => JobState::Stopped,
            Some(7) => JobState::Canceled,
            Some(8) => JobState::Failed,
            Some(9) => JobState::Completed,
            _ => JobState::Waiting,
        },
        message: said("job-printer-state-message"),
        printed: told.number("job-impressions-completed").unwrap_or_default(),
        pages: told.number("job-impressions").filter(|pages| *pages > 0),
        created: told.number("time-at-creation"),
        finished: told.number("time-at-completed"),
    })
}

#[derive(Debug, Default, PartialEq)]
struct Chosen {
    default: Option<String>,
    papers: HashMap<String, String>,
}

impl Chosen {
    fn load() -> Chosen {
        let own = ctappearance::xdg::home().map(|home| home.join(".cups/lpoptions"));
        let mut chosen = Chosen::default();
        for file in [Some(PathBuf::from("/etc/cups/lpoptions")), own]
            .into_iter()
            .flatten()
        {
            chosen.read(&std::fs::read_to_string(file).unwrap_or_default());
        }
        chosen
    }

    fn read(&mut self, options: &str) {
        for line in options.lines() {
            let mut words = line.split_whitespace();
            let (Some(kind), Some(queue)) = (words.next(), words.next()) else {
                continue;
            };
            let paper = words.find_map(|word| {
                word.strip_prefix("media=")
                    .or_else(|| word.strip_prefix("PageSize="))
            });
            if let Some(paper) = paper {
                self.papers.insert(queue.to_owned(), paper.to_owned());
            }
            if kind.eq_ignore_ascii_case("default") {
                self.default = Some(queue.to_owned());
            }
        }
    }

    fn default_among(&self, installed: &[Printer]) -> Option<String> {
        let known = |queue: &String| installed.iter().any(|printer| printer.queue == *queue);
        self.default.clone().filter(known).or_else(|| {
            let asked = asking(&["printer-name"]);
            let answer = call("/", GET_DEFAULT, asked, Attributes::default(), None).ok()?;
            let default = answer.group(PRINTER).next()?.text("printer-name")?;
            Some(default.to_owned())
        })
    }

    fn paper(&self, queue: &str) -> Option<String> {
        self.papers.get(queue).cloned()
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn told(facts: &[(&str, Value)]) -> Attributes {
        facts
            .iter()
            .fold(Attributes::default(), |told, (name, value)| {
                told.with(name, value.clone())
            })
    }

    #[test]
    fn a_printer_without_a_description_shows_its_queue_and_its_empty_ink_is_low() {
        let mut facts = told(&[
            ("printer-name", Value::Text(NAME, "Home_Epson".into())),
            ("printer-state", Value::Enum(5)),
            ("printer-state-reasons", keyword("media-jam-error")),
            ("marker-names", Value::Text(NAME, "Black".into())),
            ("marker-low-levels", Value::Integer(10)),
        ]);
        facts.set("marker-levels", vec![Value::Integer(4)]);
        let read = printer(&facts).unwrap();
        assert_eq!(read.name, "Home Epson");
        assert_eq!(read.state, PrinterState::Paused);
        assert_eq!(read.trouble, Some(Trouble::Jam));
        assert_eq!(read.supplies[0].level, Some(4));
        assert!(read.supplies[0].low);
    }

    #[test]
    fn an_unknown_level_is_not_a_low_one_and_a_report_is_no_trouble() {
        let facts = told(&[
            ("printer-name", Value::Text(NAME, "Lab".into())),
            ("marker-names", Value::Text(NAME, "Black".into())),
            ("marker-levels", Value::Integer(-1)),
            (
                "printer-state-reasons",
                keyword("cups-waiting-for-job-report"),
            ),
        ]);
        let read = printer(&facts).unwrap();
        assert_eq!(
            (read.supplies[0].level, read.supplies[0].low),
            (None, false)
        );
        assert_eq!(read.trouble, None);
    }

    #[test]
    fn the_users_own_printer_and_paper_win_over_the_systems() {
        let mut chosen = Chosen::default();
        chosen.read("Default Office media=na_letter_8.5x11in\nDest Lab sides=one-sided\n");
        chosen.read("Dest Office PageSize=A4\nDefault Lab\n");
        assert_eq!(chosen.default.as_deref(), Some("Lab"));
        assert_eq!(chosen.paper("Office").as_deref(), Some("A4"));
        assert_eq!(chosen.paper("Lab"), None);
    }

    #[test]
    fn a_paper_says_its_name_and_size_and_a_custom_range_is_no_paper() {
        let letter = paper("na_letter_8.5x11in").unwrap();
        assert_eq!((letter.name.as_str(), letter.inches), ("Letter", true));
        assert!((letter.width - 215.9).abs() < 0.01);
        let a4 = paper("iso_a4_210x297mm").unwrap();
        assert_eq!(
            (a4.name.as_str(), a4.width, a4.height),
            ("A4", 210.0, 297.0)
        );
        for odd in ["custom_min_76.2x127mm", "A4", "iso_a4_x", ""] {
            assert_eq!(paper(odd), None);
        }
    }

    #[test]
    fn a_queue_name_cannot_leave_its_path() {
        assert_eq!(path_of("Office_2"), "/printers/Office_2");
        assert_eq!(path_of("a/../b c"), "/printers/a%2F..%2Fb%20c");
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
}
