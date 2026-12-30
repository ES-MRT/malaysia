use std::io;
use std::path::Path;

use config::{
    FreeSpin, LightColor, LightEffect, StoredValue, apply_to_mice, model_key, store_mouse,
};

use crate::hidpp::{ERGONOMIC, Emulated, GAMING, effect_of, expected_free_spin};

const LOGITECH: u16 = 0x046d;

struct Report {
    failures: usize,
}

impl Report {
    fn expect(&mut self, what: &str, kept: impl std::fmt::Debug, wanted: impl std::fmt::Debug) {
        let (kept, wanted) = (format!("{kept:?}"), format!("{wanted:?}"));
        match kept == wanted {
            true => println!("ok    {what}: {kept}"),
            false => {
                self.failures += 1;
                println!("FAIL  {what}: {kept}, wanted {wanted}");
            }
        }
    }
}

fn choose(product: u16, key: &str, value: impl Into<StoredValue>) -> io::Result<()> {
    store_mouse(&["models", &model_key(LOGITECH, product), key], value)
}

pub fn hold(seconds: u64, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let _held = [GAMING, ERGONOMIC]
        .into_iter()
        .enumerate()
        .map(|(number, lab)| Emulated::create(lab, number, folder))
        .collect::<io::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    Ok(())
}

pub fn check(folder: &Path) -> Result<(), String> {
    run(folder)
        .map_err(|error| error.to_string())
        .and_then(|failures| match failures {
            0 => Ok(()),
            failures => Err(format!("{failures} checks failed")),
        })
}

fn run(held: &Path) -> io::Result<usize> {
    let folder = std::env::temp_dir().join(format!("mouse-lab-hidpp-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    unsafe {
        std::env::set_var("MALAYSIA_CONFIG_DIR", &folder);
        std::env::remove_var("DBUS_SESSION_BUS_ADDRESS");
    }
    let mut report = Report { failures: 0 };
    for lab in [GAMING, ERGONOMIC] {
        let found = lab.found()?;
        report.expect(
            &format!("{} abilities", lab.name),
            config::mouse_abilities(&found),
            lab.abilities(),
        );
    }
    apply_to_mice(true);
    report.expect(
        "nothing chosen, nothing sent",
        [GAMING.state(held)?.writes, ERGONOMIC.state(held)?.writes],
        [0, 0],
    );

    choose(GAMING.product, "speed-levels", vec![400, 1234, 3200])?;
    choose(GAMING.product, "speed-level", 1)?;
    choose(GAMING.product, "report-rate", 500)?;
    choose(GAMING.product, "light-effect", "breathe")?;
    choose(GAMING.product, "light-brightness", 0.5)?;
    choose(ERGONOMIC.product, "speed-level", 0)?;
    apply_to_mice(true);
    let accent = config::appearance().accent;
    let accent = [accent.r, accent.g, accent.b].map(|channel| (channel * 255.0).round() as u8);
    let state = GAMING.state(held)?;
    report.expect("gaming mouse in host mode", state.onboard_mode, 2);
    report.expect(
        "level 2 of 400, 1234, 3200 at the nearest step",
        state.dpi,
        1250,
    );
    report.expect("500 Hz is 2 ms", state.report_milliseconds, 2);
    report.expect(
        "breathing accent",
        state.effect,
        effect_of(LightColor::Accent, LightEffect::Breathe),
    );
    report.expect(
        "accent colour and half intensity",
        (&state.effect_parameters[..3], state.effect_parameters[6]),
        (&accent[..], 50),
    );
    let state = ERGONOMIC.state(held)?;
    report.expect("first default level", state.dpi, 800);
    report.expect(
        "wheel untouched until chosen",
        state.wheel,
        expected_free_spin(FreeSpin::Fast),
    );

    for free_spin in [
        ("never", FreeSpin::Never),
        ("fast", FreeSpin::Fast),
        ("always", FreeSpin::Always),
    ] {
        choose(ERGONOMIC.product, "free-spin", free_spin.0)?;
        apply_to_mice(true);
        report.expect(
            &format!("free spin {}", free_spin.0),
            ERGONOMIC.state(held)?.wheel,
            expected_free_spin(free_spin.1),
        );
    }

    apply_to_mice(false);
    report.expect(
        "lights off with the display",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Off, LightEffect::Steady),
    );
    choose(GAMING.product, "lights-off-with-display", false)?;
    apply_to_mice(false);
    report.expect(
        "lights kept while the display sleeps",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Accent, LightEffect::Breathe),
    );
    choose(GAMING.product, "light-color", "multicolor")?;
    apply_to_mice(true);
    report.expect(
        "multicolour cycles",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Multicolor, LightEffect::Breathe),
    );
    choose(GAMING.product, "light-color", "off")?;
    apply_to_mice(true);
    report.expect(
        "lights off",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Off, LightEffect::Breathe),
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(report.failures)
}
