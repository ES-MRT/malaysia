use std::path::Path;

use serde_json::{Value, json};

use super::packages::Family;
use super::{RUNNING, cache, logo, resolved};
use crate::computer::{os_release_field, os_release_text};

const FILE: &str = "restart.json";
const BOOT: &str = "/proc/sys/kernel/random/boot_id";

pub struct Finished {
    pub name: String,
    pub logo: Option<String>,
    pub date: Option<String>,
}

fn boot() -> Option<String> {
    Some(std::fs::read_to_string(BOOT).ok()?.trim().to_owned())
}

fn expected() -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(cache(FILE)?).ok()?).ok()
}

pub(super) fn expect(system: &Path, date: Option<&str>) {
    let (Some(file), Some(boot)) = (cache(FILE), boot()) else {
        return;
    };
    let expected = json!({ "boot": boot, "system": system, "date": date });
    if let Err(error) = std::fs::write(&file, expected.to_string()) {
        eprintln!("{} was not written: {error}", file.display());
    }
}

pub(super) fn forget() {
    if let Some(file) = cache(FILE) {
        let _ = std::fs::remove_file(file);
    }
}

pub(super) fn waits() -> bool {
    expected().is_some_and(|expected| expected["boot"].as_str() == boot().as_deref())
}

pub fn finished() -> Option<Finished> {
    let expected = expected()?;
    if expected["boot"].as_str() == boot().as_deref() {
        return None;
    }
    forget();
    let system = Some(Path::new(expected["system"].as_str()?));
    let updated = match Family::here() {
        Some(family) => family.installed().as_deref() != system,
        None => resolved(Path::new(RUNNING)).as_deref() == system,
    };
    let release = os_release_text().unwrap_or_default();
    updated.then(|| Finished {
        name: os_release_field(&release, "NAME").unwrap_or_default(),
        logo: logo(&release),
        date: expected["date"].as_str().map(str::to_owned),
    })
}
