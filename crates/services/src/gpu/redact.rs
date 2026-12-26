use std::net::{IpAddr, SocketAddr};
use std::path::Path;

use ctappearance::xdg;

const HOME: &str = "/home/";
const SERIAL: &str = "serial";
const SHORTEST_WORD: usize = 2;
const SHORTEST_SERIAL: usize = 4;
const MAC_PAIRS: usize = 6;
const UUID: [usize; 5] = [8, 4, 4, 4, 12];
const UUID_LENGTH: usize = 36;
const MACHINE_ID: usize = 32;

#[derive(Default)]
pub struct Private {
    home: String,
    words: Vec<(String, &'static str)>,
}

impl Private {
    pub fn of_this_computer() -> Private {
        let read = |path: &str| super::text(Path::new(path)).unwrap_or_default();
        let uid = unsafe { libc::getuid() }.to_string();
        let passwd = read("/etc/passwd");
        let account: Vec<&str> = passwd
            .lines()
            .map(|line| line.split(':').collect::<Vec<_>>())
            .find(|fields| fields.get(2) == Some(&&*uid))
            .unwrap_or_default();
        let field = |place: usize| account.get(place).copied().unwrap_or_default().to_owned();
        let machine = read("/etc/machine-info");
        let computer = machine
            .lines()
            .find_map(|line| line.strip_prefix("PRETTY_HOSTNAME="))
            .unwrap_or_default()
            .trim_matches('"')
            .to_owned();
        let words = [
            (
                field(4).split(',').next().unwrap_or_default().to_owned(),
                "[name]",
            ),
            (field(0), "[user]"),
            (std::env::var("USER").unwrap_or_default(), "[user]"),
            (computer, "[computer]"),
            (read("/proc/sys/kernel/hostname"), "[computer]"),
            (
                crate::computer::serial_number().unwrap_or_default(),
                "[serial]",
            ),
        ];
        let home = xdg::home().unwrap_or_default();
        Private::new(&home.to_string_lossy(), words.into())
    }

    fn new(home: &str, mut words: Vec<(String, &'static str)>) -> Private {
        words.retain(|(word, _)| word.chars().count() >= SHORTEST_WORD);
        words.sort_by_key(|(word, _)| std::cmp::Reverse(word.len()));
        Private {
            home: home.to_owned(),
            words,
        }
    }

    pub fn remove_from(&self, text: &str) -> String {
        text.lines()
            .map(|line| self.line(line) + "\n")
            .collect::<String>()
    }

    fn line(&self, line: &str) -> String {
        let mut line = match self.home.len() {
            0 | 1 => line.to_owned(),
            _ => line.replace(&self.home, "~"),
        };
        line = without_homes(&line);
        for (word, instead) in &self.words {
            line = without_word(&line, word, instead);
        }
        without_numbers(&without_serials(&line))
    }
}

fn without_homes(line: &str) -> String {
    let mut parts = line.split(HOME);
    let mut kept = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let name = part
            .find(|end: char| end == '/' || end.is_whitespace() || "\"':,;)".contains(end))
            .unwrap_or(part.len());
        kept.push_str(HOME);
        kept.push_str("[user]");
        kept.push_str(&part[name..]);
    }
    kept
}

fn without_word(line: &str, word: &str, instead: &str) -> String {
    let (lower, wanted) = (line.to_lowercase(), word.to_lowercase());
    if lower.len() != line.len() {
        return line.replace(word, instead);
    }
    let is_part = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
    let mut kept = String::with_capacity(line.len());
    let mut after = 0;
    for (start, found) in lower.match_indices(&wanted) {
        let end = start + found.len();
        let (Some(before), Some(rest)) = (line.get(..start), line.get(end..)) else {
            continue;
        };
        if is_part(before.chars().next_back()) || is_part(rest.chars().next()) {
            continue;
        }
        kept.push_str(&line[after..start]);
        kept.push_str(instead);
        after = end;
    }
    kept.push_str(&line[after..]);
    kept
}

fn without_serials(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut kept = String::with_capacity(line.len());
    let mut after = 0;
    for (start, _) in lower.match_indices(SERIAL) {
        let Some(gap) = line[start..].find(['=', ':']) else {
            break;
        };
        let value = start + gap + 1;
        if value <= after || line[start..value].split_whitespace().count() > 3 {
            continue;
        }
        let quotes = line[value..].len()
            - line[value..]
                .trim_start_matches([' ', '\t', '"', '\''])
                .len();
        let value = value + quotes;
        let end = line[value..]
            .find(|end: char| end.is_whitespace() || "\"',;)".contains(end))
            .map_or(line.len(), |length| value + length);
        let serial = &line[value..end];
        if serial.len() < SHORTEST_SERIAL || !serial.bytes().any(|byte| byte.is_ascii_digit()) {
            continue;
        }
        kept.push_str(&line[after..value]);
        kept.push_str("[serial]");
        after = end;
    }
    kept.push_str(&line[after..]);
    kept
}

fn without_numbers(line: &str) -> String {
    let in_token = |letter: char| letter.is_ascii_alphanumeric() || ":.-_".contains(letter);
    let mut kept = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find(in_token) {
        let token = &rest[start..];
        let token = &token[..token
            .find(|letter| !in_token(letter))
            .unwrap_or(token.len())];
        kept.push_str(&rest[..start]);
        let bare = token.trim_end_matches([':', '.', '-', '_']);
        match number(bare) {
            Some(instead) => {
                kept.push_str(instead);
                kept.push_str(&token[bare.len()..]);
            }
            None => kept.push_str(token),
        }
        rest = &rest[start + token.len()..];
    }
    kept + rest
}

fn number(token: &str) -> Option<&'static str> {
    let hexadecimal = |part: &str| part.bytes().all(|byte| byte.is_ascii_hexdigit());
    let is_mac = [':', '-', '_'].iter().any(|separator| {
        let parts: Vec<&str> = token.split(*separator).collect();
        parts.windows(MAC_PAIRS).any(|pairs| {
            pairs
                .iter()
                .all(|pair| pair.len() == 2 && hexadecimal(pair))
        })
    });
    if is_mac {
        return Some("[mac]");
    }
    let is_ip = token.parse::<IpAddr>().is_ok()
        || token.parse::<SocketAddr>().is_ok()
        || token
            .rsplit_once(':')
            .is_some_and(|(address, _)| address.contains('.') && address.parse::<IpAddr>().is_ok());
    if is_ip && token.bytes().any(|byte| byte.is_ascii_digit()) {
        return Some("[ip]");
    }
    let is_uuid = token
        .len()
        .checked_sub(UUID_LENGTH)
        .and_then(|start| token.get(start..))
        .is_some_and(|end| {
            end.split('-').map(str::len).eq(UUID) && end.split('-').all(hexadecimal)
        });
    let has_machine_id = token
        .split([':', '.', '-', '_'])
        .any(|part| part.len() == MACHINE_ID && hexadecimal(part));
    (is_uuid || has_machine_id).then_some("[id]")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private() -> Private {
        let words = [
            ("Ana Pérez", "[name]"),
            ("ana", "[user]"),
            ("Casa-de-Ana", "[computer]"),
            ("PF3XK9ZT", "[serial]"),
        ];
        let words = words.map(|(word, instead)| (word.to_owned(), instead));
        Private::new("/home/ana", words.into())
    }

