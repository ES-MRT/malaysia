mod chain;

use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use config::{Change, Enhancements, Sound};

const WATCH: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(32);

struct Process(Child);

impl Process {
    fn start(command: &mut Command) -> Option<Process> {
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        command
            .spawn()
            .inspect_err(|error| {
                eprintln!("{:?} did not start: {error}", command.get_program());
            })
            .ok()
            .map(Process)
    }

    fn running(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Engine {
    chain: Process,
    daemon_watch: Process,
    labels: Vec<&'static str>,
    controls: String,
    surround: Option<PathBuf>,
}

fn effects_plugin() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.to_owned();
    let found = [beside.join("../lib"), beside]
        .into_iter()
        .map(|folder| folder.join("libmalaysia_effects.so"))
        .find(|file| file.exists());
    if found.is_none() {
        eprintln!("the sound engine's effects plugin is not installed beside it");
    }
    found
}

fn started(
    nodes: &[chain::Node],
    labels: Vec<&'static str>,
    controls: String,
    surround: Option<PathBuf>,
) -> Option<Engine> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("malaysia");
    let file = folder.join("sound-enhancements.conf");
    let graph = chain::config(nodes, &effects_plugin()?, surround.as_deref());
    std::fs::create_dir_all(folder)
        .and_then(|()| std::fs::write(&file, graph))
        .inspect_err(|error| eprintln!("the sound engine's graph was not written: {error}"))
        .ok()?;
    let daemon_watch = Process::start(
        Command::new("pw-metadata")
            .args(["--monitor", "--name", "settings"])
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )?;
    let chain = Process::start(Command::new("pipewire").arg("-c").arg(file))?;
    Some(Engine {
        chain,
        daemon_watch,
        labels,
        controls,
        surround,
    })
}

fn applied(controls: &str) -> bool {
    Command::new("pw-cli")
        .args(["set-param", Enhancements::NODE, "Props"])
        .arg(format!("{{ params = [ {controls}] }}"))
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success() && !output.stdout.starts_with(b"Error"))
}

fn followed(engine: Option<Engine>, settings: &Enhancements) -> Option<Engine> {
    if !settings.enabled {
        return None;
    }
    let nodes = chain::nodes(settings);
    let labels: Vec<&'static str> = nodes.iter().map(|node| node.label).collect();
    let controls = chain::controls(&nodes);
    let surround = settings
        .surround
        .then(Enhancements::surround_responses)
        .flatten();
    let kept = engine
        .filter(|engine| engine.labels == labels && engine.surround == surround)
        .and_then(|mut engine| {
            (engine.chain.running() && engine.daemon_watch.running()).then_some(engine)
        });
    let Some(mut engine) = kept else {
        return started(&nodes, labels, controls, surround);
    };
    if engine.controls != controls && applied(&controls) {
        engine.controls = controls;
    }
    Some(engine)
}

fn main() {
    config::follow_logs_setting();
    let (changed, changes) = channel();
    config::subscribe(move |change| {
        if matches!(change, Change::Keys { domain, .. } if domain == "sound") {
            let _ = changed.send(());
        }
    });
    let mut engine: Option<Engine> = None;
    let mut wait = WATCH;
    loop {
        let settings = Sound::load().enhancements;
        let before = engine.as_ref().map(|engine| engine.chain.0.id());
        engine = followed(engine, &settings);
        let kept = before.is_some() && before == engine.as_ref().map(|engine| engine.chain.0.id());
        wait = match (settings.enabled, kept) {
            (true, false) => (wait * 2).min(LONGEST_WAIT),
            _ => WATCH,
        };
        let watching = match settings.enabled {
            true => changes.recv_timeout(wait) != Err(RecvTimeoutError::Disconnected),
            false => changes.recv().is_ok(),
        };
        if !watching {
            return;
        }
        while changes.try_recv().is_ok() {}
    }
}
