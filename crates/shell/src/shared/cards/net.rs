use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use freya_core::prelude::*;
use services::bus::on_a_thread;

use crate::shared::feeds::clock::use_clock;

const TIMEOUT_SECONDS: &str = "20";
const CONNECT_SECONDS: &str = "5";
const LARGEST: &str = "8M";
const RETRY: Duration = Duration::from_secs(5 * 60);
const PICTURES: &str = "pictures";
pub(super) const FRESH: Duration = Duration::from_secs(30 * 60);
pub(super) const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub(super) static TERRITORY: LazyLock<String> = LazyLock::new(|| {
    ["LC_ALL", "LC_MEASUREMENT", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|locale| !locale.is_empty())
        .and_then(|locale| Some(locale.split_once('_')?.1.chars().take(2).collect()))
        .unwrap_or_default()
});

fn within(at: SystemTime, period: Duration) -> bool {
    at.elapsed().is_ok_and(|age| age < period)
}

fn is_newer(path: &Path, period: Duration) -> bool {
    fs::metadata(path)
        .and_then(|saved| saved.modified())
        .is_ok_and(|at| within(at, period))
}

fn cache() -> Option<PathBuf> {
    Some(ctappearance::xdg::cache_home()?.join("malaysia"))
}

pub(super) fn saved(file: &str) -> Option<Vec<u8>> {
    fs::read(cache()?.join(file)).ok()
}

fn download(url: &str, path: &Path) -> std::io::Result<()> {
    let partial = path.with_extension(std::process::id().to_string());
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let status = Command::new("curl")
        .args(["--silent", "--fail", "--location", "--globoff"])
        .args(["--proto", "=https", "--max-filesize", LARGEST])
        .args(["--connect-timeout", CONNECT_SECONDS])
        .args(["--max-time", TIMEOUT_SECONDS, "--output"])
        .arg(&partial)
        .args(["--url", url])
        .status()?;
    if status.success() {
        return fs::rename(partial, path);
    }
    let _ = fs::remove_file(partial);
    Err(std::io::Error::other(format!("curl: {status}")))
}

fn updated(url: &str, file: &str, fresh: Duration) -> Option<PathBuf> {
    static ASKED: LazyLock<Mutex<HashMap<String, SystemTime>>> = LazyLock::new(Mutex::default);
    let path = cache()?.join(file);
    if is_newer(&path, fresh) {
        return Some(path);
    }
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    if !is_newer(&path, fresh) && !asked.get(file).is_some_and(|&at| within(at, RETRY)) {
        asked.insert(file.to_owned(), SystemTime::now());
        if let Err(error) = download(url, &path) {
            eprintln!("{file} was not updated: {error}");
        }
    }
    Some(path)
}

pub(super) fn fetched(url: &str, file: &str, fresh: Duration) -> Option<Vec<u8>> {
    fs::read(updated(url, file, fresh)?).ok()
}

pub(super) fn picture(url: &str) -> Option<PathBuf> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    static CLEANED: Mutex<Option<SystemTime>> = Mutex::new(None);
    let folder = cache()?.join(PICTURES);
    let mut cleaned = CLEANED.lock().unwrap_or_else(PoisonError::into_inner);
    if !cleaned.is_some_and(|at| within(at, WEEK)) {
        *cleaned = Some(SystemTime::now());
        for old in super::files::entries(&folder).filter(|path| !is_newer(path, WEEK)) {
            let _ = fs::remove_file(old);
        }
    }
    drop(cleaned);
    let mut name = DefaultHasher::new();
    url.hash(&mut name);
    let file = format!("{PICTURES}/{:016x}", name.finish());
    updated(url, &file, WEEK).filter(|path| path.exists())
}

pub(super) fn use_refreshed<T: PartialEq + Send + 'static>(
    first: impl FnOnce() -> T,
    read: impl Fn() -> T + Clone + Send + 'static,
) -> (State<T>, State<u32>) {
    let clock = use_clock();
    let mut shown = use_state(first);
    let mut changes = use_state(|| 0);
    let mut reading = use_state(|| false);
    use_side_effect(move || {
        clock.read();
        let asked = *changes.read();
        if *reading.peek() {
            return;
        }
        reading.set(true);
        let answer = on_a_thread(read.clone());
        spawn(async move {
            if let Ok(answer) = answer.await {
                shown.set_if_modified(answer);
            }
            reading.set(false);
            if *changes.peek() != asked {
                *changes.write() += 1;
            }
        });
    });
    (shown, changes)
}
