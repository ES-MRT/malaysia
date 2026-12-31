use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use config::GameMode;
use zbus::object_server::SignalEmitter;

use super::{
    Call, Calls, call, capture, connection, disk_filled, recorder, tell_of_failed_recording,
};
use crate::shared::orders::SCREENSHOT;

const RETRY: Duration = Duration::from_secs(2);

struct Kept {
    turn: u32,
    paths: Option<ChildStdin>,
    asked: Option<PathBuf>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
static TURNS: AtomicU32 = AtomicU32::new(0);

fn failed(ended: &std::io::Result<ExitStatus>) -> bool {
    !matches!(ended, Ok(ended) if ended.success())
}

fn starts_again(ended: &std::io::Result<ExitStatus>, saving: bool) -> bool {
    saving || !failed(ended)
}

pub async fn keep(wanted: bool) {
    let recording = {
        let mut kept = KEPT.lock().unwrap();
        match (wanted, kept.as_ref()) {
            (false, _) => {
                kept.take();
                false
            }
            (true, Some(kept)) => kept.paths.is_some(),
            (true, None) => {
                let turn = TURNS.fetch_add(1, Ordering::Relaxed);
                *kept = Some(Kept {
                    turn,
                    paths: None,
                    asked: None,
                });
                std::thread::spawn(move || tend(turn));
                false
            }
        }
    };
    announce(recording).await;
}

pub async fn save() {
    if !KEPT
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|kept| kept.paths.is_some())
    {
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
    let Some((kept, paths)) = kept
        .as_mut()
        .and_then(|kept| Some((&mut kept.asked, kept.paths.as_mut()?)))
    else {
        let _ = std::fs::remove_file(path);
        return;
    };
    if let Err(error) = writeln!(paths, "{path}") {
        let _ = std::fs::remove_file(path);
        return eprintln!("the replay was not asked for: {error}");
    }
    *kept = Some(path.into());
}

async fn announce(recording: bool) {
    let told = async {
        let emitter = SignalEmitter::new(&connection().await?, SCREENSHOT.path)?;
        Calls::replay_kept(&emitter, recording).await
    };
    if let Err(error) = told.await {
        eprintln!("Game Mode was not told of the replay: {error}");
    }
}

fn in_turn<T>(turn: u32, change: impl FnOnce(&mut Kept) -> T) -> Option<T> {
    let mut kept = KEPT.lock().unwrap();
    kept.as_mut().filter(|kept| kept.turn == turn).map(change)
}

async fn start() -> zbus::Result<Child> {
    let display: String = capture("FocusedDisplay", &()).await?.body().deserialize()?;
    let seconds = GameMode::load().replay_seconds.to_string();
    let started = recorder()
        .args(["--display", &display, "--replay", &seconds])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn();
    Ok(started?)
}

fn tend(turn: u32) {
    let mut refused = false;
    while in_turn(turn, |_| ()).is_some() {
        match async_io::block_on(start()) {
            Ok(recorder) => {
                refused = false;
                if !record(turn, recorder) {
                    KEPT.lock().unwrap().take_if(|kept| kept.turn == turn);
                    return;
                }
            }
            Err(error) if !std::mem::replace(&mut refused, true) => {
                eprintln!("the game is not kept yet: {error}");
            }
            Err(_) => {}
        }
        std::thread::sleep(RETRY);
    }
}

fn record(turn: u32, mut recorder: Child) -> bool {
    let (paths, saved) = (recorder.stdin.take(), recorder.stdout.take());
    if in_turn(turn, |kept| kept.paths = paths).is_some() {
        async_io::block_on(announce(true));
    }
    for path in saved
        .into_iter()
        .flat_map(|saved| BufReader::new(saved).lines().map_while(Result::ok))
    {
        in_turn(turn, |kept| kept.asked = None);
        call(Call::Saved(path.into()));
    }
    let ended = recorder.wait();
    let Some(asked) = in_turn(turn, |kept| {
        kept.paths = None;
        kept.asked.take()
    }) else {
        return true;
    };
    async_io::block_on(announce(false));
    let again = starts_again(&ended, asked.is_some());
    if failed(&ended) {
        eprintln!("the replay recorder failed: {ended:?}");
    }
    if let Some(path) = asked {
        tell_of_failed_recording(
            &path,
            disk_filled(ended.ok().and_then(|ended| ended.code())),
        );
    }
    again
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::ExitStatusExt;

    use super::*;

    #[test]
    fn a_replay_starts_again_after_its_capture_is_stopped_or_a_save_fails_but_not_when_it_cannot_record()
     {
        let exit = |code: i32| Ok(ExitStatus::from_raw(code << 8));
        assert!(starts_again(&exit(0), false));
        assert!(starts_again(&exit(0), true));
        assert!(starts_again(&exit(28), true));
        assert!(!starts_again(&exit(1), false));
        assert!(!starts_again(&Err(std::io::ErrorKind::Other.into()), false));
    }
}
