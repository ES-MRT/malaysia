use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use services::ipp::{
    Attributes, JOB, KEYWORD, MIME, Message, NAME, OPERATION, PRINTER, TEXT, URI, Value, keyword,
};

const USAGE: &str = "usage: printers <socket> <folder>";
const SOCKET_ONLY: &str = "the stand-in listens on a socket file, never on the network";
const TICK: Duration = Duration::from_millis(500);
const TICKS_PER_PAGE: u32 = 4;
const PATIENCE: Duration = Duration::from_secs(10);
const LARGEST_REQUEST: u64 = 256 << 20;
const REFUSE: &str = "refuse";
const FAIL: &str = "fail";
const JAM: &str = "jam-";

const OK: u16 = 0;
const FORBIDDEN: u16 = 0x0403;
const GET_DOCUMENT: u16 = 0x4027;
const NOT_POSSIBLE: u16 = 0x0404;
const NOT_FOUND: u16 = 0x0406;
const UNSUPPORTED: u16 = 0x0501;

const COPIER: i32 = 0x3138;

const HELD: i32 = 4;
const PENDING: i32 = 3;
const PROCESSING: i32 = 5;
const STOPPED: i32 = 6;
const CANCELED: i32 = 7;
const ABORTED: i32 = 8;
const COMPLETED: i32 = 9;

struct Printer {
    queue: &'static str,
    paused: bool,
    jammed: bool,
    facts: Attributes,
}

struct Job {
    id: i32,
    queue: &'static str,
    name: String,
    user: String,
    kilobytes: i32,
    state: i32,
    pages: i32,
    ticks: u32,
    created: i32,
    finished: Option<i32>,
}

struct Office {
    folder: PathBuf,
    printers: Vec<Printer>,
    jobs: Vec<Job>,
}

fn now() -> i32 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i32)
}

fn words(tag: u8, words: &str) -> Vec<Value> {
    words
        .split(' ')
        .map(|word| Value::Text(tag, word.replace('~', " ")))
        .collect()
}

fn numbers(kind: fn(i32) -> Value, numbers: &[i32]) -> Vec<Value> {
    numbers.iter().copied().map(kind).collect()
}

fn printer(queue: &'static str, facts: Vec<(&str, Vec<Value>)>) -> Printer {
    let mut offered = Attributes::default()
        .with("printer-name", Value::Text(NAME, queue.into()))
        .with(
            "printer-uri-supported",
            Value::Text(URI, format!("ipp://localhost/printers/{queue}")),
        )
        .with("cups-version", Value::Text(TEXT, "2.4.20".into()))
        .with("copies-supported", Value::Range(1, 9999))
        .with("page-ranges-supported", Value::Boolean(true))
        .with("job-sheets-default", keyword("none"));
    let common = [
        (
            "number-up-supported",
            numbers(Value::Integer, &[1, 2, 4, 6, 9, 16]),
        ),
        (
            "orientation-requested-supported",
            numbers(Value::Enum, &[3, 4, 5, 6]),
        ),
        (
            "job-sheets-supported",
            words(
                NAME,
                "none classified confidential secret standard topsecret unclassified",
            ),
        ),
        (
            "print-scaling-supported",
            words(KEYWORD, "auto auto-fit fill fit none"),
        ),
        (
            "multiple-document-handling-supported",
            words(
                KEYWORD,
                "separate-documents-uncollated-copies separate-documents-collated-copies",
            ),
        ),
        (
            "document-format-supported",
            words(
                MIME,
                "application/octet-stream application/pdf application/postscript image/jpeg image/png text/plain",
            ),
        ),
    ];
    for (name, values) in common.into_iter().chain(facts) {
        offered.set(name, values);
    }
    Printer {
        queue,
        paused: false,
        jammed: false,
        facts: offered,
    }
}

