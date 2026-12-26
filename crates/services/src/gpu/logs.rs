use std::fmt::Write;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ctappearance::{civil, local_time, replace_file};

use super::libraries::{Libraries, Support};
use super::redact::Private;
use super::sensors::crash_dump;
use super::{Card, Fan, Reader, libraries};
use crate::cups::output;
use crate::groups::{can_ask_an_administrator, installed};

const JOURNAL: &str = "journalctl";
const MOST_LINES: &str = "--lines=20000";
const COMPOSITOR_LOGS: [&str; 2] = ["session.log.old", "session.log"];
const GRAPHICS_WORDS: [&str; 10] = [
    "[drm", "drm:", "amdgpu", "radeon", "i915", "xe 0000", "nvrm", "nvidia", "nouveau", "gpu",
];
const DAY: u64 = 86_400;
const FILE_MODE: u32 = 0o600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period {
    Start,
    Hour,
    Day,
}

impl Period {
    pub const ALL: [Period; 3] = [Period::Start, Period::Hour, Period::Day];

    fn argument(self) -> &'static str {
        match self {
            Period::Start => "--boot",
            Period::Hour => "--since=-1h",
            Period::Day => "--since=-24h",
        }
    }

    fn since(self, now: SystemTime) -> Option<String> {
        let length = match self {
            Period::Start => return None,
            Period::Hour => 3600,
            Period::Day => DAY,
        };
        let since = now.checked_sub(Duration::from_secs(length))?;
        let seconds = since.duration_since(UNIX_EPOCH).ok()?.as_secs();
        let (year, month, day) = civil::date(i64::try_from(seconds / DAY).ok()?);
        let (hour, minute, second) = (seconds % DAY / 3600, seconds % 3600 / 60, seconds % 60);
        Some(format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub folder: PathBuf,
    pub period: Period,
    pub kernel: bool,
    pub malaysia: bool,
    pub crash_dump: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Available {
    pub kernel: bool,
    pub crash_dump: bool,
}

pub fn available(cards: &[Card]) -> Available {
    let kernel = journal(&["_TRANSPORT=kernel", "--boot", "--lines=1"]);
    Available {
        kernel: kernel.is_ok_and(|line| !line.trim().is_empty()),
        crash_dump: can_ask_an_administrator()
            && installed("cat").is_some()
            && cards.iter().any(|card| crash_dump(card).is_some()),
    }
}

pub fn export(cards: &[Card], request: &Request) -> io::Result<PathBuf> {
    let mut report = String::new();
    for card in cards {
        section(&mut report, "Graphics card", &about(card));
    }
    if request.kernel {
        let messages = journal(&["_TRANSPORT=kernel", request.period.argument(), MOST_LINES])?;
        section(
            &mut report,
            "Kernel messages of the graphics card",
            &of_graphics(&messages, cards),
        );
    }
    if request.malaysia {
        let since = request.period.since(SystemTime::now());
        section(&mut report, "Compositor", &compositor_log(since.as_deref()));
        let programs = journal(&[
            "--user",
            "--unit=malaysia-*",
            "--unit=haibarad.service",
            request.period.argument(),
            MOST_LINES,
        ]);
        section(
            &mut report,
            "Shell, wallpaper and services",
            &programs.unwrap_or_else(|error| error.to_string()),
        );
    }
    if request.crash_dump {
        for dump in cards.iter().filter_map(crash_dump) {
            let cat = installed("cat").ok_or(io::ErrorKind::NotFound)?;
            let dump = output("pkexec", &[&cat.to_string_lossy(), &dump.to_string_lossy()])?;
            section(&mut report, "Crash dump of the graphics card", &dump);
        }
    }
    let file = request.folder.join(file_name(SystemTime::now())?);
    let report = Private::of_this_computer().remove_from(&report);
    replace_file(&file, report.as_bytes(), FILE_MODE)?;
    Ok(file)
}

fn file_name(now: SystemTime) -> io::Result<String> {
    let time = local_time(now).ok_or(io::ErrorKind::InvalidData)?;
    Ok(format!(
        "malaysia-graphics-{:04}-{:02}-{:02}-{:02}{:02}{:02}.txt",
        time.tm_year + 1900,
        time.tm_mon + 1,
        time.tm_mday,
        time.tm_hour,
        time.tm_min,
        time.tm_sec
    ))
}

fn section(report: &mut String, title: &str, text: &str) {
    let text = match text.trim_end() {
        "" => "Nothing in this period.",
        text => text,
    };
    let _ = writeln!(report, "== {title} ==\n{text}\n");
}

fn journal(arguments: &[&str]) -> io::Result<String> {
    let output = Command::new(JOURNAL)
        .args(arguments)
        .args(["--no-pager", "--quiet", "--output=short-iso"])
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()?;
    Ok(without_colors(&String::from_utf8_lossy(&output.stdout)))
}

fn of_graphics(messages: &str, cards: &[Card]) -> String {
    let own: Vec<String> = cards
        .iter()
        .flat_map(|card| [card.driver.to_lowercase(), card.id.to_lowercase()])
        .collect();
    let words = || {
        GRAPHICS_WORDS
            .into_iter()
            .chain(own.iter().map(String::as_str))
    };
    kept(messages, |line| {
        let line = line.to_lowercase();
        words().any(|word| line.contains(word))
    })
}

fn compositor_log(since: Option<&str>) -> String {
    let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return String::new();
    };
    let folder = Path::new(&folder).join("malaysia");
    let logs: String = COMPOSITOR_LOGS
        .iter()
        .filter_map(|file| std::fs::read(folder.join(file)).ok())
        .map(|log| String::from_utf8_lossy(&log).into_owned())
        .collect();
    after(&without_colors(&logs), since)
}

fn without_colors(log: &str) -> String {
    let mut parts = log.split("\x1b[");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |plain, part| {
        plain + part.split_once('m').map_or(part, |(_, text)| text)
    })
}

