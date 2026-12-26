use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::Mutex;

use super::{Call, call, capture, disk_filled, listing, recorder, tell_of_failed_recording};

const SECONDS: &str = "30";

struct Kept {
    paths: ChildStdin,
    asked: Option<PathBuf>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

pub async fn keep(wanted: bool) {
    if !wanted {
        KEPT.lock().unwrap().take();
        return;
    }
    if KEPT.lock().unwrap().is_some() {
        return;
    }
    let display = match listing(String::new()).await {
        Ok((display, ..)) => display,
        Err(error) => return eprintln!("the game's display is not known: {error}"),
    };
    let started = recorder()
        .args(["--display", &display, "--replay", SECONDS])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    let mut child = match started {
        Ok(child) => child,
        Err(error) => return eprintln!("the game is not kept: {error}"),
    };
    let (Some(paths), Some(saved)) = (child.stdin.take(), child.stdout.take()) else {
        return;
    };
    *KEPT.lock().unwrap() = Some(Kept { paths, asked: None });
    std::thread::spawn(move || announce_saved(child, saved));
}

pub async fn save() {
    if KEPT.lock().unwrap().is_none() {
        return;
    }
    let named = capture("NewRecording", &())
        .await
        .and_then(|reply| reply.body().deserialize::<String>());
    let path = match named {
        Ok(path) => path,
        Err(error) => return eprintln!("the replay has no file: {error}"),
    };
    let mut kept = KEPT.lock().unwrap();
    let Some(kept) = kept.as_mut() else {
        let _ = std::fs::remove_file(path);
        return;
    };
    if let Err(error) = writeln!(kept.paths, "{path}") {
        let _ = std::fs::remove_file(path);
        return eprintln!("the replay was not asked for: {error}");
    }
    kept.asked = Some(path.into());
}

fn announce_saved(mut recorder: Child, saved: ChildStdout) {
    for path in BufReader::new(saved).lines().map_while(Result::ok) {
        if let Some(kept) = KEPT.lock().unwrap().as_mut() {
            kept.asked = None;
        }
        call(Call::Saved(path.into()));
    }
    let ended = recorder.wait();
    let failed = KEPT
        .lock()
        .unwrap()
        .take_if(|_| !matches!(&ended, Ok(ended) if ended.success()));
    if let Some(path) = failed.and_then(|kept| kept.asked) {
        eprintln!("the replay was not saved: {ended:?}");
        tell_of_failed_recording(
            &path,
            disk_filled(ended.ok().and_then(|ended| ended.code())),
        );
    }
}