fn colour() -> Printer {
    printer(
        "Studio_Color",
        vec![
            ("printer-info", words(TEXT, "Studio~Color")),
            ("printer-location", words(TEXT, "Design~studio")),
            (
                "printer-make-and-model",
                words(TEXT, "Malaysia~Stand-in~Color~MFP"),
            ),
            ("printer-type", vec![Value::Enum(COPIER)]),
            ("color-supported", vec![Value::Boolean(true)]),
            (
                "print-color-mode-supported",
                words(KEYWORD, "monochrome color"),
            ),
            ("print-color-mode-default", words(KEYWORD, "color")),
            (
                "sides-supported",
                words(
                    KEYWORD,
                    "one-sided two-sided-long-edge two-sided-short-edge",
                ),
            ),
            ("sides-default", words(KEYWORD, "one-sided")),
            (
                "media-supported",
                words(
                    KEYWORD,
                    "iso_a3_297x420mm iso_a4_210x297mm iso_a5_148x210mm na_letter_8.5x11in na_legal_8.5x14in na_ledger_11x17in na_index-4x6_4x6in iso_dl_110x220mm custom_min_76.2x127mm custom_max_297x1200mm",
                ),
            ),
            ("media-default", words(KEYWORD, "iso_a4_210x297mm")),
            (
                "media-ready",
                words(KEYWORD, "iso_a4_210x297mm iso_a3_297x420mm"),
            ),
            (
                "media-type-supported",
                words(
                    KEYWORD,
                    "auto stationery photographic-glossy envelope cardstock labels",
                ),
            ),
            ("media-type-default", words(KEYWORD, "stationery")),
            (
                "media-source-supported",
                words(KEYWORD, "auto tray-1 tray-2 by-pass-tray"),
            ),
            ("media-source-default", words(KEYWORD, "auto")),
            ("print-quality-supported", numbers(Value::Enum, &[3, 4, 5])),
            ("print-quality-default", numbers(Value::Enum, &[4])),
            ("output-bin-supported", words(KEYWORD, "face-down tray-1")),
            ("output-bin-default", words(KEYWORD, "face-down")),
            (
                "finishings-supported",
                numbers(Value::Enum, &[3, 4, 5, 20, 28]),
            ),
            ("finishings-default", numbers(Value::Enum, &[3])),
            ("marker-names", words(NAME, "Cyan Magenta Yellow Black")),
            (
                "marker-colors",
                words(NAME, "#00FFFF #FF00FF #FFFF00 #000000"),
            ),
            ("marker-types", words(KEYWORD, "toner toner toner toner")),
            ("marker-levels", numbers(Value::Integer, &[72, 45, 8, 90])),
            (
                "marker-low-levels",
                numbers(Value::Integer, &[10, 10, 10, 10]),
            ),
        ],
    )
}

fn plain() -> Printer {
    printer(
        "Front_Desk",
        vec![
            ("printer-info", words(TEXT, "Front~Desk")),
            ("printer-location", words(TEXT, "Reception")),
            (
                "printer-make-and-model",
                words(TEXT, "Malaysia~Stand-in~Mono"),
            ),
            ("color-supported", vec![Value::Boolean(false)]),
            ("print-color-mode-supported", words(KEYWORD, "monochrome")),
            ("print-color-mode-default", words(KEYWORD, "monochrome")),
            ("sides-supported", words(KEYWORD, "one-sided")),
            ("sides-default", words(KEYWORD, "one-sided")),
            (
                "media-supported",
                words(KEYWORD, "iso_a4_210x297mm na_letter_8.5x11in"),
            ),
            ("media-default", words(KEYWORD, "na_letter_8.5x11in")),
            ("media-ready", words(KEYWORD, "na_letter_8.5x11in")),
            ("media-type-supported", words(KEYWORD, "stationery")),
            ("media-source-supported", words(KEYWORD, "auto")),
            ("print-quality-supported", numbers(Value::Enum, &[4])),
            ("finishings-supported", numbers(Value::Enum, &[3])),
            ("marker-names", words(NAME, "Black")),
            ("marker-colors", words(NAME, "#000000")),
            ("marker-types", words(KEYWORD, "toner")),
            ("marker-levels", numbers(Value::Integer, &[-1])),
        ],
    )
}

fn pages_in(document: &[u8]) -> i32 {
    let pages = document
        .split(|byte| *byte == b'/')
        .collect::<Vec<_>>()
        .windows(2)
        .filter(|pair| {
            pair[0].trim_ascii() == b"Type"
                && pair[1].starts_with(b"Page")
                && !pair[1].starts_with(b"Pages")
        })
        .count();
    pages.max(1) as i32
}

impl Office {
    fn printer(&self, asked: &Attributes) -> Option<&Printer> {
        let queue = asked.text("printer-uri")?.rsplit('/').next()?;
        self.printers.iter().find(|printer| printer.queue == queue)
    }

    fn working(&self, queue: &str) -> bool {
        self.jobs
            .iter()
            .any(|job| job.queue == queue && matches!(job.state, PROCESSING | STOPPED))
    }

    fn shown_printer(&self, printer: &Printer) -> Attributes {
        let state = match (
            printer.paused || printer.jammed,
            self.working(printer.queue),
        ) {
            (true, _) => 5,
            (false, true) => 4,
            (false, false) => 3,
        };
        let reason = match (printer.jammed, printer.paused) {
            (true, _) => "media-jam-error",
            (_, true) => "paused",
            _ => "none",
        };
        printer
            .facts
            .clone()
            .with("printer-state", Value::Enum(state))
            .with("printer-state-reasons", keyword(reason))
            .with("printer-is-accepting-jobs", Value::Boolean(true))
    }

