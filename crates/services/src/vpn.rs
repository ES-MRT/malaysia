use std::collections::HashMap;
use std::io::{Error, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use ctappearance::xdg::{group, key_file};
use zeroize::Zeroizing;

pub const SERVICE_PREFIX: &str = "org.freedesktop.NetworkManager.";
const FOLDERS: [&str; 2] = ["/etc/NetworkManager/VPN", "/usr/lib/NetworkManager/VPN"];
const DIALOG_FOLDERS: [&str; 4] = [
    "/usr/libexec",
    "/usr/lib/NetworkManager",
    "/usr/lib/libexec",
    "/usr/lib",
];
const MESSAGE_HINT: &str = "x-vpn-message:";
const DIALOG_GROUP: &str = "VPN Plugin UI";

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub service: String,
    dialog: Option<PathBuf>,
    draws_outside: bool,
    takes_hints: bool,
}

pub fn plugins() -> Vec<Plugin> {
    let own = std::env::var_os("NM_VPN_PLUGIN_DIR").map(PathBuf::from);
    let folders = own.into_iter().chain(FOLDERS.map(PathBuf::from));
    let mut found: Vec<Plugin> = Vec::new();
    for file in folders.flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
    {
        let plugin = std::fs::read_to_string(file.path())
            .ok()
            .and_then(|contents| plugin(&contents));
        if let Some(plugin) = plugin
            && found.iter().all(|other| other.service != plugin.service)
        {
            found.push(plugin);
        }
    }
    found
}

fn plugin(contents: &str) -> Option<Plugin> {
    let groups = key_file(contents);
    let gnome = group(&groups, "GNOME");
    let says = |key| gnome.is_some_and(|gnome| gnome.flag(key));
    Some(Plugin {
        service: group(&groups, "VPN Connection")?.get("service")?.to_owned(),
        dialog: gnome
            .and_then(|gnome| gnome.get("auth-dialog"))
            .map(PathBuf::from),
        draws_outside: says("supports-external-ui-mode"),
        takes_hints: says("supports-hints"),
    })
}

fn installed(dialog: &Path) -> Option<PathBuf> {
    std::iter::once(dialog.to_owned())
        .filter(|dialog| dialog.is_absolute())
        .chain(
            DIALOG_FOLDERS
                .iter()
                .map(|folder| Path::new(folder).join(dialog)),
        )
        .find(|dialog| dialog.is_file())
}

pub struct Asked {
    pub key: String,
    pub label: Option<String>,
    pub value: Zeroizing<String>,
    pub hidden: bool,
}

#[derive(Default)]
pub struct Question {
    pub message: Option<String>,
    pub asked: Vec<Asked>,
    pub known: HashMap<String, Zeroizing<String>>,
}

pub struct Request<'a> {
    pub uuid: &'a str,
    pub name: &'a str,
    pub service: &'a str,
    pub data: &'a HashMap<String, String>,
    pub secrets: &'a HashMap<String, Zeroizing<String>>,
    pub hints: &'a [String],
    pub again: bool,
}

pub fn question(request: &Request) -> std::io::Result<Question> {
    let plugin = plugins()
        .into_iter()
        .find(|plugin| plugin.service == request.service);
    let dialog = plugin
        .as_ref()
        .and_then(|plugin| Some((plugin, installed(plugin.dialog.as_ref()?)?)));
    let Some((plugin, dialog)) = dialog else {
        return Ok(plain_question(request));
    };
    let mut command = Command::new(dialog);
    command
        .args([
            "-u",
            request.uuid,
            "-n",
            request.name,
            "-s",
            request.service,
        ])
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if request.again {
        command.arg("-r");
    }
    if plugin.draws_outside {
        command.arg("--external-ui-mode");
    }
    if plugin.takes_hints {
        for hint in request.hints {
            command.args(["-t", hint]);
        }
    }
    let mut child = command.spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(details(request).as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Error::other("the sign-in window of the VPN was closed"));
    }
    let output = Zeroizing::new(String::from_utf8_lossy(&output.stdout).into_owned());
    Ok(match plugin.draws_outside {
        true => outside_question(&output),
        false => Question {
            known: answered(&output),
            ..Question::default()
        },
    })
}

fn plain_question(request: &Request) -> Question {
    let message = request
        .hints
        .iter()
        .find_map(|hint| hint.strip_prefix(MESSAGE_HINT));
    let mut keys: Vec<&str> = request
        .hints
        .iter()
        .map(String::as_str)
        .filter(|hint| !hint.starts_with("x-"))
        .collect();
    if keys.is_empty() {
        let missing = |key: &&str| request.again || !request.secrets.contains_key(*key);
        keys = request
            .data
            .iter()
            .filter(|(_, flags)| ["1", "2"].contains(&flags.as_str()))
            .filter_map(|(key, _)| key.strip_suffix("-flags"))
            .filter(missing)
            .collect();
        keys.sort_unstable();
    }
    if keys.is_empty() {
        keys.push("password");
    }
    Question {
        message: message.map(str::to_owned),
        asked: keys
            .into_iter()
            .map(|key| Asked {
                key: key.to_owned(),
                label: None,
                value: Zeroizing::default(),
                hidden: true,
            })
            .collect(),
        known: HashMap::new(),
    }
}

