use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use ctappearance::desktop_entry::DesktopEntry;
use ctappearance::xdg::parse_user_dirs;

const HOMES: [&str; 5] = ["home", "@home", "var/home", "Users", ""];
const NOBODY: [&str; 6] = [
    "Public",
    "Default",
    "Default User",
    "All Users",
    "Shared",
    "linuxbrew",
];
const NOT_A_FILE_OF_THE_PERSON: [&str; 3] =
    ["lost+found", "System Volume Information", "$RECYCLE.BIN"];
const SYSTEMS: [&str; 4] = ["", "root", "@", "@root"];
const SYSTEM_PROFILE: &str = "nix/var/nix/profiles/system";
const HOME_PROFILES: [&str; 2] = [
    ".local/state/nix/profiles/home-manager/home-path",
    ".local/state/home-manager/gcroots/current-home/home-path",
];
const APPLICATIONS: &str = "share/applications";
const HOME_MANAGER: &str = ".config/home-manager";
const OWN_NIXOS: [&str; 2] = ["nixos", ".config/nixos"];
const MOST_LINKS: usize = 40;
const MOST_LEVELS: usize = 4;
const LONGEST_NIX_FILE: u64 = 1 << 20;
const STORE_HASH: usize = 33;

pub const FOLDERS: [(&str, &str); 6] = [
    ("DOCUMENTS", "Documents"),
    ("PICTURES", "Pictures"),
    ("MUSIC", "Music"),
    ("VIDEOS", "Videos"),
    ("DESKTOP", "Desktop"),
    ("DOWNLOAD", "Downloads"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub login: String,
    pub home: PathBuf,
    pub readable: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct System {
    pub nixos: Option<PathBuf>,
    pub home_manager: Option<PathBuf>,
    pub system_apps: Vec<String>,
    pub account_apps: Vec<String>,
    pub flatpaks: Vec<(String, String)>,
}

pub fn resolve(root: &Path, path: &Path) -> Option<PathBuf> {
    let parts = |path: &Path| -> Vec<OsString> {
        path.components()
            .rev()
            .filter(|part| matches!(part, Component::Normal(_) | Component::ParentDir))
            .map(|part| part.as_os_str().to_owned())
            .collect()
    };
    let (mut left, mut at, mut links) = (parts(path), PathBuf::new(), 0);
    while let Some(part) = left.pop() {
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(part);
        let Ok(target) = std::fs::read_link(root.join(&next)) else {
            at = next;
            continue;
        };
        links += 1;
        if links > MOST_LINKS {
            return None;
        }
        if target.is_absolute() {
            at = PathBuf::new();
        }
        left.extend(parts(&target));
    }
    root.join(&at).symlink_metadata().ok().map(|_| at)
}

fn folder(root: &Path, path: impl AsRef<Path>) -> Option<PathBuf> {
    resolve(root, path.as_ref()).filter(|found| root.join(found).is_dir())
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn systems(root: &Path) -> impl Iterator<Item = &'static str> {
    let is_folder = |path: PathBuf| path.symlink_metadata().is_ok_and(|found| found.is_dir());
    SYSTEMS
        .into_iter()
        .filter(move |system| system.is_empty() || is_folder(root.join(system)))
}

fn holds_a_system(root: &Path) -> bool {
    systems(root).any(|system| folder(root, Path::new(system).join("etc")).is_some())
}

pub fn people(root: &Path) -> Vec<Person> {
    HOMES
        .iter()
        .filter(|homes| !homes.is_empty() || !holds_a_system(root))
        .filter_map(|homes| Some((homes, folder(root, homes)?)))
        .map(|(homes, inside)| {
            let is_home = |home: &Path| {
                !homes.is_empty()
                    || std::fs::read_dir(home).is_err()
                    || home.join(".config").is_dir()
            };
            names(&root.join(&inside))
                .into_iter()
                .filter(|name| {
                    !NOBODY.contains(&name.as_str())
                        && !NOT_A_FILE_OF_THE_PERSON.contains(&name.as_str())
                })
                .map(|name| (inside.join(&name), name))
                .filter(|(home, _)| {
                    let home = root.join(home);
                    home.symlink_metadata().is_ok_and(|home| home.is_dir()) && is_home(&home)
                })
                .map(|(home, login)| Person {
                    readable: std::fs::read_dir(root.join(&home)).is_ok(),
                    login,
                    home,
                })
                .collect::<Vec<_>>()
        })
        .find(|people| !people.is_empty())
        .unwrap_or_default()
}

pub fn folders_of(root: &Path, home: &Path) -> Vec<(&'static str, &'static str, PathBuf)> {
    let on_disk = Path::new("/").join(home);
    let named = std::fs::read_to_string(root.join(home).join(".config/user-dirs.dirs"));
    let named = parse_user_dirs(&named.unwrap_or_default(), &on_disk);
    FOLDERS
        .into_iter()
        .filter_map(|(kind, usual)| {
            let own = named.iter().find(|(key, _)| key == kind);
            let path = own.map_or_else(|| on_disk.join(usual), |(_, path)| path.clone());
            let found = folder(root, path).filter(|found| found != home)?;
            Some((kind, usual, found))
        })
        .collect()
}

pub fn loose(root: &Path) -> Vec<String> {
    match holds_a_system(root) {
        true => Vec::new(),
        false => names(root)
            .into_iter()
            .filter(|name| !NOT_A_FILE_OF_THE_PERSON.contains(&name.as_str()))
            .filter(|name| !root.join(name).is_symlink())
            .collect(),
    }
}

pub fn system(root: &Path, home: Option<&Path>, login: &str, languages: &[String]) -> System {
    let in_home = |path: &str| folder(root, home?.join(path));
    let has_nix = |found: &PathBuf| !nix_words(&root.join(found), 1).is_empty();
    let nixos = systems(root)
        .filter_map(|system| {
            let base = root.join(system);
            Some(Path::new(system).join(folder(&base, "etc/nixos")?))
        })
        .chain(OWN_NIXOS.iter().filter_map(|own| in_home(own)))
        .find(has_nix);
    let home_manager = in_home(HOME_MANAGER).filter(has_nix);
    let written: HashSet<String> = [&nixos, &home_manager]
        .into_iter()
        .flatten()
        .flat_map(|folder| nix_words(&root.join(folder), MOST_LEVELS))
        .collect();
    let wanted = |base: &Path, profiles: &[PathBuf]| -> Vec<String> {
        let mut found: Vec<String> = profiles
            .iter()
            .flat_map(|profile| packages(base, profile))
            .filter(|package| written.contains(package))
            .collect();
        found.sort();
        found.dedup();
        found
    };
    let base = systems(root)
        .map(|system| root.join(system))
        .find(|base| folder(base, SYSTEM_PROFILE).is_some());
    let (system_apps, account_apps) = match &base {
        Some(base) => {
            let system = Path::new(SYSTEM_PROFILE);
            let per_user = system.join("etc/profiles/per-user").join(login);
            let own = HOME_PROFILES
                .iter()
                .filter_map(|profile| Some(home?.join(profile)));
            let account: Vec<PathBuf> = std::iter::once(per_user).chain(own).collect();
            (wanted(base, &[system.join("sw")]), wanted(base, &account))
        }
        None => Default::default(),
    };
    let system_flatpaks = SYSTEMS
        .into_iter()
        .find_map(|system| folder(root, Path::new(system).join("var/lib/flatpak")));
    let mut flatpaks: Vec<(String, String)> = [system_flatpaks, in_home(".local/share/flatpak")]
        .into_iter()
        .flatten()
        .flat_map(|installation| flatpaks_in(root, &installation, languages))
        .collect();
    flatpaks.sort_by_key(|(_, name)| name.to_lowercase());
    flatpaks.dedup();
    System {
        nixos,
        home_manager,
        system_apps,
        account_apps,
        flatpaks,
    }
}

fn nix_words(folder: &Path, levels: usize) -> Vec<String> {
    let mut words = Vec::new();
    for name in names(folder) {
        let path = folder.join(&name);
        let Ok(found) = path.symlink_metadata() else {
            continue;
        };
        if found.is_dir() && levels > 1 {
            words.extend(nix_words(&path, levels - 1));
        } else if found.is_file() && found.len() < LONGEST_NIX_FILE && name.ends_with(".nix") {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            words.extend(
                text.lines()
                    .map(|line| line.split('#').next().unwrap_or_default())
                    .flat_map(|line| {
                        line.split(|letter: char| {
                            !letter.is_ascii_alphanumeric() && !"_-".contains(letter)
                        })
                    })
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    words
}

pub fn packages(root: &Path, profile: &Path) -> Vec<String> {
    let Some(applications) = folder(root, profile.join(APPLICATIONS)) else {
        return Vec::new();
    };
    names(&root.join(&applications))
        .into_iter()
        .filter(|name| name.ends_with(".desktop"))
        .filter_map(|name| resolve(root, &applications.join(name)))
        .filter_map(|entry| {
            let stored = entry.strip_prefix("nix/store").ok()?.iter().next()?;
            package(stored.to_str()?)
        })
        .collect()
}

fn package(stored: &str) -> Option<String> {
    let name = stored.get(STORE_HASH..)?;
    let version = name
        .match_indices('-')
        .find(|(at, _)| name[at + 1..].starts_with(|first: char| first.is_ascii_digit()));
    Some(name[..version.map_or(name.len(), |(at, _)| at)].to_owned())
}

fn is_app_id(id: &str) -> bool {
    id.contains('.')
        && id.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && id
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "._-".contains(letter))
}

fn flatpaks_in(root: &Path, installation: &Path, languages: &[String]) -> Vec<(String, String)> {
    names(&root.join(installation).join("app"))
        .into_iter()
        .filter(|id| is_app_id(id))
        .map(|id| {
            let exported = installation
                .join("exports")
                .join(APPLICATIONS)
                .join(format!("{id}.desktop"));
            let name = resolve(root, &exported)
                .and_then(|entry| std::fs::read_to_string(root.join(entry)).ok())
                .and_then(|text| DesktopEntry::parse(id.clone(), exported, &text, languages))
                .map_or_else(|| id.clone(), |entry| entry.name);
            (id, name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    struct Disk(PathBuf);

    impl Disk {
        fn new(name: &str) -> Disk {
            let root =
                std::env::temp_dir().join(format!("greetings-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&root).unwrap();
            Disk(root)
        }

        fn write(&self, file: &str, text: &str) {
            let file = self.0.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }

        fn link(&self, link: &str, target: &str) {
            let link = self.0.join(link);
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            symlink(target, link).unwrap();
        }
    }

    impl Drop for Disk {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn a_link_of_the_disk_never_leads_out_of_it() {
        let disk = Disk::new("links");
        disk.write("data/letters/one", "");
        disk.link("home/ana/Documents", "/data/letters");
        disk.link("home/ana/Pictures", "../../../../../etc");
        disk.link("home/ana/Music", "Music");
        let found = |path: &str| resolve(&disk.0, Path::new(path));
        assert_eq!(found("home/ana/Documents"), Some("data/letters".into()));
        assert_eq!(found("home/ana/Pictures"), None);
        assert_eq!(found("home/ana/Music"), None);
        let crafted = Disk::new("crafted");
        crafted.link("home", "/etc");
        crafted.link("outside", "/etc");
        assert!(people(&crafted.0).is_empty());
        assert!(loose(&crafted.0).is_empty());
    }

    #[test]
    fn the_people_of_a_disk_are_found_where_each_system_keeps_them() {
        let logins = |disk: &Disk| -> Vec<String> {
            people(&disk.0)
                .into_iter()
                .map(|person| person.login)
                .collect()
        };
        let disk = Disk::new("people");
        disk.write("photos/one.jpg", "");
        assert!(logins(&disk).is_empty());
        assert_eq!(loose(&disk.0), ["photos"]);
        disk.write("leo/.config/user-dirs.dirs", "");
        assert_eq!(logins(&disk), ["leo"]);
        disk.write("Users/Ana/Documents/one", "");
        disk.write("Users/Public/two", "");
        assert_eq!(logins(&disk), ["Ana"]);
        disk.write("home/ana/one", "");
        disk.write("home/lost+found/two", "");
        assert_eq!(logins(&disk), ["ana"]);
    }

    #[test]
    fn the_folders_of_a_person_keep_the_names_of_their_language() {
        let disk = Disk::new("folders");
        disk.write(
            "home/ana/.config/user-dirs.dirs",
            "XDG_DOCUMENTS_DIR=\"$HOME/Documentos\"\nXDG_MUSIC_DIR=\"$HOME/\"\n",
        );
        disk.write("home/ana/Documentos/one", "");
        disk.write("home/ana/Pictures/two", "");
        let found = folders_of(&disk.0, Path::new("home/ana"));
        assert_eq!(
            found,
            [
                ("DOCUMENTS", "Documents", "home/ana/Documentos".into()),
                ("PICTURES", "Pictures", "home/ana/Pictures".into()),
            ]
        );
    }

    #[test]
    fn only_the_apps_written_in_the_old_configuration_are_offered_and_each_where_it_was() {
        let disk = Disk::new("nixos");
        let hash = "0".repeat(STORE_HASH - 1);
        let store = |name: &str| format!("/nix/store/{hash}-{name}");
        let app = |profile: &str, name: &str, version: &str| {
            let stored = format!(
                "{}/share/applications/{name}.desktop",
                store(&format!("{name}-{version}"))
            );
            disk.write(&stored[1..], "");
            disk.link(
                &format!("{profile}/share/applications/{name}.desktop"),
                &stored,
            );
        };
        disk.write(
            "etc/nixos/configuration.nix",
            "environment.systemPackages = with pkgs; [ gimp vlc # nautilus\n ];",
        );
        disk.write(
            "home/ana/.config/home-manager/home.nix",
            "[ pkgs.telegram-desktop ]",
        );
        disk.link("nix/var/nix/profiles/system", "system-7-link");
        disk.link("nix/var/nix/profiles/system-7-link", &store("nixos-system"));
        let sw = store("system-path");
        disk.link(&format!("{}/sw", &store("nixos-system")[1..]), &sw);
        app(&sw[1..], "gimp", "2.10.38");
        app(&sw[1..], "nautilus", "46.2");
        let home = store("home-manager-generation");
        disk.link("home/ana/.local/state/nix/profiles/home-manager", &home);
        app(
            &format!("{}/home-path", &home[1..]),
            "telegram-desktop",
            "5.2.3",
        );

        disk.write("var/lib/flatpak/app/org.gimp.GIMP/current", "");
        disk.write("var/lib/flatpak/app/--bundle/current", "");
        let found = system(&disk.0, Some(Path::new("home/ana")), "ana", &[]);
        assert_eq!(found.nixos, Some("etc/nixos".into()));
        assert_eq!(
            found.home_manager,
            Some("home/ana/.config/home-manager".into())
        );
        assert_eq!(found.system_apps, ["gimp"]);
        assert_eq!(found.account_apps, ["telegram-desktop"]);
        let gimp = "org.gimp.GIMP".to_owned();
        assert_eq!(found.flatpaks, [(gimp.clone(), gimp)]);
    }
}