    fn shown_job(job: &Job) -> Attributes {
        let mut shown = Attributes::default()
            .with("job-id", Value::Integer(job.id))
            .with("job-name", Value::Text(NAME, job.name.clone()))
            .with(
                "job-originating-user-name",
                Value::Text(NAME, job.user.clone()),
            )
            .with("job-k-octets", Value::Integer(job.kilobytes))
            .with("job-state", Value::Enum(job.state))
            .with("job-impressions", Value::Integer(job.pages))
            .with(
                "job-impressions-completed",
                Value::Integer((job.ticks / TICKS_PER_PAGE) as i32),
            )
            .with(
                "job-printer-uri",
                Value::Text(URI, format!("ipp://localhost/printers/{}", job.queue)),
            )
            .with("time-at-creation", Value::Integer(job.created));
        if let Some(finished) = job.finished {
            shown.set("time-at-completed", vec![Value::Integer(finished)]);
        }
        shown
    }

    fn tick(&mut self) {
        for printer in &mut self.printers {
            printer.jammed = self.folder.join(format!("{JAM}{}", printer.queue)).exists();
        }
        let fails = self.folder.join(FAIL).exists();
        for printer in &self.printers {
            let mut waiting = self
                .jobs
                .iter_mut()
                .filter(|job| job.queue == printer.queue)
                .collect::<Vec<_>>();
            waiting.sort_by_key(|job| !matches!(job.state, PROCESSING | STOPPED));
            let next = waiting
                .into_iter()
                .find(|job| matches!(job.state, PENDING | PROCESSING | STOPPED));
            let Some(job) = next else { continue };
            if printer.jammed || printer.paused {
                if job.state == PROCESSING {
                    job.state = if printer.jammed { STOPPED } else { PENDING };
                }
                continue;
            }
            job.state = PROCESSING;
            job.ticks += 1;
            if fails && job.ticks >= TICKS_PER_PAGE {
                job.state = ABORTED;
            } else if job.ticks >= TICKS_PER_PAGE * job.pages as u32 {
                job.state = COMPLETED;
            }
            if job.state != PROCESSING {
                job.finished = Some(now());
                println!("job {} ended in state {}", job.id, job.state);
            }
        }
    }

    fn print(
        &mut self,
        request: &Message,
        asked: &Attributes,
        document: &[u8],
    ) -> (u16, Attributes) {
        let Some(queue) = self.printer(asked).map(|printer| printer.queue) else {
            return (NOT_FOUND, Attributes::default());
        };
        let options = request.group(JOB).next().cloned().unwrap_or_default();
        let id = self.jobs.len() as i32 + 1;
        let kept = std::fs::write(self.folder.join(format!("job-{id}")), document).and_then(|()| {
            let options: String = options
                .0
                .iter()
                .map(|(name, values)| format!("{name} = {values:?}\n"))
                .collect();
            std::fs::write(self.folder.join(format!("job-{id}.options")), options)
        });
        if let Err(error) = kept {
            eprintln!("job {id} was not kept: {error}");
        }
        let said = |name: &str| asked.text(name).unwrap_or_default().to_owned();
        let job = Job {
            id,
            queue,
            name: said("job-name"),
            user: said("requesting-user-name"),
            kilobytes: document.len().div_ceil(1024) as i32,
            state: match options.text("job-hold-until") {
                Some("indefinite") => HELD,
                _ => PENDING,
            },
            pages: pages_in(document) * options.number("copies").unwrap_or(1).max(1),
            ticks: 0,
            created: now(),
            finished: None,
        };
        println!("job {id} on {queue}: {} ({} pages)", job.name, job.pages);
        let shown = Office::shown_job(&job);
        self.jobs.push(job);
        (OK, shown)
    }

    fn change_job(&mut self, asked: &Attributes, from: &[i32], to: i32) -> u16 {
        let id = asked.number("job-id");
        let Some(job) = self.jobs.iter_mut().find(|job| Some(job.id) == id) else {
            return NOT_FOUND;
        };
        if !from.contains(&job.state) {
            return NOT_POSSIBLE;
        }
        job.state = to;
        if to == CANCELED {
            job.finished = Some(now());
        }
        println!("job {} is now in state {to}", job.id);
        OK
    }

    fn pause(&mut self, asked: &Attributes, paused: bool) -> u16 {
        if self.folder.join(REFUSE).exists() {
            return FORBIDDEN;
        }
        let Some(queue) = self.printer(asked).map(|printer| printer.queue) else {
            return NOT_FOUND;
        };
        for printer in &mut self.printers {
            if printer.queue == queue {
                printer.paused = paused;
            }
        }
        println!("{queue} paused: {paused}");
        OK
    }

