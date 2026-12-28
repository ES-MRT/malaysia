use std::fs::{File, Metadata};
use std::io;
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;

use ctappearance::preferences::{Change, Setting, ValueKind, subscribe};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Logs {
    pub keep: bool,
    pub since: i64,
}

impl Logs {
    pub const DOMAIN: &str = "logs";
    pub const SESSION: &str = "session.log";

    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "keep",
            ValueKind::Switch,
            "Malaysia keeps the messages of the compositor, the shell, the wallpaper and its services, to look for a failure. Off, it keeps none.",
        ),
        Setting::new(
            "since",
            ValueKind::Integer(0, i64::MAX),
            "When the logs were turned on in Settings, in seconds since 1970; Settings writes it.",
        )
        .read_only(),
    ];

    pub fn load() -> Logs {
        crate::load(Logs::DOMAIN)
    }
}

pub struct LogOutput {
    kept: Vec<(File, RawFd)>,
    nowhere: File,
}

impl LogOutput {
    pub fn open() -> Option<LogOutput> {
        if std::env::var_os("RUST_LOG").is_some() {
            return None;
        }
        let journal = std::env::var("JOURNAL_STREAM").ok();
        let session = crate::runtime_path(Logs::SESSION).and_then(|path| path.metadata().ok());
        let session = session.as_ref().map(stream);
        let kept: Vec<_> = [io::stdout().as_fd(), io::stderr().as_fd()]
            .into_iter()
            .filter_map(|own| Some((File::from(own.try_clone_to_owned().ok()?), own.as_raw_fd())))
            .filter(|(output, _)| {
                let output = output.metadata().ok().as_ref().map(stream);
                output.is_some() && (output == journal || output == session)
            })
            .collect();
        let nowhere = File::options().write(true).open("/dev/null").ok()?;
        (!kept.is_empty()).then_some(LogOutput { kept, nowhere })
    }

    pub fn follow_setting(&self) {
        let keep = Logs::load().keep;
        for (kept, own) in &self.kept {
            if !keep {
                let _ = kept.set_len(0);
            }
            let output = if keep { kept } else { &self.nowhere };
            unsafe { libc::dup2(output.as_raw_fd(), *own) };
        }
    }
}

fn stream(file: &Metadata) -> String {
    format!("{}:{}", file.dev(), file.ino())
}

pub fn follow_logs_setting() {
    let Some(output) = LogOutput::open() else {
        return;
    };
    output.follow_setting();
    subscribe(move |change| {
        if matches!(change, Change::Keys { domain, .. } if domain == Logs::DOMAIN) {
            output.follow_setting();
        }
    });
}
