use bk::prelude::spawn;

const GUIDE: &str = "https://github.com/ES-MRT/malaysia/blob/the-culling-branch/docs/";

const TOPICS: [(&str, &str); 41] = [
    ("wifi", "network.md#join-a-wifi-network"),
    ("bluetooth", "network.md#pair-a-bluetooth-device"),
    ("network", "network.md#change-a-connection"),
    ("vpn", "network.md#connect-a-vpn"),
    ("energy", "settings.md#energy-and-battery"),
    ("general", "settings.md#general"),
    ("software-update", "software-update.md#use-it"),
    ("accessibility-zoom", "accessibility.md#zoom-the-screen"),
    (
        "accessibility-display",
        "accessibility.md#make-things-clearer",
    ),
    (
        "accessibility-text-size",
        "accessibility.md#make-things-clearer",
    ),
    (
        "accessibility-motion",
        "accessibility.md#make-things-clearer",
    ),
    (
        "accessibility-keyboard",
        "accessibility.md#press-one-key-at-a-time",
    ),
    (
        "accessibility-pointer",
        "accessibility.md#move-the-pointer-with-the-keyboard",
    ),
    (
        "accessibility-shortcut",
        "accessibility.md#turn-features-on-and-off-anywhere",
    ),
    (
        "accessibility-freedesktop",
        "portals.md#change-it-in-settings",
    ),
    ("accessibility", "accessibility.md#use-it"),
    ("appearance", "settings.md#appearance"),
    ("menubar", "settings.md#menu-bar"),
    ("desktop-dock", "settings.md#desktop--dock"),
    ("wallpaper", "wallpaper.md#use-it"),
    ("graphics", "graphics.md#use-it"),
    ("displays", "settings.md#displays"),
    ("assistant", "settings.md#assistant"),
    ("haibara", "haibara.md#choose-what-it-finds"),
    (
        "notifications",
        "notifications.md#choose-what-each-app-may-do",
    ),
    ("sound-enhancements", "settings.md#sound-enhancements"),
    ("sound", "settings.md#sound"),
    ("focus", "settings.md#focus"),
    ("screen-time", "settings.md#screen-time"),
    ("lock-screen", "lock-and-login.md#lock-the-computer"),
    ("privacy", "settings.md#privacy--security"),
    ("password", "settings.md#password"),
    ("users", "settings.md#users--groups"),
    ("account", "settings.md#your-account"),
    ("internet-accounts", "settings.md#internet-accounts"),
    ("game-mode", "settings.md#game-mode"),
    ("keyboard", INPUT),
    ("mouse", INPUT),
    ("trackpad", INPUT),
    ("game-controllers", INPUT),
    ("printers", "settings.md#printers--scanners"),
];

const INPUT: &str = "settings.md#keyboard-mouse-trackpad-and-controllers";

pub fn topic(pane: &str) -> Option<&'static str> {
    TOPICS
        .iter()
        .find(|(id, _)| {
            pane.strip_prefix(id)
                .is_some_and(|page| page.is_empty() || page.starts_with('-'))
        })
        .map(|(_, topic)| *topic)
}

pub fn open(pane: &'static str) {
    let uri = format!("{GUIDE}{}", topic(pane).unwrap_or("settings.md"));
    spawn(async move { bk::portal::open_uri(&uri, false).await });
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn anchor(heading: &str) -> String {
        heading
            .trim_start_matches('#')
            .trim()
            .to_lowercase()
            .chars()
            .filter(|letter| letter.is_alphanumeric() || [' ', '-', '_'].contains(letter))
            .map(|letter| if letter == ' ' { '-' } else { letter })
            .collect()
    }

    #[test]
    fn every_help_topic_is_a_heading_of_the_guide() {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        for (pane, topic) in TOPICS {
            let (page, heading) = topic.split_once('#').unwrap();
            let guide = std::fs::read_to_string(docs.join(page)).unwrap();
            assert!(
                guide
                    .lines()
                    .any(|line| line.starts_with('#') && anchor(line) == heading),
                "{pane}: {topic}"
            );
        }
    }

    #[test]
    fn a_page_opens_its_own_topic_or_the_one_of_its_pane() {
        assert_eq!(
            topic("sound-enhancements"),
            Some("settings.md#sound-enhancements")
        );
        assert_eq!(topic("general-storage"), Some("settings.md#general"));
        assert_eq!(topic("unknown"), None);
    }
}
