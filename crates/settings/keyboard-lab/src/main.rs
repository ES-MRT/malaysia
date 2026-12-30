use std::error::Error;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use zbus::blocking::connection::Builder;
use zbus::interface;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

const USAGE: &str = "usage: keyboard-lab stand-in <leds folder>\nServes logind and iio-sensor-proxy on the session bus and puts a keyboard light in the folder. Reads lines from stdin: lux <number> | sleep | wake";
const SESSION_PATH: &str = "/org/freedesktop/login1/session/lab";

struct Manager;

#[interface(name = "org.freedesktop.login1.Manager")]
impl Manager {
    fn get_session(&self, _id: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(SESSION_PATH).unwrap()
    }

    fn inhibit(
        &self,
        what: &str,
        _who: &str,
        _why: &str,
        _mode: &str,
    ) -> zbus::fdo::Result<OwnedFd> {
        println!("inhibit {what}");
        let null = std::fs::File::open("/dev/null")
            .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))?;
        Ok(std::os::fd::OwnedFd::from(null).into())
    }

    #[zbus(signal)]
    async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, start: bool) -> zbus::Result<()>;
}

struct Session {
    leds: PathBuf,
}

#[interface(name = "org.freedesktop.login1.Session")]
impl Session {
    fn set_brightness(&self, subsystem: &str, name: &str, level: u32) -> zbus::fdo::Result<()> {
        println!("brightness {subsystem} {name} {level}");
        std::io::stdout().flush().ok();
        std::fs::write(
            self.leds.join(name).join("brightness"),
            format!("{level}\n"),
        )
        .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
    }

    fn set_locked_hint(&self, locked: bool) {
        println!("locked hint {locked}");
    }
}

struct SensorProxy {
    lux: f64,
}

#[interface(name = "net.hadess.SensorProxy")]
impl SensorProxy {
    #[zbus(property)]
    fn has_ambient_light(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn light_level_unit(&self) -> &str {
        "lux"
    }

    #[zbus(property)]
    fn light_level(&self) -> f64 {
        self.lux
    }

    fn claim_light(&self) {
        println!("light claimed");
    }
}

fn stand_in(leds: PathBuf) -> Result<(), Box<dyn Error>> {
    let light = leds.join(format!("lab::{}", config::KEYBOARD_LED));
    std::fs::create_dir_all(&light)?;
    std::fs::write(light.join("max_brightness"), "255\n")?;
    std::fs::write(light.join("brightness"), "128\n")?;
    let connection = Builder::session()?
        .name("org.freedesktop.login1")?
        .name("net.hadess.SensorProxy")?
        .serve_at("/org/freedesktop/login1", Manager)?
        .serve_at(SESSION_PATH, Session { leds })?
        .serve_at("/net/hadess/SensorProxy", SensorProxy { lux: 5.0 })?
        .build()?;
    println!("ready");
    std::io::stdout().flush()?;
    let server = connection.object_server();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            ["lux", lux] => {
                let sensor = server.interface::<_, SensorProxy>("/net/hadess/SensorProxy")?;
                sensor.get_mut().lux = lux.parse()?;
                zbus::block_on(sensor.get().light_level_changed(sensor.signal_emitter()))?;
            }
            [moment @ ("sleep" | "wake")] => {
                let manager = server.interface::<_, Manager>("/org/freedesktop/login1")?;
                let start = *moment == "sleep";
                zbus::block_on(Manager::prepare_for_sleep(manager.signal_emitter(), start))?;
            }
            _ => eprintln!("{USAGE}"),
        }
        println!("did {line}");
        std::io::stdout().flush()?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [command, leds] if command == "stand-in" => match stand_in(leds.into()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
