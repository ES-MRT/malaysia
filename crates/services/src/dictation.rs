use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use config::{DICTATION_MODEL_FILES, dictation_model};
use sha2::{Digest, Sha256};

use crate::command::on_path;
use crate::computer::memory_gigabytes;
use crate::volumes::space;

const PROGRAM: &str = "malaysia-dictation";
const LEAST_MEMORY_GB: u32 = 6;
const ARCHIVE: Archive = Archive {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11.tar.bz2",
    sha256: "c6bf5e0df765f9d5b43bc9e0536d4b4b3e7d40bdf5ecf13e45f134c51c05ae3a",
};
pub const DOWNLOAD_BYTES: u64 = 475_000_000;
const LARGEST_DOWNLOAD: u64 = 600_000_000;
const NEEDED_SPACE: u64 = 1_300_000_000;
const UNREACHABLE: [i32; 8] = [5, 6, 7, 18, 28, 35, 52, 56];

static BUSY: Mutex<()> = Mutex::new(());
static RUNNING: Mutex<Option<Child>> = Mutex::new(None);
static CANCELLED: AtomicBool = AtomicBool::new(false);

struct Archive {
    url: &'static str,
    sha256: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blocked {
    NotInstalled,
    LittleMemory,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Downloading(u64),
    Preparing,
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    Offline,
    NoSpace,
    Damaged,
    Cancelled,
    Told(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        match error.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Failure::NoSpace,
            _ => Failure::Told(error.to_string()),
        }
    }
}

pub fn blocked() -> Option<Blocked> {
    if !on_path(PROGRAM) {
        return Some(Blocked::NotInstalled);
    }
    memory_gigabytes()
        .is_some_and(|memory| memory < LEAST_MEMORY_GB)
        .then_some(Blocked::LittleMemory)
}

fn running() -> MutexGuard<'static, Option<Child>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn cancel() {
    CANCELLED.store(true, Ordering::Relaxed);
    if let Some(child) = running().as_mut() {
        let _ = child.kill();
    }
}

fn run(
    command: &mut Command,
    read: impl FnOnce(&mut dyn Read) -> io::Result<()>,
) -> Result<ExitStatus, Failure> {
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take();
    *running() = Some(child);
    if CANCELLED.load(Ordering::Relaxed) {
        cancel();
    }
    let heard = output.map_or(Ok(()), |mut output| read(&mut output));
    let child = running().take();
    let status = child.map(|mut child| child.wait());
    if CANCELLED.load(Ordering::Relaxed) {
        return Err(Failure::Cancelled);
    }
    heard?;
    status
        .unwrap_or_else(|| Err(io::Error::other("it is not running")))
        .map_err(Failure::from)
}

fn download(archive: &Archive, to: &Path, progress: &mut impl FnMut(Step)) -> Result<(), Failure> {
    let mut command = Command::new("curl");
    command
        .args(["--silent", "--fail", "--location", "--globoff"])
        .args(["--proto", "=https", "--connect-timeout", "10"])
        .args(["--speed-limit", "1", "--speed-time", "30"])
        .args(["--max-filesize", &LARGEST_DOWNLOAD.to_string()])
        .args(["--url", archive.url]);
    let mut file = File::create(to)?;
    let mut digest = Sha256::new();
    let mut done = 0;
    let status = run(&mut command, |sent| {
        let mut block = vec![0; 1 << 16];
        while done < LARGEST_DOWNLOAD {
            let read = sent.read(&mut block)?;
            if read == 0 {
                break;
            }
            file.write_all(&block[..read])?;
            digest.update(&block[..read]);
            done += read as u64;
            progress(Step::Downloading(done));
        }
        Ok(())
    })?;
    match status.code() {
        Some(0) => {}
        Some(code) if UNREACHABLE.contains(&code) => return Err(Failure::Offline),
        _ => return Err(Failure::Told(format!("curl: {status}"))),
    }
    let found: String = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    match found == archive.sha256 {
        true => Ok(()),
        false => Err(Failure::Damaged),
    }
}

fn unpack(archive: &Path, folder: &Path) -> Result<(), Failure> {
    let mut command = Command::new("tar");
    command
        .args(["--extract", "--bzip2", "--no-same-owner"])
        .args(["--strip-components=1", "--wildcards", "--file"])
        .arg(archive)
        .arg("--directory")
        .arg(folder)
        .args(DICTATION_MODEL_FILES.map(|file| format!("*/{file}")));
    let status = run(&mut command, |_| Ok(()))?;
    let whole = DICTATION_MODEL_FILES.iter().all(|file| {
        fs::symlink_metadata(folder.join(file)).is_ok_and(|file| file.is_file() && file.len() > 0)
    });
    match status.success() && whole {
        true => Ok(()),
        false if space(folder).is_some_and(|(_, free)| free == 0) => Err(Failure::NoSpace),
        false => Err(Failure::Damaged),
    }
}

fn install_from(
    archive: &Archive,
    model: &Path,
    mut progress: impl FnMut(Step),
) -> Result<(), Failure> {
    let partial = model.with_extension("partial");
    let _ = fs::remove_dir_all(&partial);
    let installed = (|| {
        let files = partial.join("model");
        fs::create_dir_all(&files)?;
        if space(&partial).is_some_and(|(_, free)| free < NEEDED_SPACE) {
            return Err(Failure::NoSpace);
        }
        let packed = partial.join("archive");
        download(archive, &packed, &mut progress)?;
        progress(Step::Preparing);
        unpack(&packed, &files)?;
        let _ = fs::remove_dir_all(model);
        Ok(fs::rename(files, model)?)
    })();
    let _ = fs::remove_dir_all(partial);
    installed
}

pub fn install(progress: impl FnMut(Step)) -> Result<(), Failure> {
    let _busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    CANCELLED.store(false, Ordering::Relaxed);
    let model = dictation_model().ok_or_else(|| Failure::Told("HOME is not set".to_owned()))?;
    install_from(&ARCHIVE, &model, progress)
}

pub fn delete() -> io::Result<()> {
    dictation_model().map_or(Ok(()), fs::remove_dir_all)
}

pub fn clean_up() {
    if let Ok(_idle) = BUSY.try_lock()
        && let Some(model) = dictation_model()
    {
        let _ = fs::remove_dir_all(model.with_extension("partial"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_archive_without_every_file_of_the_model_is_refused() {
        let folder = std::env::temp_dir().join(format!("dictation-{}", std::process::id()));
        let source = folder.join("source/packed");
        fs::create_dir_all(&source).unwrap();
        for file in DICTATION_MODEL_FILES {
            fs::write(source.join(file), file).unwrap();
        }
        let unpacks = |files: &[&str]| {
            let (archive, model) = (folder.join("archive"), folder.join("model"));
            let _ = fs::remove_dir_all(&model);
            fs::create_dir(&model).unwrap();
            let packed = Command::new("tar")
                .arg("-cjf")
                .arg(&archive)
                .arg("-C")
                .arg(folder.join("source"))
                .args(files.iter().map(|file| format!("packed/{file}")))
                .status();
            assert!(packed.unwrap().success());
            unpack(&archive, &model)
        };
        assert_eq!(unpacks(&DICTATION_MODEL_FILES), Ok(()));
        assert_eq!(unpacks(&DICTATION_MODEL_FILES[1..]), Err(Failure::Damaged));
        fs::remove_dir_all(folder).unwrap();
    }
}
