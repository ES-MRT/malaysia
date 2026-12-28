use std::path::Path;

use serde_json::Value;

use crate::accounts::User;
use crate::computer::runs_nixos;

const DECLARED: &str = "var/lib/nixos/declarative-users";
const USERBORN: &str = "var/lib/userborn/previous-userborn.json";
const ACCOUNTS_DAEMON: &str = "etc/systemd/system/accounts-daemon.service.d/overrides.conf";
const FIXED_USERS: &str = "NIXOS_USERS_PURE";
const LOCALE: &str = "/etc/locale.conf";
const UNDECLARED_LOCALE: &str = "LANG=en_US.UTF-8";
const TIME_ZONE: &str = "/etc/static/localtime";
const HOME_MANAGER: &str = ".local/state/nix/profiles/home-manager";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nixos {
    pub declares_user: bool,
    pub home_manager: bool,
    pub home_manager_is_apart: bool,
    pub fixes_users: bool,
}

pub fn read(user: &User) -> Option<Nixos> {
    runs_nixos().then(|| read_in(Path::new("/"), &user.login, Path::new(&user.home)))
}

pub fn fixes_users() -> bool {
    fixes_users_in(Path::new("/"))
}

fn fixes_users_in(root: &Path) -> bool {
    std::fs::read_to_string(root.join(ACCOUNTS_DAEMON))
        .is_ok_and(|settings| settings.contains(FIXED_USERS))
}

pub fn declares_region() -> bool {
    names_a_region(&std::fs::read_to_string(LOCALE).unwrap_or_default())
}

pub fn declares_time_zone() -> bool {
    Path::new(TIME_ZONE).symlink_metadata().is_ok()
}

fn names_a_region(locale: &str) -> bool {
    locale
        .lines()
        .map(str::trim)
        .any(|line| !line.is_empty() && line != UNDECLARED_LOCALE)
}

fn read_in(root: &Path, login: &str, home: &Path) -> Nixos {
    let text = |file: &str| std::fs::read_to_string(root.join(file)).unwrap_or_default();
    let exists = |file: &Path| file.symlink_metadata().is_ok();
    let unit = format!("etc/systemd/system/home-manager-{login}.service");
    let in_the_system = exists(&root.join(unit));
    let in_the_home = exists(&home.join(HOME_MANAGER));
    Nixos {
        declares_user: text(DECLARED).split_whitespace().any(|name| name == login)
            || serde_json::from_str::<Value>(&text(USERBORN)).is_ok_and(|declared| {
                let users = declared["users"].as_array();
                users.is_some_and(|users| users.iter().any(|user| user["name"] == login))
            }),
        home_manager: in_the_system || in_the_home,
        home_manager_is_apart: in_the_home && !in_the_system,
        fixes_users: fixes_users_in(root),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_configuration_tells_its_users_its_homes_and_whether_accounts_may_be_added() {
        let root = std::env::temp_dir().join(format!("malaysia-nixos-{}", std::process::id()));
        let write = |file: &str, text: &str| {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), text).unwrap();
        };
        let home = root.join("home/ana");
        let bare = Nixos {
            declares_user: false,
            home_manager: false,
            home_manager_is_apart: false,
            fixes_users: false,
        };
        assert_eq!(read_in(&root, "ana", &home), bare);

        write(DECLARED, "root anabel nixbld1");
        assert_eq!(read_in(&root, "ana", &home), bare);
        write(DECLARED, "root ana nixbld1");
        assert!(read_in(&root, "ana", &home).declares_user);
        write(USERBORN, r#"{"users":[{"name":"luis","uid":1001}]}"#);
        assert!(read_in(&root, "luis", &home).declares_user);

        write("etc/systemd/system/home-manager-luis.service", "");
        assert!(!read_in(&root, "ana", &home).home_manager);
        assert!(read_in(&root, "luis", &home).home_manager);
        std::fs::create_dir_all(home.join(HOME_MANAGER)).unwrap();
        assert!(read_in(&root, "ana", &home).home_manager_is_apart);
        assert!(!read_in(&root, "luis", &home).home_manager_is_apart);
        write(ACCOUNTS_DAEMON, "Environment=\"NIXOS_USERS_PURE=true\"");
        assert!(read_in(&root, "ana", &home).fixes_users);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_a_locale_other_than_the_default_of_nixos_was_declared() {
        assert!(!names_a_region("LANG=en_US.UTF-8\n\n"));
        assert!(names_a_region("LANG=es_MX.UTF-8\n"));
        assert!(names_a_region("LANG=en_US.UTF-8\nLC_TIME=es_MX.UTF-8\n"));
    }
}
