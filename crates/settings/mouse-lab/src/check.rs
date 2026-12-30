use std::io;
use std::path::Path;

use config::{
    BTN_EXTRA, BTN_SIDE, FreeSpin, LightColor, LightEffect, Mouse, MouseKind, Saved, StoredValue,
    apply_to_mice, ask_mouse, model_key, put_back_mouse, save_on_mice, saved_on_mouse, store_mouse,
};

use crate::hidpp::{
    BALL, BLUETOOTH, ERGONOMIC, Emulated, GAMING, Lab, NEWER, OTHER_BRAND, PROFILE, RECEIVER, RGB,
    SILENT, THREE_BUTTONS, VERTICAL, effect_of, expected_free_spin,
};

const LOGITECH: u16 = 0x046d;
const HELD: [Lab; 11] = [
    GAMING,
    ERGONOMIC,
    RECEIVER,
    BLUETOOTH,
    THREE_BUTTONS,
    OTHER_BRAND,
    SILENT,
    VERTICAL,
    BALL,
    NEWER,
    RGB,
];
const LONGEST_ASK: std::time::Duration = std::time::Duration::from_secs(1);

#[derive(Default)]
pub struct Report {
    failures: usize,
}

impl Report {
    pub fn expect(&mut self, what: &str, kept: impl std::fmt::Debug, wanted: impl std::fmt::Debug) {
        let (kept, wanted) = (format!("{kept:?}"), format!("{wanted:?}"));
        match kept == wanted {
            true => println!("ok    {what}: {kept}"),
            false => {
                self.failures += 1;
                println!("FAIL  {what}: {kept}, wanted {wanted}");
            }
        }
    }

    pub fn outcome(self) -> Result<(), String> {
        match self.failures {
            0 => Ok(()),
            failures => Err(format!("{failures} checks failed")),
        }
    }
}

pub fn choose(
    vendor: u16,
    product: u16,
    key: &str,
    value: impl Into<StoredValue>,
) -> io::Result<()> {
    store_mouse(&["models", &model_key(vendor, product), key], value)
}

pub fn hold(seconds: u64, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let _held = HELD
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
        .and_then(Report::outcome)
}

