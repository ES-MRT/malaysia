use std::io::Write;
use std::path::PathBuf;
use std::process::{ChildStdin, Command, ExitStatus, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use zbus::object_server::SignalEmitter;

use super::{Call, Calls, call, connection, disk_filled, tell_of_failed_recording};
use crate::shared::orders::{Recorded, SCREENSHOT};

struct Recording {
    id: u32,
    orders: ChildStdin,
    recorded: Duration,
    since: Option<Instant>,
}

static RECORDINGS: Mutex<Vec<Recording>> = Mutex::new(Vec::new());
static IDS: AtomicU32 = AtomicU32::new(0);

impl Recording {
    fn told(&self) -> Recorded {
        let running = self.since.map_or(Duration::ZERO, |since| since.elapsed());
        let recorded = (self.recorded + running).as_millis() as u64;
        (self.id, recorded, self.since.is_none())
    }

    fn pause(&mut self, paused: bool) -> std::io::Result<()> {
        match (paused, self.since) {
            (true, Some(since)) => {
                writeln!(self.orders, "pause")?;
                self.recorded += since.elapsed();
                self.since = None;
            }
            (false, None) => {
                writeln!(self.orders, "resume")?;
                self.since = Some(Instant::now());
            }
            _ => {}
        }
        Ok(())
    }
}

pub fn list() -> Vec<Recorded> {
    let recordings = RECORDINGS.lock().unwrap();
    recordings.iter().map(Recording::told).collect()
}

pub async fn pause(id: u32, paused: bool) {
    let done = {
        let mut recordings = RECORDINGS.lock().unwrap();
        let asked = recordings.iter_mut().find(|recording| recording.id == id);
        asked.map_or(Ok(()), |recording| recording.pause(paused))
    };
    if let Err(error) = done {
        eprintln!("the recording was not paused or resumed: {error}");
    }
    announce().await;
}

pub fn stop(id: u32) {
    let mut recordings = RECORDINGS.lock().unwrap();
    let asked = recordings.iter_mut().find(|recording| recording.id == id);
    let done = asked.map_or(Ok(()), |recording| writeln!(recording.orders, "stop"));
    if let Err(error) = done {
        eprintln!("the recording was not stopped: {error}");
    }
}

async fn announce() {
    let told = async {
        let emitter = SignalEmitter::new(&connection().await?, SCREENSHOT.path)?;
        Calls.recordings_changed(&emitter).await
    };
    if let Err(error) = told.await {
        eprintln!("the menu bar was not told of the recording: {error}");
    }
}

pub fn tend(mut recorder: Command, path: PathBuf) {
    match record(recorder.arg(&path)) {
        Ok(ended) if ended.success() => call(Call::Saved(path)),
        ended => {
            eprintln!("the screen was not recorded: {ended:?}");
            let exit = ended.ok().and_then(|ended| ended.code());
            tell_of_failed_recording(&path, disk_filled(exit));
        }
    }
}

fn record(recorder: &mut Command) -> std::io::Result<ExitStatus> {
    let mut recorder = recorder.stdin(Stdio::piped()).spawn()?;
    let id = IDS.fetch_add(1, Ordering::Relaxed);
    if let Some(orders) = recorder.stdin.take() {
        RECORDINGS.lock().unwrap().push(Recording {
            id,
            orders,
            recorded: Duration::ZERO,
            since: Some(Instant::now()),
        });
    }
    async_io::block_on(announce());
    let ended = recorder.wait();
    RECORDINGS
        .lock()
        .unwrap()
        .retain(|recording| recording.id != id);
    async_io::block_on(announce());
    ended
}
