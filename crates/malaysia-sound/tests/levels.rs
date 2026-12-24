use std::f32::consts::TAU;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const RATE: usize = 48000;
const TONE_SECONDS: usize = 2;
const AMPLITUDE: f32 = 0.1;
const OUTPUT: &str = "malaysia-test-output";
const METER: &str = "malaysia-test-meter";
const ENGINE: &str = "malaysia.sound-enhancements";
const ENGINE_OUTPUT: &str = "malaysia.sound-enhancements.output:output_FL";
const PATIENCE: Duration = Duration::from_secs(20);
const NULL_OUTPUT: &str = r#"context.objects = [
{ factory = adapter
args = {
factory.name = support.null-audio-sink
node.name = "malaysia-test-output"
media.class = Audio/Sink
object.linger = true
audio.position = [ FL FR ]
}
}
]
"#;
const NO_HARDWARE: &str = "wireplumber.profiles = {
main = {
hardware.audio = disabled
hardware.bluetooth = disabled
hardware.video-capture = disabled
}
}
";

struct Lab {
    folder: PathBuf,
    processes: Vec<Child>,
}

impl Drop for Lab {
    fn drop(&mut self) {
        for process in self.processes.iter_mut().rev() {
            let _ = process.kill();
            let _ = process.wait();
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

impl Lab {
    fn new() -> Lab {
        let folder = std::env::temp_dir().join(format!("malaysia-sound-{}", std::process::id()));
        for (drop_in, text) in [
            ("pipewire/pipewire.conf.d/null-output.conf", NULL_OUTPUT),
            (
                "wireplumber/wireplumber.conf.d/no-hardware.conf",
                NO_HARDWARE,
            ),
        ] {
            let drop_in = folder.join("config").join(drop_in);
            fs::create_dir_all(drop_in.parent().unwrap()).unwrap();
            fs::write(drop_in, text).unwrap();
        }
        fs::create_dir_all(folder.join("config/malaysia")).unwrap();
        fs::create_dir_all(folder.join("run")).unwrap();
        Lab {
            folder,
            processes: Vec::new(),
        }
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .env("XDG_RUNTIME_DIR", self.folder.join("run"))
            .env("XDG_CONFIG_HOME", self.folder.join("config"))
            .env("XDG_STATE_HOME", self.folder.join("state"))
            .env("XDG_DATA_HOME", self.folder.join("data"))
            .env_remove("MALAYSIA_CONFIG_DIR")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("PIPEWIRE_REMOTE")
            .env_remove("PIPEWIRE_RUNTIME_DIR")
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn start(&mut self, program: &str) {
        let process = self.command(program).stdout(Stdio::null()).spawn();
        self.processes
            .push(process.unwrap_or_else(|error| panic!("{program} did not start: {error}")));
    }

    fn says(&self, program: &str, args: &[&str], wanted: &str) -> bool {
        self.command(program)
            .args(args)
            .output()
            .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(wanted))
    }

    fn wait_until(&self, what: &str, ready: impl Fn(&Lab) -> bool) {
        let started = Instant::now();
        while !ready(self) {
            assert!(started.elapsed() < PATIENCE, "{what}");
            sleep(Duration::from_millis(100));
        }
    }

    fn links(&self, port: &str) -> bool {
        self.says("pw-link", &["--links"], port)
    }

    fn control(&self, name: &str) -> Option<f32> {
        let listed = self
            .command("pw-cli")
            .args(["enum-params", ENGINE, "Props"])
            .output()
            .ok()?;
        let listed = String::from_utf8_lossy(&listed.stdout);
        let named = format!("\"{name}\"");
        let mut lines = listed.lines().skip_while(|line| !line.contains(&named));
        lines.nth(1)?.split_whitespace().last()?.parse().ok()
    }

    fn store(&self, settings: &str) {
        let file = self.folder.join("config/malaysia/sound.domain");
        let written = file.with_extension("written");
        fs::write(&written, settings).unwrap();
        fs::rename(written, file).unwrap();
    }

    fn level(&self, hertz: f32) -> f32 {
        let tone = self.folder.join("tone.raw");
        let heard = self.folder.join("heard.raw");
        let samples: Vec<u8> = (0..RATE * TONE_SECONDS)
            .flat_map(|frame| {
                let sample = AMPLITUDE * (TAU * hertz * frame as f32 / RATE as f32).sin();
                [sample.to_le_bytes(), sample.to_le_bytes()].concat()
            })
            .collect();
        fs::write(&tone, samples).unwrap();
        let raw = ["--raw", "--format", "f32", "--rate", "48000"];
        let mut meter = self
            .command("pw-cat")
            .args(["--record", "--target", "0", "--channels", "1"])
            .args(["--properties", &format!("{{ node.name = {METER} }}")])
            .args(raw)
            .arg(&heard)
            .spawn()
            .unwrap();
        let meter_input = format!("{METER}:input_MONO");
        self.wait_until("the meter has no input port", |lab| {
            lab.says("pw-link", &["--input"], &meter_input)
        });
        let linked = self
            .command("pw-link")
            .args([&format!("{OUTPUT}:monitor_FL"), &meter_input])
            .status()
            .unwrap();
        assert!(linked.success());
        let played = self
            .command("pw-cat")
            .args(["--playback", "--channels", "2"])
            .args(raw)
            .arg(&tone)
            .status()
            .unwrap();
        assert!(played.success());
        sleep(Duration::from_millis(300));
        meter.kill().unwrap();
        meter.wait().unwrap();
        let heard: Vec<f32> = fs::read(heard)
            .unwrap()
            .as_chunks()
            .0
            .iter()
            .map(|sample| f32::from_le_bytes(*sample))
            .collect();
        let loud = |sample: &f32| sample.abs() > AMPLITUDE / 100.0;
        let first = heard.iter().position(loud).expect("the tone was not heard");
        let last = heard.iter().rposition(loud).unwrap();
        let quarter = (last - first) / 4;
        let steady = &heard[first + quarter..last - quarter];
        let power = steady.iter().map(|sample| sample * sample).sum::<f32>() / steady.len() as f32;
        10.0 * power.log10()
    }
}

#[test]
#[ignore = "needs pipewire, wireplumber and their tools on PATH"]
fn bass_treble_and_boost_raise_the_output_by_their_amount_and_off_is_as_before() {
    let mut lab = Lab::new();
    lab.start("pipewire");
    lab.wait_until("pipewire did not start", |lab| {
        lab.folder.join("run/pipewire-0").exists()
    });
    lab.start("wireplumber");
    lab.start(env!("CARGO_BIN_EXE_malaysia-sound"));
    lab.wait_until("the test output is not the default output", |lab| {
        lab.says("wpctl", &["inspect", "@DEFAULT_AUDIO_SINK@"], OUTPUT)
    });
    let off = [lab.level(100.0), lab.level(1000.0), lab.level(10000.0)];
    println!("off: {off:.2?} dB at 100 Hz, 1 kHz, 10 kHz");
    assert!(!lab.links(ENGINE_OUTPUT));

    lab.store("[enhancements]\nenabled = true\n");
    lab.wait_until("the engine did not reach the output", |lab| {
        lab.links(ENGINE_OUTPUT)
    });
    assert!(lab.says("wpctl", &["inspect", "@DEFAULT_AUDIO_SINK@"], OUTPUT));
    let flat = [lab.level(100.0), lab.level(1000.0), lab.level(10000.0)];
    println!("on and flat: {flat:.2?} dB");
    for (flat, off) in flat.iter().zip(off) {
        assert!((flat - off).abs() < 0.1);
    }

    lab.store("[enhancements]\nenabled = true\nbass = 6\n");
    lab.wait_until("bass was not applied", |lab| {
        lab.control("bassL:Gain") == Some(6.0)
    });
    let bass = [lab.level(100.0), lab.level(1000.0), lab.level(10000.0)];
    println!("bass +6: {bass:.2?} dB");
    assert!((bass[0] - off[0] - 5.6).abs() < 0.5);
    assert!((bass[1] - off[1]).abs() < 0.2);
    assert!((bass[2] - off[2]).abs() < 0.1);

    lab.store("[enhancements]\nenabled = true\ntreble = 6\n");
    lab.wait_until("treble was not applied", |lab| {
        lab.control("bassL:Gain") == Some(0.0) && lab.control("trebleR:Gain") == Some(6.0)
    });
    let treble = [lab.level(100.0), lab.level(1000.0), lab.level(10000.0)];
    println!("treble +6: {treble:.2?} dB");
    assert!((treble[0] - off[0]).abs() < 0.1);
    assert!((treble[1] - off[1]).abs() < 0.2);
    assert!((treble[2] - off[2] - 5.9).abs() < 0.5);

    lab.store("[enhancements]\nenabled = true\nboost = 150\n");
    lab.wait_until("boost was not applied", |lab| {
        lab.control("trebleR:Gain") == Some(0.0) && lab.control("effects:Boost") == Some(1.5)
    });
    let boosted = lab.level(1000.0);
    println!("boost 150 %: {boosted:.2} dB at 1 kHz");
    assert!((boosted - off[1] - 3.52).abs() < 0.2);

    lab.store("[enhancements]\nenabled = false\ntreble = 6\n");
    lab.wait_until("the engine did not leave the output", |lab| {
        !lab.links(ENGINE_OUTPUT)
    });
    let again = [lab.level(100.0), lab.level(1000.0), lab.level(10000.0)];
    println!("off again: {again:.2?} dB");
    for (again, off) in again.iter().zip(off) {
        assert!((again - off).abs() < 0.1);
    }
}