fn after(log: &str, since: Option<&str>) -> String {
    let Some(since) = since else {
        return log.to_owned();
    };
    let mut in_period = false;
    kept(log, |line| {
        if let Some(time) = line.get(..since.len())
            && time.as_bytes().get(10) == Some(&b'T')
        {
            in_period = time >= since;
        }
        in_period
    })
}

fn kept(text: &str, mut keep: impl FnMut(&str) -> bool) -> String {
    text.lines()
        .filter(|line| keep(line))
        .map(|line| line.to_owned() + "\n")
        .collect()
}

fn about(card: &Card) -> String {
    let libraries = libraries::read(card);
    let mut text = String::new();
    let mut fact = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            let _ = writeln!(text, "{name}: {value}");
        }
    };
    fact("Name", libraries.renderer.clone().or(card.name.clone()));
    fact("Device", Some(card.id.clone()));
    fact("Kind", Some(format!("{:?}", card.kind)));
    fact("Draws the desktop", Some(card.draws_desktop.to_string()));
    fact("Driver", Some(card.driver.clone()));
    let Libraries {
        version,
        module_is_loaded,
        kernel,
        ..
    } = &libraries;
    fact("Version", version.clone());
    fact("Kernel", kernel.clone());
    fact(
        "Kernel module",
        module_is_loaded.map(|loaded| if loaded { "loaded" } else { "built in" }.to_owned()),
    );
    fact("Vulkan", told(&libraries.vulkan));
    fact("OpenGL", told(&libraries.opengl));
    fact("Hardware video (VA-API)", told(&libraries.video));
    fact("32-bit libraries", told(&libraries.compat));
    fact("OpenCL", libraries.opencl.clone());
    let reading = Reader::new(card.clone(), false).read();
    if reading.at_rest {
        fact("State", Some("at rest".to_owned()));
        return text;
    }
    let figures = reading.figures;
    let number = |value: Option<f32>, unit: &str| value.map(|value| format!("{value:.0} {unit}"));
    fact("Usage", number(figures.usage, "%"));
    fact("Temperature", number(figures.temperature, "°C"));
    fact("Power", number(figures.power, "W"));
    fact(
        "Fan",
        figures.fan.map(|fan| match fan {
            Fan::Turns { now, .. } => format!("{now} rpm"),
            Fan::Percent(share) => format!("{share} %"),
        }),
    );
    fact("Memory", figures.memory.map(ctappearance::byte_count));
    fact(
        "Frequency",
        figures.frequency.map(|now| format!("{now} MHz")),
    );
    text
}

fn told(support: &Support) -> Option<String> {
    match support {
        Support::Found(detail) if detail.is_empty() => Some("installed".to_owned()),
        Support::Found(detail) => Some(detail.clone()),
        Support::InSoftware(version) => Some(format!("{version}, in software")),
        Support::Missing(_) => Some("missing".to_owned()),
        Support::NotAsked => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    #[test]
    fn only_the_kernel_lines_of_the_graphics_card_are_kept() {
        let tree = Tree::new();
        tree.card(0, "platform/fd900000.gpu", Some("panthor"), &[]);
        let lines = [
            "2026 pc kernel: amdgpu 0000:03:00.0: ring gfx timeout",
            "2026 pc kernel: NVRM: Xid (PCI:0000:01:00): 79",
            "2026 pc kernel: [drm] Initialized",
            "2026 pc kernel: panthor fd900000.gpu: fault",
            "2026 pc kernel: wlan0: associated",
            "2026 pc kernel: axes 0 of usb pad",
        ];
        let kept = of_graphics(&lines.join("\n"), &detect(&tree.0));
        assert_eq!(kept, lines[..4].join("\n") + "\n");
    }

    #[test]
    fn a_period_cuts_the_log_and_a_line_without_time_follows_the_one_before() {
        let log = without_colors(
            "early\n2026-12-26T09:00:00.1Z old\n  its detail\n\x1b[2m2026-12-26T10:30:00.1Z\x1b[0m new\n  backtrace 12\n",
        );
        assert_eq!(after(&log, None), log);
        assert_eq!(
            after(&log, Some("2026-12-26T10:00:00")),
            "2026-12-26T10:30:00.1Z new\n  backtrace 12\n"
        );
    }

    #[test]
    fn the_period_starts_an_hour_or_a_day_before_now() {
        let now = UNIX_EPOCH + Duration::from_secs(DAY + 1800);
        assert_eq!(
            Period::Hour.since(now).as_deref(),
            Some("1970-01-01T23:30:00")
        );
        assert_eq!(
            Period::Day.since(now).as_deref(),
            Some("1970-01-01T00:30:00")
        );
        assert_eq!(Period::Start.since(now), None);
    }
}