    fn listed_jobs(&self, asked: &Attributes) -> Vec<(u8, Attributes)> {
        let queue = self.printer(asked).map(|printer| printer.queue);
        let finished = asked.text("which-jobs") == Some("completed");
        let mut listed: Vec<&Job> = self
            .jobs
            .iter()
            .filter(|job| queue.is_none_or(|queue| job.queue == queue))
            .filter(|job| job.finished.is_some() == finished)
            .collect();
        if finished {
            listed.reverse();
        }
        listed
            .into_iter()
            .map(|job| (JOB, Office::shown_job(job)))
            .collect()
    }

    fn document(&self, asked: &Attributes) -> Option<Vec<u8>> {
        let (id, user) = (asked.number("job-id")?, asked.text("requesting-user-name")?);
        let mut own = self.jobs.iter().filter(|job| job.user == user);
        own.find(|job| job.id == id)?;
        std::fs::read(self.folder.join(format!("job-{id}"))).ok()
    }

    fn answer(&mut self, request: &Message, document: &[u8]) -> (Message, Vec<u8>) {
        let asked = request.group(OPERATION).next().cloned().unwrap_or_default();
        let kept = (request.code == GET_DOCUMENT)
            .then(|| self.document(&asked))
            .flatten();
        let alone = |code: u16| (code, Vec::new());
        let (code, groups) = match request.code {
            0x0002 => {
                let (code, job) = self.print(request, &asked, document);
                (code, vec![(JOB, job)])
            }
            0x0004 => alone(OK),
            0x0008 => {
                alone(self.change_job(&asked, &[PENDING, HELD, PROCESSING, STOPPED], CANCELED))
            }
            0x000a => (OK, self.listed_jobs(&asked)),
            0x000b => match self.printer(&asked) {
                Some(printer) => (OK, vec![(PRINTER, self.shown_printer(printer))]),
                None => alone(NOT_FOUND),
            },
            0x000c => alone(self.change_job(&asked, &[PENDING, PROCESSING], HELD)),
            0x000d => alone(self.change_job(&asked, &[HELD], PENDING)),
            0x0010 => alone(self.pause(&asked, true)),
            0x0011 => alone(self.pause(&asked, false)),
            0x4001 => (OK, vec![(PRINTER, self.shown_printer(&self.printers[0]))]),
            0x4002 => (
                OK,
                self.printers
                    .iter()
                    .map(|printer| (PRINTER, self.shown_printer(printer)))
                    .collect(),
            ),
            GET_DOCUMENT => alone(match kept {
                Some(_) => OK,
                None => FORBIDDEN,
            }),
            _ => alone(UNSUPPORTED),
        };
        let mut answer = Message::new(code, Attributes::default());
        answer.id = request.id;
        answer.groups.extend(groups);
        (answer, kept.unwrap_or_default())
    }
}

fn received(client: &mut UnixStream) -> io::Result<Vec<u8>> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        client.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let length = String::from_utf8_lossy(&head)
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: ")?.parse::<u64>().ok())
        .filter(|length| *length <= LARGEST_REQUEST)
        .ok_or_else(invalid)?;
    let mut body = Vec::new();
    client.take(length).read_to_end(&mut body)?;
    Ok(body)
}

fn serve(mut client: UnixStream, office: &Mutex<Office>) -> io::Result<()> {
    client.set_read_timeout(Some(PATIENCE))?;
    let body = received(&mut client)?;
    let (request, document) =
        Message::decode(&body).ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let (answer, kept) = office
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .answer(&request, document);
    let mut answer = answer.encode();
    answer.extend(kept);
    write!(
        client,
        "HTTP/1.0 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
        answer.len()
    )?;
    client.write_all(&answer)
}

fn main() -> io::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [socket, folder] = arguments.as_slice() else {
        return Err(io::Error::other(USAGE));
    };
    if !Path::new(socket).is_absolute() {
        return Err(io::Error::other(SOCKET_ONLY));
    }
    std::fs::create_dir_all(folder)?;
    let listener = UnixListener::bind(socket)?;
    let office = Arc::new(Mutex::new(Office {
        folder: folder.into(),
        printers: vec![colour(), plain()],
        jobs: Vec::new(),
    }));
    let ticking = office.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(TICK);
            ticking
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .tick();
        }
    });
    println!("two stand-in printers on {socket}; nothing reaches a real one");
    for client in listener.incoming() {
        let office = office.clone();
        let client = client?;
        std::thread::spawn(move || {
            if let Err(error) = serve(client, &office) {
                eprintln!("a client left: {error}");
            }
        });
    }
    Ok(())
}
