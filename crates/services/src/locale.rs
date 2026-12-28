use std::process::Command;

use zbus::blocking::Connection;

use crate::bus::{call_authorized, get, properties};
use crate::timedate::clock;

const LOCALED: &str = "org.freedesktop.locale1";
const PATH: &str = "/org/freedesktop/locale1";
const ZONE_FOLDERS: [&str; 2] = ["/etc/zoneinfo", "/usr/share/zoneinfo"];
const LANGUAGE: &str = "LANG";
const FORMATS: [&str; 5] = [
    "LC_NUMERIC",
    "LC_TIME",
    "LC_MONETARY",
    "LC_PAPER",
    "LC_MEASUREMENT",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub locale: String,
    pub name: String,
}

fn output(command: &mut Command) -> String {
    command
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

pub fn installed() -> Vec<String> {
    output(Command::new("locale").arg("-a"))
        .lines()
        .filter(|locale| is_utf8(locale) && locale.contains('_'))
        .map(str::to_owned)
        .collect()
}

pub fn regions() -> Vec<Region> {
    let mut regions: Vec<Region> = installed()
        .into_iter()
        .map(|locale| Region {
            name: region_name(
                &locale,
                &output(
                    Command::new("locale")
                        .args(["country_name", "lang_name"])
                        .env("LC_ALL", &locale),
                ),
            ),
            locale,
        })
        .collect();
    regions.sort_by_key(|region| region.name.to_lowercase());
    regions
}

fn is_utf8(locale: &str) -> bool {
    let locale = locale.to_ascii_lowercase();
    locale.contains("utf8") || locale.contains("utf-8")
}

fn region_name(locale: &str, described: &str) -> String {
    let mut lines = described.lines().map(str::trim);
    match (lines.next(), lines.next()) {
        (Some(country), Some(language)) if !country.is_empty() && !language.is_empty() => {
            format!("{country} ({language})")
        }
        (Some(country), _) if !country.is_empty() => country.to_owned(),
        _ => locale.to_owned(),
    }
}

fn same_locale(one: &str, other: &str) -> bool {
    let plain = |locale: &str| locale.to_ascii_lowercase().replace("utf-8", "utf8");
    plain(one) == plain(other)
}

fn country_of<'a>(countries: &'a str, zone: &str) -> Option<&'a str> {
    countries
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut fields = line.split('\t');
            let country = fields.next()?;
            (fields.nth(1)? == zone).then_some(country)
        })
}

pub fn country_of_time_zone(bus: &Connection) -> Option<String> {
    let zone = clock(bus).ok()?.zone;
    let countries = std::env::var("TZDIR")
        .into_iter()
        .chain(ZONE_FOLDERS.map(str::to_owned))
        .find_map(|folder| std::fs::read_to_string(format!("{folder}/zone.tab")).ok())?;
    country_of(&countries, &zone).map(str::to_owned)
}

pub fn region_in(regions: &[Region], language: &str, country: &str) -> Option<usize> {
    let matching = |part: String| {
        regions
            .iter()
            .position(|region| region.locale.contains(&part))
    };
    matching(format!("{language}_{country}")).or_else(|| matching(format!("_{country}")))
}

fn variables(bus: &Connection) -> zbus::Result<Vec<String>> {
    Ok(get(&properties(bus, LOCALED, PATH, LOCALED)?, "Locale").unwrap_or_default())
}

pub fn current_region(bus: &Connection, regions: &[Region]) -> zbus::Result<Option<usize>> {
    let variables = variables(bus)?;
    let current = region_of(&variables);
    Ok(current.and_then(|current| {
        regions
            .iter()
            .position(|region| same_locale(&region.locale, current))
    }))
}

fn region_of(variables: &[String]) -> Option<&str> {
    let value = |name: &str| {
        variables
            .iter()
            .find_map(|variable| variable.strip_prefix(name)?.strip_prefix('='))
    };
    value("LC_TIME").or_else(|| value(LANGUAGE))
}

pub fn set_region(bus: &Connection, locale: &str) -> zbus::Result<()> {
    let variables = with_region(variables(bus)?, locale);
    call_authorized(bus, LOCALED, PATH, LOCALED, "SetLocale", &(variables, true))
}

pub fn set_keyboard(bus: &Connection, layout: &str, variant: &str) -> zbus::Result<()> {
    call_authorized(
        bus,
        LOCALED,
        PATH,
        LOCALED,
        "SetX11Keyboard",
        &(layout, "", variant, "", true, true),
    )
}

fn with_region(variables: Vec<String>, locale: &str) -> Vec<String> {
    let is_format = |variable: &String| {
        FORMATS
            .iter()
            .any(|format| variable.split('=').next() == Some(*format))
    };
    variables
        .into_iter()
        .filter(|variable| !is_format(variable))
        .chain(FORMATS.iter().map(|format| format!("{format}={locale}")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_region_changes_the_formats_and_keeps_the_language() {
        let before = vec![
            "LANG=en_US.UTF-8".to_owned(),
            "LC_TIME=en_GB.UTF-8".to_owned(),
            "LC_MESSAGES=es_ES.UTF-8".to_owned(),
        ];
        assert_eq!(region_of(&before), Some("en_GB.UTF-8"));
        assert_eq!(region_of(&before[..1]), Some("en_US.UTF-8"));
        let after = with_region(before, "es_DO.utf8");
        assert_eq!(region_of(&after), Some("es_DO.utf8"));
        assert_eq!(after.len(), 2 + FORMATS.len());
        assert!(after.contains(&"LC_MESSAGES=es_ES.UTF-8".to_owned()));
        assert!(same_locale("es_DO.utf8", "es_DO.UTF-8"));
    }

    #[test]
    fn a_region_without_a_country_name_shows_its_locale() {
        assert_eq!(
            region_name("es_DO.utf8", "República Dominicana\nespañol\n"),
            "República Dominicana (español)"
        );
        assert_eq!(region_name("eo.utf8", "\n\n"), "eo.utf8");
        assert_eq!(region_name("eo.utf8", ""), "eo.utf8");
    }

    #[test]
    fn the_time_zone_gives_the_country_and_the_language_chooses_its_region() {
        let countries = "# code\tplace\tzone\nES\t+4024-00341\tEurope/Madrid\tmainland\nMX\t+1924-09909\tAmerica/Mexico_City\n";
        assert_eq!(country_of(countries, "America/Mexico_City"), Some("MX"));
        assert_eq!(country_of(countries, "Europe/Madrid"), Some("ES"));
        assert_eq!(country_of(countries, "UTC"), None);
        let regions = ["en_US.utf8", "es_US.utf8", "es_MX.utf8"].map(|locale| Region {
            locale: locale.to_owned(),
            name: String::new(),
        });
        assert_eq!(region_in(&regions, "es", "US"), Some(1));
        assert_eq!(region_in(&regions, "en", "MX"), Some(2));
        assert_eq!(region_in(&regions, "es", "ES"), None);
    }
}
