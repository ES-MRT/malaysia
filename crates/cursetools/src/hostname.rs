use zbus::blocking::Connection;

use crate::bus::{call_authorized, get, properties};

pub const HOSTNAMED: &str = "org.freedesktop.hostname1";
pub const PATH: &str = "/org/freedesktop/hostname1";
const LONGEST_LABEL: usize = 63;

pub fn computer_name(bus: &Connection) -> zbus::Result<String> {
    let host = properties(bus, HOSTNAMED, PATH, HOSTNAMED)?;
    Ok(["PrettyHostname", "StaticHostname", "Hostname"]
        .iter()
        .filter_map(|key| get::<String>(&host, key))
        .find(|name| !name.is_empty())
        .unwrap_or_default())
}

pub fn set_computer_name(bus: &Connection, name: &str) -> zbus::Result<()> {
    let set = |method: &str, name: &str| {
        call_authorized::<_, ()>(bus, HOSTNAMED, PATH, HOSTNAMED, method, &(name, true))
    };
    let label = network_label(name);
    if !label.is_empty() {
        set("SetStaticHostname", &label)?;
    }
    set("SetPrettyHostname", name)
}

fn network_label(name: &str) -> String {
    let dashed: String = name
        .chars()
        .filter_map(|letter| match letter {
            letter if letter.is_ascii_alphanumeric() => Some(letter),
            ' ' | '-' | '_' | '.' => Some('-'),
            _ => None,
        })
        .collect();
    let words: Vec<&str> = dashed.split('-').filter(|word| !word.is_empty()).collect();
    let mut label = words.join("-");
    label.truncate(LONGEST_LABEL);
    label.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_name_becomes_a_valid_network_label() {
        assert_eq!(network_label("Ana’s ThinkPad L14"), "Anas-ThinkPad-L14");
        assert_eq!(network_label("  --lab_box.  "), "lab-box");
        assert_eq!(network_label("’…"), "");
        assert_eq!(network_label(&format!("{} b", "a".repeat(62))).len(), 62);
    }
}
