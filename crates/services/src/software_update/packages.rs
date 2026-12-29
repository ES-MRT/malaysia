use std::path::{Path, PathBuf};

use super::install::Commands;
use super::{Change, Failure, GLIBC, KERNEL, MESA, NVIDIA, SYSTEMD, arch, debian, fedora, seconds};
use crate::command::on_path;
use crate::computer::{os_release_field, os_release_text};

const FAMILIES: [(&str, Family); 4] = [
    ("arch", Family::Arch),
    ("debian", Family::Debian),
    ("ubuntu", Family::Debian),
    ("fedora", Family::Fedora),
];
const ASK_RESTART: [&str; 5] = [KERNEL, NVIDIA, MESA, SYSTEMD, GLIBC];
const RESTART_MARKS: [&str; 2] = ["/system-update", "/run/reboot-required"];
const MODULES: &str = "/usr/lib/modules";
const RELEASE: &str = "/proc/sys/kernel/osrelease";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Family {
    Arch,
    Debian,
    Fedora,
}

impl Family {
    pub(super) fn here() -> Option<Family> {
        let family = Family::of(&os_release_text()?)?;
        let tool = match family {
            Family::Arch => "pacman",
            Family::Debian => "apt-get",
            Family::Fedora => "dnf5",
        };
        (on_path(tool) && !usr_is_an_image()).then_some(family)
    }

    fn of(release: &str) -> Option<Family> {
        let names = ["ID", "ID_LIKE"].map(|key| os_release_field(release, key).unwrap_or_default());
        names
            .iter()
            .flat_map(|names| names.split_whitespace())
            .find_map(|name| FAMILIES.iter().find(|(known, _)| *known == name))
            .map(|(_, family)| *family)
    }

    pub(super) fn installed(self) -> Option<PathBuf> {
        let database = match self {
            Family::Arch => "/var/lib/pacman/local",
            Family::Debian => "/var/lib/dpkg/status",
            Family::Fedora => "/usr/lib/sysimage/rpm/rpmdb.sqlite",
        };
        let changed = std::fs::metadata(database).ok()?.modified().ok()?;
        Some(format!("{database}@{}", seconds(changed)).into())
    }

    pub(super) fn changes(self) -> Result<Vec<Change>, Failure> {
        match self {
            Family::Arch => arch::changes(),
            Family::Debian => debian::changes(),
            Family::Fedora => fedora::changes(),
        }
    }

    pub(super) fn install(self) -> Commands {
        match self {
            Family::Arch => arch::install(),
            Family::Debian => debian::install(),
            Family::Fedora => fedora::install(),
        }
    }

    pub fn asks_restart(self, changes: &[Change]) -> bool {
        self == Family::Fedora
            || changes
                .iter()
                .any(|change| ASK_RESTART.contains(&change.name.as_str()))
    }
}

fn usr_is_an_image() -> bool {
    let mut told = unsafe { std::mem::zeroed::<libc::statvfs>() };
    let asked = unsafe { libc::statvfs(c"/usr".as_ptr(), &mut told) };
    asked == 0 && told.f_flag & libc::ST_RDONLY != 0
}

pub(super) fn needs_restart() -> bool {
    let running = std::fs::read_to_string(RELEASE).unwrap_or_default();
    RESTART_MARKS
        .iter()
        .any(|mark| Path::new(mark).symlink_metadata().is_ok())
        || kernel_was_replaced(Path::new(MODULES), running.trim())
}

fn kernel_was_replaced(modules: &Path, running: &str) -> bool {
    let has_kernels = std::fs::read_dir(modules).is_ok_and(|mut kernels| kernels.next().is_some());
    has_kernels && !modules.join(running).is_dir()
}

pub(super) fn common_name(name: &str, names: &[(&str, &str)]) -> String {
    names
        .iter()
        .find(|(own, _)| *own == name)
        .map_or(name, |(_, common)| common)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_is_asked_when_the_running_kernel_was_replaced_not_where_none_is_installed() {
        let modules = std::env::temp_dir().join(format!("malaysia-modules-{}", std::process::id()));
        let running = "6.6.87-microsoft-standard-WSL2";
        assert!(!kernel_was_replaced(&modules, running));
        std::fs::create_dir_all(&modules).unwrap();
        assert!(!kernel_was_replaced(&modules, running));
        std::fs::create_dir(modules.join("6.12.9-200.fc41.x86_64")).unwrap();
        assert!(!kernel_was_replaced(&modules, "6.12.9-200.fc41.x86_64"));
        assert!(kernel_was_replaced(&modules, "6.11.4-301.fc41.x86_64"));
        std::fs::remove_dir_all(&modules).unwrap();
    }

    #[test]
    fn a_distribution_belongs_to_the_family_it_names_or_says_it_is_like() {
        let of = Family::of;
        assert_eq!(of("ID=fedora\nVERSION_ID=45\n"), Some(Family::Fedora));
        assert_eq!(of("ID=ubuntu\nID_LIKE=debian\n"), Some(Family::Debian));
        assert_eq!(
            of("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n"),
            Some(Family::Debian)
        );
        assert_eq!(of("ID=endeavouros\nID_LIKE=arch\n"), Some(Family::Arch));
        assert_eq!(of("ID=nixos\n"), None);
        assert_eq!(of("ID=opensuse-tumbleweed\nID_LIKE=\"suse\"\n"), None);
    }
}
