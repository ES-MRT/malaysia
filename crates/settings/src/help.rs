use bk::prelude::spawn;

const GUIDE: &str = "https://github.com/ES-MRT/malaysia/blob/the-culling-branch/docs/";

const TOPICS: [(&str, &str); 49] = [
    ("wifi", "network.md#join-a-wifi-network"),
    ("bluetooth", "network.md#pair-a-bluetooth-device"),
    ("network", "network.md#change-a-connection"),
    ("vpn", "network.md#connect-a-vpn"),
    (
        "energy",
        "settings/energy-and-battery.md#change-energy-or-battery-settings",
    ),
    ("general-about", "settings/general.md#about"),
    ("general-storage", "settings/general.md#storage"),
    ("general-date-time", "settings/general.md#date--time"),
    ("general-language", "settings/general.md#language--region"),
    ("general-login-items", "settings/general.md#login-items"),
    ("general", "settings/general.md#change-general-settings"),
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
    (
        "appearance",
        "settings/appearance.md#change-appearance-settings",
    ),
    ("menubar", "menu-bar.md#choose-what-the-bar-shows"),
    (
        "desktop-dock",
        "settings/desktop-and-dock.md#change-desktop--dock-settings",
    ),
    ("wallpaper", "wallpaper.md#use-it"),
    ("graphics", "graphics.md#use-it"),
    ("displays", "displays.md#use-it"),
    (
        "screen-mirroring",
        "settings/screen-mirroring.md#mirror-a-screen",
    ),
    (
        "assistant",
        "settings/assistant.md#change-assistant-settings",
    ),
    ("haibara", "haibara.md#choose-what-it-finds"),
    (
        "notifications",
        "notifications.md#choose-what-each-app-may-do",
    ),
    ("sound-enhancements", "settings/sound.md#sound-enhancements"),
    ("sound", "settings/sound.md#change-sound-settings"),
    ("focus", "settings/focus.md#change-focus-settings"),
    (
        "screen-time",
        "settings/screen-time.md#change-screen-time-settings",
    ),
    ("lock-screen", "lock-and-login.md#lock-the-computer"),
    (
        "privacy",
        "settings/privacy-and-security.md#change-privacy--security-settings",
    ),
    (
        "password",
        "settings/password.md#change-your-password-and-fingerprints",
    ),
    (
        "users",
        "settings/users-and-groups.md#change-users--groups-settings",
    ),
    (
        "account",
        "settings/account.md#change-your-account-settings",
    ),
    ("internet-accounts", "settings/account.md#internet-accounts"),
    (
        "game-mode",
        "settings/game-mode.md#change-game-mode-settings",
    ),
    ("keyboard-dictation", "settings/keyboard.md#dictation"),
    ("keyboard", "settings/keyboard.md#change-keyboard-settings"),
    ("mouse-device", "settings/mouse.md#a-mouses-page"),
    ("mouse", "settings/mouse.md#change-mouse-settings"),
    ("trackpad", "settings/keyboard-and-pointers.md#trackpad"),
    (
        "game-controllers",
        "settings/game-controllers.md#change-game-controller-settings",
    ),
    (
        "printers",
        "settings/printers-and-scanners.md#change-printers--scanners-settings",
    ),
];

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
            Some("settings/sound.md#sound-enhancements")
        );
        assert_eq!(
            topic("account-security"),
            Some("settings/account.md#change-your-account-settings")
        );
        assert_eq!(topic("unknown"), None);
    }
}
