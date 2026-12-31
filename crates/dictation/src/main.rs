mod engine;

use std::error::Error;
use std::io::{self, BufRead, Read, Write};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use config::{Keyboard, NO_MICROPHONE, dictation_model, has_dictation_model, heard_language};
use dictation::Script;

use engine::Engine;

const RATE: usize = 16_000;
const BLOCK: usize = RATE / 50;
const SILENCE_BEFORE: usize = RATE / 2;
const SILENCE_AFTER: usize = RATE * 4 / 5;
const LONGEST_SILENCE: usize = 30 * RATE;
const DEFAULT_MICROPHONE: &str = "@DEFAULT_SOURCE@";

type Samples = Vec<f32>;

fn main() -> Result<(), Box<dyn Error>> {
    let model = dictation_model()
        .filter(|_| has_dictation_model())
        .ok_or("the model is not installed")?;
    let keyboard = Keyboard::load();
    if !has_microphone(&keyboard.dictation_microphone) {
        std::process::exit(NO_MICROPHONE);
    }
    let heard = listen(&keyboard.dictation_microphone)?;
    let engine = Engine::load(&model, heard_language(&keyboard.dictation_languages), RATE)?;
    let mut script = Script::new(keyboard.dictation_punctuation);
    engine.hear(&[0.0; SILENCE_BEFORE]);
    let mut quiet = 0;
    while quiet < LONGEST_SILENCE
        && let Ok(samples) = heard.recv()
    {
        quiet = match write(&script.follow(&engine.hear(&samples)))? {
            true => 0,
            false => quiet + samples.len(),
        };
    }
    drop(heard);
    engine.hear(&[0.0; SILENCE_AFTER]);
    write(&script.follow(&engine.finish()))?;
    write(&script.closing_mark().map(String::from).unwrap_or_default())?;
    Ok(())
}

fn write(text: &str) -> io::Result<bool> {
    if !text.is_empty() {
        writeln!(io::stdout(), "{text}")?;
    }
    Ok(!text.is_empty())
}

fn has_microphone(chosen: &str) -> bool {
    let sources = Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
        .map(|listed| String::from_utf8_lossy(&listed.stdout).into_owned());
    sources.is_ok_and(|sources| {
        sources
            .lines()
            .filter_map(|source| source.split('\t').nth(1))
            .any(|name| !name.ends_with(".monitor") && (chosen.is_empty() || name == chosen))
    })
}

fn listen(microphone: &str) -> io::Result<Receiver<Samples>> {
    let microphone = match microphone {
        "" => DEFAULT_MICROPHONE,
        chosen => chosen,
    };
    let mut parec = Command::new("parec")
        .args(["--format=s16le", "--channels=1", "--latency-msec=20"])
        .arg(format!("--rate={RATE}"))
        .arg(format!("--device={microphone}"))
        .arg("--client-name=malaysia-dictation")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let (sender, heard) = channel();
    let sound = parec.stdout.take();
    thread::spawn(move || sound.map(|sound| record(sound, &sender)));
    thread::spawn(move || {
        let told_to_finish = io::stdin()
            .lock()
            .read_line(&mut String::new())
            .is_ok_and(|read| read > 0);
        let _ = parec.kill();
        let _ = parec.wait();
        if !told_to_finish {
            std::process::exit(0);
        }
    });
    Ok(heard)
}

fn record(mut sound: ChildStdout, heard: &Sender<Samples>) {
    let mut block = [0; 2 * BLOCK];
    while sound.read_exact(&mut block).is_ok() {
        let samples = block
            .as_chunks()
            .0
            .iter()
            .map(|&sample| f32::from(i16::from_le_bytes(sample)) / 32_768.0)
            .collect();
        if heard.send(samples).is_err() {
            return;
        }
    }
}