fn details(request: &Request) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::new());
    let mut add = |kind: &str, key: &str, value: &str| {
        for part in [kind, "_KEY=", key, "\n", kind, "_VAL="] {
            text.push_str(part);
        }
        for (line, value) in value.split('\n').enumerate() {
            if line > 0 {
                text.push_str("\n=");
            }
            text.push_str(value);
        }
        text.push('\n');
    };
    for (key, value) in request.data {
        add("DATA", key, value);
    }
    for (key, value) in request.secrets {
        add("SECRET", key, value);
    }
    text.push_str("DONE\n\nQUIT\n\n");
    text
}

fn outside_question(output: &str) -> Question {
    let mut question = Question::default();
    for group in key_file(output) {
        if group.name == DIALOG_GROUP {
            question.message = group.get("Description").map(unescaped);
            continue;
        }
        let value = Zeroizing::new(group.get("Value").map(unescaped).unwrap_or_default());
        match group.flag("ShouldAsk") {
            true => question.asked.push(Asked {
                label: group.get("Label").map(unescaped),
                hidden: group.flag("IsSecret") && !group.flag("ForceEcho"),
                key: group.name,
                value,
            }),
            false if !value.is_empty() => _ = question.known.insert(group.name, value),
            false => {}
        }
    }
    question
}

fn unescaped(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        text.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('s') => ' ',
                Some(other) => other,
                None => '\\',
            },
            letter => letter,
        });
    }
    text
}

fn answered(output: &str) -> HashMap<String, Zeroizing<String>> {
    let lines: Vec<&str> = output.lines().take_while(|line| !line.is_empty()).collect();
    lines
        .as_chunks()
        .0
        .iter()
        .map(|[key, value]| ((*key).to_owned(), Zeroizing::new((*value).to_owned())))
        .collect()
}

pub fn elapsed(since: SystemTime, now: SystemTime) -> String {
    let seconds = now.duration_since(since).unwrap_or_default().as_secs();
    format!(
        "{}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

pub fn import(file: &Path) -> std::io::Result<()> {
    let contents = Zeroizing::new(std::fs::read(file)?);
    let is_wireguard = String::from_utf8_lossy(&contents)
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("[Interface]"));
    let kind = if is_wireguard { "wireguard" } else { "openvpn" };
    let output = Command::new("nmcli")
        .args(["connection", "import", "type", kind, "file"])
        .arg(file)
        .output()
        .map_err(|error| Error::new(error.kind(), format!("nmcli: {error}")))?;
    match output.status.success() {
        true => Ok(()),
        false => Err(Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_says_which_window_asks_for_its_secrets() {
        let found = plugin(
            "[VPN Connection]\nname=openvpn\nservice=org.freedesktop.NetworkManager.openvpn\n\
             [GNOME]\nauth-dialog=/x/nm-openvpn-auth-dialog\nsupports-external-ui-mode=true\n",
        )
        .unwrap();
        assert_eq!(found.service, "org.freedesktop.NetworkManager.openvpn");
        assert!(found.draws_outside && !found.takes_hints);
        assert!(plugin("[GNOME]\nauth-dialog=x\n").is_none());
    }

    #[test]
    fn what_a_plugin_asks_becomes_fields_and_what_it_knows_goes_back_unasked() {
        let question = outside_question(
            "[VPN Plugin UI]\nVersion=2\nDescription=Sign in\\nto work\nTitle=Sign in\n\n\
             [password]\nValue=\nLabel=Password:\nIsSecret=true\nShouldAsk=true\n\n\
             [otp]\nValue=\nLabel=Code\nIsSecret=true\nForceEcho=true\nShouldAsk=true\n\n\
             [cert-pass]\nValue=kept\\\\\\s\nIsSecret=true\nShouldAsk=false\n",
        );
        assert_eq!(question.message.as_deref(), Some("Sign in\nto work"));
        let asked: Vec<(&str, bool)> = question
            .asked
            .iter()
            .map(|asked| (asked.key.as_str(), asked.hidden))
            .collect();
        assert_eq!(asked, [("password", true), ("otp", false)]);
        assert_eq!(question.known["cert-pass"].as_str(), "kept\\ ");
    }

    #[test]
    fn without_a_window_of_the_plugin_only_what_is_missing_is_asked() {
        let data = [("password-flags", "1"), ("otp-flags", "2"), ("port", "2")];
        let data = data
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .into();
        let secrets = HashMap::from([("password".to_owned(), Zeroizing::default())]);
        let asked = |again| -> Vec<String> {
            let question = plain_question(&Request {
                uuid: "",
                name: "",
                service: "",
                data: &data,
                secrets: &secrets,
                hints: &[],
                again,
            });
            question.asked.into_iter().map(|asked| asked.key).collect()
        };
        assert_eq!(asked(false), ["otp"]);
        assert_eq!(asked(true), ["otp", "password"]);
    }

    #[test]
    fn a_value_with_more_lines_cannot_pass_for_another_entry() {
        let request = Request {
            uuid: "",
            name: "",
            service: "",
            data: &HashMap::from([("note".to_owned(), "one\nSECRET_KEY=x".to_owned())]),
            secrets: &HashMap::new(),
            hints: &[],
            again: false,
        };
        assert_eq!(
            details(&request).as_str(),
            "DATA_KEY=note\nDATA_VAL=one\n=SECRET_KEY=x\nDONE\n\nQUIT\n\n"
        );
        assert_eq!(
            answered("password\nkept\n\n\n")["password"].as_str(),
            "kept"
        );
    }

    #[test]
    fn the_time_connected_is_told_in_hours_minutes_and_seconds() {
        let start = SystemTime::UNIX_EPOCH;
        let later = start + std::time::Duration::from_secs(3725);
        assert_eq!(elapsed(start, later), "1:02:05");
        assert_eq!(elapsed(later, start), "0:00:00");
    }
}