fn run(held: &Path) -> io::Result<Report> {
    let folder = std::env::temp_dir().join(format!("mouse-lab-hidpp-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    unsafe {
        std::env::set_var("MALAYSIA_CONFIG_DIR", &folder);
        std::env::set_var("XDG_STATE_HOME", folder.join("state"));
        std::env::remove_var("DBUS_SESSION_BUS_ADDRESS");
    }
    let mut report = Report::default();
    let receiver = RECEIVER.found()?;
    report.expect(
        "before asking, the receiver's keyboard and 16 buttons make a gaming mouse",
        (receiver.kind(None), receiver.buttons.len()),
        (MouseKind::Gaming, 16),
    );
    for (lab, kind) in HELD.into_iter().zip([
        MouseKind::Sides,
        MouseKind::Ergonomic,
        MouseKind::Sides,
        MouseKind::Sides,
        MouseKind::Basic,
        MouseKind::Sides,
        MouseKind::Sides,
        MouseKind::Vertical,
        MouseKind::Trackball,
        MouseKind::Sides,
        MouseKind::Sides,
    ]) {
        let before = lab.found()?;
        let mut found = before.clone();
        let started = std::time::Instant::now();
        ask_mouse(&mut found);
        let name = match lab.marketing {
            "" => before.name.as_str(),
            marketing => marketing,
        };
        report.expect(
            &format!("{} as the mouse tells it, under its own model", lab.name),
            (
                found.name.as_str(),
                &found.abilities,
                found.kind(None),
                found.paired,
                found.model_key(),
                started.elapsed() < LONGEST_ASK,
            ),
            (
                name,
                &lab.abilities(),
                kind,
                lab.slot.is_some(),
                before.model_key(),
                true,
            ),
        );
    }
    let mut three = THREE_BUTTONS.found()?;
    let announced = three.buttons.len();
    ask_mouse(&mut three);
    report.expect(
        "a 3-button mouse behind a 16-button receiver keeps none of the 16",
        (announced, three.buttons.len()),
        (16, 0),
    );
    for lab in [VERTICAL, BALL] {
        let mut found = lab.found()?;
        ask_mouse(&mut found);
        report.expect(
            &format!("{} tells its speed switch and side buttons", lab.marketing),
            (
                found.told.is_some_and(|told| told.speed_switch),
                found.buttons.contains(&BTN_SIDE) && found.buttons.contains(&BTN_EXTRA),
            ),
            (true, true),
        );
    }
    let mut quiet = SILENT.found()?;
    ask_mouse(&mut quiet);
    report.expect(
        "a mouse that does not answer keeps the kernel's buttons",
        (quiet.told.is_some(), quiet.buttons.contains(&BTN_SIDE)),
        (false, true),
    );
    let mut bluetooth = BLUETOOTH.found()?;
    ask_mouse(&mut bluetooth);
    report.expect(
        "Bluetooth is reached through its own node",
        (bluetooth.bus, bluetooth.told.is_some()),
        (5, true),
    );
    let mut receiver = RECEIVER.found()?;
    ask_mouse(&mut receiver);
    report.expect(
        "behind the receiver only the buttons the mouse lists",
        (
            &receiver.buttons,
            receiver.side_keys.as_deref(),
            receiver.sideways,
        ),
        (&vec![BTN_SIDE, BTN_EXTRA], None::<&str>, false),
    );
    let mut ergonomic = ERGONOMIC.found()?;
    ask_mouse(&mut ergonomic);
    report.expect("the thumb wheel scrolls sideways", ergonomic.sideways, true);
    apply_to_mice(true);
    report.expect(
        "nothing chosen, nothing sent",
        [
            GAMING.state(held)?.writes,
            ERGONOMIC.state(held)?.writes,
            RECEIVER.state(held)?.writes,
        ],
        [0, 0, 0],
    );

    choose(
        LOGITECH,
        GAMING.product,
        "speed-levels",
        vec![400, 1234, 3200],
    )?;
    choose(LOGITECH, GAMING.product, "speed-level", 1)?;
    choose(LOGITECH, GAMING.product, "report-rate", 500)?;
    choose(LOGITECH, GAMING.product, "light-effect", "breathe")?;
    choose(LOGITECH, GAMING.product, "light-brightness", 0.5)?;
    choose(LOGITECH, ERGONOMIC.product, "speed-level", 0)?;
    choose(LOGITECH, RECEIVER.product, "speed-levels", vec![1600])?;
    choose(LOGITECH, RECEIVER.product, "free-spin", "always")?;
    choose(LOGITECH, BLUETOOTH.product, "speed-levels", vec![2000])?;
    apply_to_mice(true);
    report.expect(
        "Bluetooth takes its speed",
        BLUETOOTH.state(held)?.dpi,
        2000,
    );
    let state = RECEIVER.state(held)?;
    report.expect(
        "the mouse in slot 2 takes speed and free spin",
        (state.dpi, state.wheel),
        (1600, expected_free_spin(FreeSpin::Always)),
    );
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
        choose(LOGITECH, ERGONOMIC.product, "free-spin", free_spin.0)?;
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
    choose(LOGITECH, GAMING.product, "lights-off-with-display", false)?;
    apply_to_mice(false);
    report.expect(
        "lights kept while the display sleeps",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Accent, LightEffect::Breathe),
    );
    choose(LOGITECH, GAMING.product, "light-color", "multicolor")?;
    apply_to_mice(true);
    report.expect(
        "multicolour cycles",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Multicolor, LightEffect::Breathe),
    );
    choose(LOGITECH, GAMING.product, "light-color", "off")?;
    apply_to_mice(true);
    report.expect(
        "lights off",
        GAMING.state(held)?.effect,
        effect_of(LightColor::Off, LightEffect::Breathe),
    );

    choose(LOGITECH, NEWER.product, "speed-levels", vec![30000])?;
    choose(LOGITECH, NEWER.product, "speed-level", 0)?;
    choose(LOGITECH, NEWER.product, "report-rate", 8000)?;
    choose(LOGITECH, NEWER.product, "save-on-mouse", true)?;
    choose(LOGITECH, RGB.product, "light-effect", "breathe")?;
    apply_to_mice(true);
    save_on_mice(true);
    let state = NEWER.state(held)?;
    report.expect(
        "extended speed and report rate, live, on a mouse whose memory is not known",
        (state.dpi, state.rate_index, state.sector_writes),
        (30000, 6, 0),
    );
    let state = RGB.state(held)?;
    report.expect(
        "RGB lights with software control",
        (state.effect, state.control),
        (effect_of(LightColor::Accent, LightEffect::Breathe), [3, 5]),
    );

    let factory = GAMING.state(held)?;
    report.expect("nothing saved without a choice", factory.sector_writes, 0);
    choose(LOGITECH, GAMING.product, "save-on-mouse", true)?;
    for _ in 0..2 {
        apply_to_mice(true);
        save_on_mice(true);
    }
    let state = GAMING.state(held)?;
    report.expect(
        "saved once: 2 ms, level 2 of 400, 1250, 3200, in the mouse's own mode",
        (
            state.sector_writes,
            &state.memory[PROFILE][..9],
            state.level,
            state.onboard_mode,
        ),
        (1, &[2, 1, 0, 0x90, 1, 0xe2, 4, 0x80, 0x0c][..], 1, 1),
    );
    let gaming = GAMING.found()?;
    report.expect(
        "the old profile can be put back",
        saved_on_mouse(&gaming),
        Saved {
            failed: false,
            can_put_back: true,
        },
    );
    put_back_mouse(&gaming)?;
    let state = GAMING.state(held)?;
    report.expect(
        "put back byte by byte, and Malaysia drives the mouse again",
        (
            state.memory == factory.memory,
            state.onboard_mode,
            state.dpi,
        ),
        (true, 2, 1250),
    );
    report.expect(
        "and saving is off",
        Mouse::load()
            .model(LOGITECH, GAMING.product)
            .is_some_and(|model| model.save_on_mouse),
        false,
    );
    let _ = std::fs::remove_dir_all(&folder);
    Ok(report)
}