    #[test]
    fn nothing_that_names_the_person_or_the_computer_stays() {
        let cases = [
            ("open /home/ana/foto.png", "open ~/foto.png"),
            (
                "open \"/home/luis\": denied",
                "open \"/home/[user]\": denied",
            ),
            ("session of Ana (ana)", "session of [user] ([user])"),
            ("hello ANA PÉREZ.", "hello [name]."),
            ("host casa-de-ana up", "host [computer] up"),
            ("board pf3xk9zt", "board [serial]"),
            (
                "usb 1-1: SerialNumber: 60A44C41",
                "usb 1-1: SerialNumber: [serial]",
            ),
            (
                "GPU serial number = \"13229\", ok",
                "GPU serial number = \"[serial]\", ok",
            ),
            ("wlan0 3c:22:fb:0a:1b:2c up", "wlan0 [mac] up"),
            ("dev_3C_22_FB_0A_1B_2C, next", "[mac], next"),
            ("from 192.168.1.20:5900.", "from [ip]."),
            ("addr fe80::3e22:fbff:fe0a:1b2c%wlan0", "addr [ip]%wlan0"),
            ("GPU-3f2504e0-4f89-11d3-9a0c-0305e82c3301", "[id]"),
            (
                "machine-id=0123456789abcdef0123456789abcdef",
                "machine-id=[id]",
            ),
        ];
        for (line, clean) in cases {
            assert_eq!(private().line(line), clean);
        }
    }

    #[test]
    fn what_explains_the_fault_stays() {
        for line in [
            "[    3.120012] amdgpu 0000:03:00.0: amdgpu: ring gfx_0.0.0 timeout, signaled seq=12",
            "NVRM: Xid (PCI:0000:01:00): 79, GPU has fallen off the bus.",
            "2026-12-26T10:11:12.345678Z ERROR smithay::backend::drm: banana at 12:34:56",
            "Mesa 26.1.3, Vulkan 1.4.341, NVIDIA 610.43.02",
            "serial port 1 of 3",
            "",
        ] {
            assert_eq!(private().line(line), line);
        }
    }

    #[test]
    fn a_computer_that_tells_nothing_about_itself_keeps_the_text() {
        let text = "one line\nand another\n";
        assert_eq!(Private::default().remove_from(text), text);
    }
}
