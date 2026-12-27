use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use super::Failure;

const COPIES: u64 = 103;
const BUILDS: u64 = 104;
const PROGRESS: u64 = 105;
const FEATURES: [&str; 4] = [
    "--extra-experimental-features",
    "nix-command",
    "--extra-experimental-features",
    "flakes",
];

static RUNNING: Mutex<Option<Child>> = Mutex::new(None);
static CANCELLED: AtomicBool = AtomicBool::new(false);

pub fn cancel() {
    CANCELLED.store(true, Ordering::Relaxed);
    if let Some(child) = running().as_mut() {
        let _ = child.kill();
    }
}

pub(super) fn begin() {
    CANCELLED.store(false, Ordering::Relaxed);
}

fn running() -> std::sync::MutexGuard<'static, Option<Child>> {
    RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Default)]
struct Log {
    counted: HashMap<u64, Option<(u64, u64)>>,
    error: String,
}

impl Log {
    fn read(&mut self, line: &str) -> Option<(u64, u64)> {
        let Some(event) = line.strip_prefix("@nix ") else {
            self.error = format!("{}\n{}", self.error, plain(line));
            return None;
        };
        let event: Value = serde_json::from_str(event).ok()?;
        let number = |key: &str| event.get(key).and_then(Value::as_u64);
        match event.get("action")?.as_str()? {
            "start" if matches!(number("type")?, COPIES | BUILDS) => {
                self.counted.insert(number("id")?, None);
                None
            }
            "result" if number("type")? == PROGRESS => {
                let field = |place: usize| event.get("fields")?.get(place)?.as_u64();
                let progress = (field(0)?, field(1)?);
                *self.counted.get_mut(&number("id")?)? = Some(progress);
                Some(
                    self.counted
                        .values()
                        .flatten()
                        .fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1)),
                )
            }
            "msg" if number("level")? == 0 => {
                self.error = plain(event.get("msg")?.as_str()?);
                None
            }
            _ => None,
        }
    }
}

pub(super) fn plain(text: &str) -> String {
    let mut letters = text.chars();
    let mut plain = String::new();
    while let Some(letter) = letters.next() {
        match letter {
            '\u{1b}' => {
                letters.find(char::is_ascii_alphabetic);
            }
            letter => plain.push(letter),
        }
    }
    plain
}

pub(super) fn nix(
    arguments: &[&str],
    mut progress: impl FnMut(u64, u64),
) -> Result<String, Failure> {
    let mut command = Command::new("nix");
    command
        .args(FEATURES)
        .args(arguments)
        .args(["--log-format", "internal-json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let told = |error: std::io::Error| Failure::Told(error.to_string());
    let mut child = command.spawn().map_err(told)?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    *running() = Some(child);
    if CANCELLED.load(Ordering::Relaxed) {
        cancel();
    }
    let mut log = Log::default();
    for line in BufReader::new(stderr.expect("stderr is piped")).split(b'\n') {
        let line = line.map_err(told)?;
        if let Some((done, expected)) = log.read(&String::from_utf8_lossy(&line)) {
            progress(done, expected);
        }
    }
    let mut answer = String::new();
    let read = stdout
        .expect("stdout is piped")
        .read_to_string(&mut answer)
        .map_err(told);
    let finished = running().take().map(|mut child| child.wait());
    read?;
    if CANCELLED.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    match finished {
        Some(Ok(status)) if status.success() => Ok(answer.trim().to_owned()),
        _ => Err(Failure::Told(log.error.trim().to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_and_builds_are_counted_together_and_downloads_are_not() {
        let mut log = Log::default();
        let lines = [
            r#"@nix {"action":"start","id":35,"level":0,"parent":0,"text":"","type":102}"#,
            r#"@nix {"action":"start","id":36,"level":0,"parent":0,"text":"","type":104}"#,
            r#"@nix {"action":"start","id":37,"level":0,"parent":0,"text":"","type":103}"#,
            r#"@nix {"action":"start","id":39,"level":3,"parent":38,"text":"copying","type":100}"#,
            r#"@nix {"action":"result","fields":[101,1606427],"id":35,"type":106}"#,
            r#"@nix {"action":"result","fields":[4218880,46943424,0,0],"id":39,"type":105}"#,
        ];
        assert!(lines.iter().all(|line| log.read(line).is_none()));
        let progress = r#"@nix {"action":"result","fields":[0,1,0,0],"id":36,"type":105}"#;
        assert_eq!(log.read(progress), Some((0, 1)));
        let progress = r#"@nix {"action":"result","fields":[4,6,0,0],"id":37,"type":105}"#;
        assert_eq!(log.read(progress), Some((4, 7)));
    }

    #[test]
    fn an_error_is_kept_without_its_colours() {
        let mut log = Log::default();
        log.read(r#"@nix {"action":"msg","level":1,"msg":"warning: dirty"}"#);
        log.read(
            r#"@nix {"action":"msg","level":0,"msg":"\u001b[31;1merror:\u001b[0m flake '\u001b[35;1mpath:/a\u001b[0m' does not provide attribute"}"#,
        );
        assert_eq!(
            log.error,
            "error: flake 'path:/a' does not provide attribute"
        );
    }
}
