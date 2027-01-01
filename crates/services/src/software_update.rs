mod arch;
mod build;
mod changes;
mod debian;
mod fedora;
mod flatpak;
mod inputs;
mod install;
mod packages;
mod restart;
mod snap;

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use config::SoftwareUpdate;
use futures_channel::mpsc::UnboundedSender;
use serde_json::{Value, json};

pub use build::cancel;
pub use changes::{Change, GLIBC, KERNEL, MESA, NVIDIA, SYSTEMD};
pub use flatpak::{install_apps, is_installed as has_flatpak, keep_updated};
pub use packages::Family;
pub use restart::{Finished, finished};

use crate::bus::Feed;
use crate::command::output;
use crate::computer::{os_release_field, os_release_text};
use crate::firewall;
use inputs::{Input, Inputs, channel_name, of_lock, published};

const PROFILES: &str = "/nix/var/nix/profiles";
const PROFILE: &str = "/nix/var/nix/profiles/system";
const RUNNING: &str = "/run/current-system";
const NIXOS: &str = "/etc/nixos";
const CHANNEL: &str = "/nix/var/nix/profiles/per-user/root/channels/nixos";
const TIMER: &str = "nixos-upgrade.timer";
const NO_SPACE: [&str; 5] = [
    "No space left on device",
    "enough free space",
    "enough free disk space",
    "enough disk space",
    "more space on the",
];
const NO_NETWORK: [&str; 3] = ["resolve host", "Could not resolve", "failure resolving"];
const ARCH_NEWS: &str = "https://archlinux.org/news/";
const INSTALLING: &str = "installing";
const INSTALLING_LOCK: &str = "installing-lock";
const CHECK_AGAIN: i64 = 60 * 60;
const WATCH: Duration = Duration::from_secs(2);

static ORDERS: LazyLock<(Sender<Order>, Mutex<Receiver<Order>>)> = LazyLock::new(|| {
    let (sender, orders) = channel();
    (sender, Mutex::new(orders))
});

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Open,
    Check,
    Prepare,
    Install,
    GoBack(u32),
    UpdateApps(Store),
    Tonight,
    NotTonight,
    SnapsUpdateThemselves(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Store {
    Flatpak,
    Snap,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Blocked {
    Held,
    Running,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub id: String,
    pub name: String,
    pub version: String,
    pub bytes: u64,
    pub blocked: Option<Blocked>,
}

pub type Updates = Option<Result<Vec<Update>, Failure>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Source {
    Flake {
        folder: PathBuf,
        configuration: Option<String>,
        belongs_to_root: bool,
    },
    Channel,
    Packages(Family),
    Unknown,
    #[default]
    Elsewhere,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Idle,
    Checking,
    Preparing {
        done: u64,
        expected: u64,
    },
    Installing,
    UpdatingApps(Store),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Offline,
    Unanswered,
    NotAuthorized,
    NoSpace,
    Missing(&'static str),
    SeveralConfigurations,
    Cancelled,
    Told(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Generation {
    pub number: u32,
    pub installed: i64,
    pub version: String,
    pub kernel: String,
    pub current: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub name: String,
    pub version: String,
    pub logo: Option<String>,
    pub home: Option<String>,
    pub source: Source,
    pub branch: Option<String>,
    pub installed: Option<i64>,
    pub checked: Option<i64>,
    pub newer: Vec<String>,
    pub unknown: Vec<String>,
    pub date: Option<String>,
    pub prepared: Option<String>,
    pub changes: Vec<Change>,
    pub needs_restart: bool,
    pub generations: Vec<Generation>,
    pub installs_itself: bool,
    pub tonight: bool,
    pub outdated_night: bool,
    pub failed_night: Option<String>,
    pub flatpaks: Updates,
    pub snaps: Updates,
    pub snaps_update_themselves: Option<bool>,
    pub step: Step,
    pub failure: Option<Failure>,
    pub orders_done: u32,
}

pub fn order(order: Order) {
    let _ = ORDERS.0.send(order);
}

fn logo(release: &str) -> Option<String> {
    os_release_field(release, "LOGO")
        .or_else(|| Some(format!("emblem-{}", os_release_field(release, "ID")?)))
}

pub fn update_waiting() -> bool {
    Kept::current().is_some_and(|kept| !kept.newer.is_empty())
}

pub fn follow(sender: UnboundedSender<Feed<Status>>) {
    let mut worker = Worker {
        sender,
        status: Status::default(),
        compared: None,
    };
    let orders = ORDERS.1.lock().unwrap_or_else(PoisonError::into_inner);
    for order in orders.iter() {
        worker.obey(order);
    }
}

fn now() -> i64 {
    seconds(SystemTime::now())
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

fn resolved(path: &Path) -> Option<PathBuf> {
    path.canonicalize().ok()
}

fn installed() -> Option<PathBuf> {
    match Family::here() {
        Some(family) => family.installed(),
        None => resolved(Path::new(PROFILE)),
    }
}

fn cache(name: &str) -> Option<PathBuf> {
    Some(
        ctappearance::xdg::cache_home()?
            .join("malaysia/software-update")
            .join(name),
    )
}

fn told(error: io::Error) -> Failure {
    Failure::Told(error.to_string())
}

fn recognized(failure: Failure) -> Failure {
    let Failure::Told(text) = &failure else {
        return failure;
    };
    let says = |known: &[&str]| known.iter().any(|known| text.contains(known));
    if says(&NO_SPACE) {
        Failure::NoSpace
    } else if says(&NO_NETWORK) {
        Failure::Offline
    } else {
        failure
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Kept {
    profile: PathBuf,
    checked: i64,
    newer: Vec<String>,
    unknown: Vec<String>,
    date: Option<String>,
    changes: Vec<Change>,
}

impl Kept {
    const FILE: &str = "state.json";

    fn current() -> Option<Kept> {
        Kept::read().filter(|kept| installed().as_ref() == Some(&kept.profile))
    }

    fn read() -> Option<Kept> {
        let kept: Value =
            serde_json::from_str(&std::fs::read_to_string(cache(Kept::FILE)?).ok()?).ok()?;
        let texts = |key: &str| {
            let texts = kept.get(key).and_then(Value::as_array);
            texts
                .into_iter()
                .flatten()
                .filter_map(|text| text.as_str().map(str::to_owned))
                .collect()
        };
        let changes = kept.get("changes").and_then(Value::as_array);
        let changes = changes.into_iter().flatten().filter_map(|change| {
            let name = change[0].as_str()?.to_owned();
            Some(Change::versions(
                name,
                change[1].as_str(),
                change[2].as_str()?,
            ))
        });
        Some(Kept {
            changes: changes.collect(),
            profile: kept.get("profile")?.as_str()?.into(),
            checked: kept.get("checked")?.as_i64()?,
            newer: texts("newer"),
            unknown: texts("unknown"),
            date: kept.get("date").and_then(Value::as_str).map(str::to_owned),
        })
    }

    fn write(&self) -> io::Result<()> {
        let file = cache(Kept::FILE).ok_or(io::ErrorKind::NotFound)?;
        std::fs::create_dir_all(file.parent().ok_or(io::ErrorKind::NotFound)?)?;
        let changes: Vec<_> = self
            .changes
            .iter()
            .map(|change| json!([change.name, change.before, change.after]))
            .collect();
        let kept = json!({
            "profile": self.profile,
            "checked": self.checked,
            "newer": self.newer,
            "unknown": self.unknown,
            "date": self.date,
            "changes": changes,
        });
        std::fs::write(file, kept.to_string())
    }
}

struct Worker {
    sender: UnboundedSender<Feed<Status>>,
    status: Status,
    compared: Option<(PathBuf, PathBuf, Vec<Change>)>,
}

impl Worker {
    fn publish(&self) {
        let _ = self.sender.unbounded_send(Feed::Ready(self.status.clone()));
    }

    fn at(&mut self, step: Step) {
        self.status.step = step;
        self.publish();
    }

    fn obey(&mut self, order: Order) {
        self.status.failure = None;
        self.wait_for_install();
        let done = match order {
            Order::Open => self.open(),
            Order::Check => self.check(),
            Order::Prepare => self.prepare(),
            Order::Install => self.install(),
            Order::GoBack(number) => self.go_back(number),
            Order::UpdateApps(store) => self.update_apps(store),
            Order::Tonight => self.tonight(),
            Order::NotTonight => install::not_tonight().inspect(|()| restart::forget()),
            Order::SnapsUpdateThemselves(wanted) => self.snaps_update_themselves(wanted),
        };
        let failure = done.err().filter(|failure| *failure != Failure::Cancelled);
        self.status.failure = match order {
            Order::UpdateApps(_) | Order::SnapsUpdateThemselves(_) => failure,
            _ => failure.map(recognized),
        };
        self.refresh();
        self.status.orders_done = self.status.orders_done.wrapping_add(1);
        self.at(Step::Idle);
    }

    fn wait_for_install(&mut self) {
        while install::running() {
            if self.status.step != Step::Installing {
                self.refresh();
                self.at(Step::Installing);
            }
            std::thread::sleep(WATCH);
        }
    }

    fn open(&mut self) -> Result<(), Failure> {
        self.refresh();
        self.at(Step::Idle);
        self.name_configuration();
        let wanted = SoftwareUpdate::load();
        let recent = self
            .status
            .checked
            .is_some_and(|checked| (0..CHECK_AGAIN).contains(&(now() - checked)));
        if !wanted.check {
            return Ok(());
        }
        if recent {
            self.list_apps();
            return Ok(());
        }
        self.check()?;
        self.refresh();
        let ready = self.status.newer.is_empty() || self.status.prepared.is_some();
        match wanted.download && !ready && matches!(self.status.source, Source::Flake { .. }) {
            true => self.prepare(),
            false => Ok(()),
        }
    }

    fn refresh(&mut self) {
        let release = os_release_text().unwrap_or_default();
        let field = |key: &str| os_release_field(&release, key);
        let status = &mut self.status;
        status.name = field("NAME").unwrap_or_default();
        status.version = field("VERSION_ID").unwrap_or_default();
        status.logo = logo(&release);
        status.home = field("HOME_URL").filter(|home| home.starts_with("https://"));
        let configuration = match &status.source {
            Source::Flake { configuration, .. } => configuration.clone(),
            _ => None,
        };
        status.source = match field("ID").as_deref() {
            Some("nixos") => source(&SoftwareUpdate::load().flake, configuration),
            _ => Family::here().map_or(Source::Elsewhere, Source::Packages),
        };
        match status.source {
            Source::Elsewhere => return,
            Source::Packages(family) => return self.refresh_packages(family),
            _ => {}
        }
        status.needs_restart = needs_restart(Path::new("/"));
        status.generations = generations(Path::new(PROFILES));
        status.installed = status
            .generations
            .iter()
            .find(|generation| generation.current)
            .map(|generation| generation.installed);
        status.installs_itself =
            crate::bus::system().is_ok_and(|bus| firewall::unit(&bus, TIMER) == Some(true));
        status.branch = match &status.source {
            Source::Channel => channel_of_root(),
            Source::Flake { folder, .. } => std::fs::read_to_string(folder.join("flake.lock"))
                .ok()
                .and_then(|lock| of_lock(&lock))
                .and_then(|inputs| {
                    let mut inputs = inputs.followed.into_iter();
                    inputs.find(|input| input.name == "nixpkgs")
                })
                .map(|input| input.branch),
            _ => None,
        };
        let profile = resolved(Path::new(PROFILE)).unwrap_or_default();
        let night = install::waits_for_night_over();
        status.tonight = night.as_ref() == Some(&profile);
        status.outdated_night = night.is_some() && !status.tonight;
        status.failed_night = install::failed_night();
        if !install::pending() {
            [INSTALLING, INSTALLING_LOCK].into_iter().for_each(forget);
        }
        let kept = Kept::read().filter(|kept| kept.profile == profile);
        if kept.is_none() && !status.tonight {
            forget("system");
        }
        let built = built().filter(|built| *built != profile);
        status.checked = kept.as_ref().map(|kept| kept.checked);
        let kept = kept.unwrap_or_default();
        (status.newer, status.unknown, status.date) = (kept.newer, kept.unknown, kept.date);
        status.prepared = built.as_deref().map(|built| {
            std::fs::read_to_string(built.join("etc/os-release"))
                .ok()
                .and_then(|release| os_release_field(&release, "VERSION_ID"))
                .unwrap_or_default()
        });
        let pair = match built {
            Some(built) => Some((profile, built)),
            None if status.needs_restart => {
                resolved(Path::new(RUNNING)).map(|running| (running, profile))
            }
            None => None,
        };
        self.status.changes = pair
            .map(|(before, after)| self.compare(before, after))
            .unwrap_or_default();
    }

    fn refresh_packages(&mut self, family: Family) {
        let kept = Kept::current();
        let status = &mut self.status;
        if family == Family::Arch {
            status.home = Some(ARCH_NEWS.to_owned());
        }
        status.needs_restart = packages::needs_restart() || restart::waits();
        status.checked = kept.as_ref().map(|kept| kept.checked);
        let kept = kept.unwrap_or_default();
        (status.newer, status.changes) = (kept.newer, kept.changes);
    }

    fn compare(&mut self, before: PathBuf, after: PathBuf) -> Vec<Change> {
        if let Some((from, to, changes)) = &self.compared
            && (from, to) == (&before, &after)
        {
            return changes.clone();
        }
        let (from, to) = (before.to_string_lossy(), after.to_string_lossy());
        let feature = ["--extra-experimental-features", "nix-command"];
        let arguments = [&feature[..], &["store", "diff-closures", &from, &to]].concat();
        let changes = match output("nix", &arguments) {
            Ok(told) => changes::parse(&told),
            Err(error) => {
                eprintln!("the two systems could not be compared: {error}");
                return Vec::new();
            }
        };
        self.compared = Some((before, after, changes.clone()));
        changes
    }

    fn name_configuration(&mut self) {
        if let Source::Flake {
            folder,
            configuration: configuration @ None,
            belongs_to_root: true,
        } = &mut self.status.source
            && !self.status.installs_itself
        {
            build::begin();
            *configuration = named(&reference(folder), &["--offline"]).ok();
        }
    }

    fn inputs(&self) -> Option<Inputs> {
        let revision = installed_revision();
        match &self.status.source {
            Source::Flake { folder, .. } => {
                let lock = resolved(Path::new(PROFILE))
                    .and_then(|system| lock_of(&system))
                    .unwrap_or_else(|| folder.join("flake.lock"));
                let mut inputs = of_lock(&std::fs::read_to_string(lock).ok()?)?;
                if let Some(revision) = revision
                    && inputs.followed.iter().all(|input| input.rev != revision)
                    && let Some(nixpkgs) = inputs
                        .followed
                        .iter_mut()
                        .find(|input| input.name == "nixpkgs")
                {
                    nixpkgs.rev = revision;
                }
                Some(inputs)
            }
            Source::Channel => Some(Inputs {
                followed: vec![Input::channel(self.status.branch.as_deref()?, revision?)],
                unknown: Vec::new(),
            }),
            _ => None,
        }
    }

    fn list_apps(&mut self) {
        self.status.flatpaks = flatpak::is_installed().then(flatpak::updates);
        self.status.snaps_update_themselves = snap::updates_itself();
        self.status.snaps = self
            .status
            .snaps_update_themselves
            .is_some()
            .then(snap::updates);
    }

    fn check(&mut self) -> Result<(), Failure> {
        self.at(Step::Checking);
        self.list_apps();
        if matches!(self.status.source, Source::Elsewhere | Source::Unknown) {
            return Ok(());
        }
        if let Source::Packages(family) = self.status.source {
            return self.check_packages(family);
        }
        let Inputs {
            followed,
            mut unknown,
        } = self.inputs().ok_or(Failure::Unanswered)?;
        let mut newer = Vec::new();
        let mut date = None;
        let mut newest = Vec::new();
        for input in followed {
            match published(&input) {
                Ok(found) => {
                    if input.name == "nixpkgs" || date.is_none() {
                        date = Some(found.date);
                    }
                    if found.rev != input.rev {
                        newer.push(input.name.clone());
                    }
                    newest.push((input.name, found.rev));
                }
                Err(Failure::Offline) => return Err(Failure::Offline),
                Err(_) => unknown.push(input.name),
            }
        }
        if newest.is_empty() {
            return Err(Failure::Unanswered);
        }
        let prepared = built()
            .and_then(|built| std::fs::read_to_string(lock_of(&built)?).ok())
            .and_then(|lock| of_lock(&lock));
        let still_newest = prepared.is_some_and(|prepared| {
            newest
                .iter()
                .all(|(name, rev)| prepared.rev(name) == Some(rev))
        });
        if !still_newest && !self.status.tonight {
            forget("system");
        }
        let kept = Kept {
            profile: resolved(Path::new(PROFILE)).ok_or(Failure::Unanswered)?,
            checked: now(),
            newer,
            unknown,
            date,
            changes: Vec::new(),
        };
        kept.write().map_err(told)
    }

    fn check_packages(&mut self, family: Family) -> Result<(), Failure> {
        if self.status.needs_restart {
            return Ok(());
        }
        let changes = family.changes()?;
        let newer = match changes.is_empty() {
            true => Vec::new(),
            false => vec![self.status.name.clone()],
        };
        let kept = Kept {
            profile: family.installed().ok_or(Failure::Unanswered)?,
            checked: now(),
            newer,
            changes,
            ..Kept::default()
        };
        kept.write().map_err(told)
    }

    fn prepare(&mut self) -> Result<(), Failure> {
        let Source::Flake {
            folder,
            configuration,
            ..
        } = &self.status.source
        else {
            return Ok(());
        };
        let (reference, known) = (reference(folder), configuration.clone());
        let (Some(lock), Some(link)) = (cache("flake.lock"), cache("system")) else {
            return Err(told(io::ErrorKind::NotFound.into()));
        };
        if let Some(folder) = lock.parent() {
            std::fs::create_dir_all(folder).map_err(told)?;
        }
        let _ = std::fs::remove_file(&lock);
        let (lock, link) = (lock.to_string_lossy(), link.to_string_lossy());
        build::begin();
        self.at(Step::Preparing {
            done: 0,
            expected: 0,
        });
        let quiet = |_, _| {};
        let update = [
            "flake",
            "update",
            "--flake",
            &reference,
            "--output-lock-file",
            &lock,
        ];
        build::nix(&update, quiet)?;
        let locked = ["--reference-lock-file", &lock];
        let configuration = match known {
            Some(known) => known,
            None => named(&reference, &locked)?,
        };
        let system = format!(
            "{reference}#nixosConfigurations.\"{configuration}\".config.system.build.toplevel"
        );
        let target = [
            "build",
            &system,
            "--no-write-lock-file",
            "--out-link",
            &link,
        ];
        build::nix(&[&target[..], &locked].concat(), |done, expected| {
            let step = Step::Preparing { done, expected };
            if self.status.step != step {
                self.at(step);
            }
        })?;
        let built = linked().ok_or(Failure::Unanswered)?;
        let profile = resolved(Path::new(PROFILE)).ok_or(Failure::Unanswered)?;
        keep_lock(Path::new(lock.as_ref()), &built, &profile).map_err(told)?;
        let mut kept = Kept::read()
            .filter(|kept| kept.profile == profile)
            .unwrap_or_default();
        if built == profile {
            kept.newer.clear();
        }
        kept.profile = profile;
        if kept.checked == 0 {
            kept.checked = now();
        }
        kept.write().map_err(told)
    }

    fn install(&mut self) -> Result<(), Failure> {
        if let Source::Packages(family) = self.status.source {
            return self.install_packages(family);
        }
        self.install_system()?;
        let system = resolved(Path::new(PROFILE)).ok_or(Failure::Unanswered)?;
        if resolved(Path::new(RUNNING)).as_ref() != Some(&system) {
            restart::expect(&system, self.status.date.as_deref());
        }
        Ok(())
    }

    fn install_packages(&mut self, family: Family) -> Result<(), Failure> {
        let before = family.installed().ok_or(Failure::Unanswered)?;
        self.at(Step::Installing);
        install::run(family.install())?;
        if family.asks_restart(&self.status.changes) {
            restart::expect(&before, None);
        }
        let kept = Kept {
            profile: family.installed().ok_or(Failure::Unanswered)?,
            checked: now(),
            ..Kept::default()
        };
        kept.write().map_err(told)
    }

    fn install_system(&mut self) -> Result<(), Failure> {
        if self.status.source == Source::Channel {
            self.at(Step::Installing);
            return install::run(install::channel());
        }
        self.refresh();
        if self.status.prepared.is_none() {
            self.prepare()?;
            self.refresh();
        }
        let Source::Flake {
            folder,
            belongs_to_root,
            ..
        } = &self.status.source
        else {
            return Ok(());
        };
        let (own, belongs_to_root) = (folder.join("flake.lock"), *belongs_to_root);
        let (Some(system), true) = (built(), self.status.prepared.is_some()) else {
            return Ok(());
        };
        self.at(Step::Installing);
        install::run(keeping_lock(&system, &own, belongs_to_root)?)
    }

    fn tonight(&mut self) -> Result<(), Failure> {
        self.refresh();
        let Source::Flake {
            folder,
            belongs_to_root,
            ..
        } = &self.status.source
        else {
            return Ok(());
        };
        let (Some(system), true) = (built(), self.status.prepared.is_some()) else {
            return Ok(());
        };
        let installed = resolved(Path::new(PROFILE)).ok_or(Failure::Unanswered)?;
        let own = folder.join("flake.lock");
        install::tonight(&installed, keeping_lock(&system, &own, *belongs_to_root)?)?;
        restart::expect(&system, self.status.date.as_deref());
        Ok(())
    }

    fn snaps_update_themselves(&mut self, wanted: bool) -> Result<(), Failure> {
        let changed = snap::update_themselves(wanted);
        self.status.snaps_update_themselves = snap::updates_itself();
        changed
    }

    fn go_back(&mut self, number: u32) -> Result<(), Failure> {
        self.refresh();
        let known = self
            .status
            .generations
            .iter()
            .any(|generation| generation.number == number && !generation.current);
        if !known {
            return Ok(());
        }
        self.at(Step::Installing);
        install::run(install::generation(number))?;
        restart::forget();
        Ok(())
    }

    fn update_apps(&mut self, store: Store) -> Result<(), Failure> {
        self.at(Step::UpdatingApps(store));
        match store {
            Store::Flatpak => {
                let updated = flatpak::update_all();
                self.status.flatpaks = Some(flatpak::updates());
                updated
            }
            Store::Snap => {
                let updated = snap::update_all();
                self.status.snaps = Some(snap::updates());
                updated
            }
        }
    }
}

fn keeping_lock(
    system: &Path,
    own: &Path,
    belongs_to_root: bool,
) -> Result<install::Commands, Failure> {
    let mine = writable(own);
    protect(system, INSTALLING)?;
    if !mine && !belongs_to_root {
        return Ok(install::prepared(system, None));
    }
    let stored = stored_lock(system)?;
    let mut commands = install::prepared(system, Some((&stored, own)));
    if mine {
        let keeps_lock = commands.pop().map(install::as_me);
        commands.extend(keeps_lock);
    }
    Ok(commands)
}

fn writable(file: &Path) -> bool {
    std::fs::OpenOptions::new().write(true).open(file).is_ok()
}

fn stored_lock(system: &Path) -> Result<PathBuf, Failure> {
    let kept = lock_of(system).ok_or(Failure::Unanswered)?;
    let stored = output("nix-store", &["--add", &kept.to_string_lossy()]).map_err(told)?;
    let stored = PathBuf::from(stored.trim());
    protect(&stored, INSTALLING_LOCK)?;
    Ok(stored)
}

fn protect(path: &Path, link: &str) -> Result<(), Failure> {
    let link = cache(link).ok_or(Failure::Unanswered)?;
    let (path, link) = (path.to_string_lossy(), link.to_string_lossy());
    let kept = output("nix-store", &["--realise", &path, "--add-root", &link]);
    kept.map(drop).map_err(told)
}

fn linked() -> Option<PathBuf> {
    let system = resolved(&cache("system")?)?;
    (system.starts_with("/nix/store") && system.join("nixos-version").is_file()).then_some(system)
}

fn built() -> Option<PathBuf> {
    linked().filter(|system| lock_of(system).is_some())
}

fn lock_name(system: &Path) -> String {
    let system = system.file_name().unwrap_or_default();
    format!("{}.lock", system.to_string_lossy())
}

fn lock_of(system: &Path) -> Option<PathBuf> {
    cache(&lock_name(system)).filter(|lock| lock.is_file())
}

fn keep_lock(lock: &Path, built: &Path, installed: &Path) -> io::Result<()> {
    let kept = [built, installed].map(|system| lock.with_file_name(lock_name(system)));
    std::fs::rename(lock, &kept[0])?;
    let files = lock.parent().map(std::fs::read_dir).transpose()?;
    for file in files.into_iter().flatten().flatten() {
        let file = file.path();
        if file.extension() == Some("lock".as_ref()) && !kept.contains(&file) {
            let _ = std::fs::remove_file(file);
        }
    }
    Ok(())
}

fn forget(link: &str) {
    if let Some(link) = cache(link) {
        let _ = std::fs::remove_file(link);
    }
}

fn source(given: &str, configuration: Option<String>) -> Source {
    let folder = match given.split('#').next().filter(|folder| !folder.is_empty()) {
        Some(folder) => resolved(&Path::new(folder).join("flake.nix")),
        None => resolved(&Path::new(NIXOS).join("flake.nix")),
    };
    let folder = folder.as_deref().and_then(Path::parent).filter(|folder| {
        folder
            .to_str()
            .is_some_and(|folder| !folder.contains(['?', '%']))
    });
    if let Some(folder) = folder {
        let roots = |path: &Path| std::fs::metadata(path).is_ok_and(|path| path.uid() == 0);
        return Source::Flake {
            folder: folder.to_owned(),
            configuration: given_configuration(given).or(configuration),
            belongs_to_root: roots(folder) && repository(folder).is_none_or(|git| roots(&git)),
        };
    }
    let configured = Path::new(NIXOS).join("configuration.nix").is_file();
    match given.is_empty() && configured && Path::new(CHANNEL).exists() {
        true => Source::Channel,
        false => Source::Unknown,
    }
}

fn given_configuration(given: &str) -> Option<String> {
    given
        .split_once('#')
        .map(|(_, name)| name.to_owned())
        .filter(|name| is_plain(name))
}

fn is_plain(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "-_.".contains(letter))
}

fn repository(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .map(|folder| folder.join(".git"))
        .find(|git| git.exists())
}

fn reference(folder: &Path) -> String {
    let mine = unsafe { libc::getuid() };
    let owned = repository(folder)
        .is_none_or(|git| std::fs::metadata(git).is_ok_and(|git| git.uid() == mine));
    match owned {
        true => folder.display().to_string(),
        false => format!("path:{}", folder.display()),
    }
}

fn named(reference: &str, more: &[&str]) -> Result<String, Failure> {
    let configurations = format!("{reference}#nixosConfigurations");
    let eval = [
        "eval",
        &configurations,
        "--apply",
        "builtins.attrNames",
        "--json",
        "--no-write-lock-file",
    ];
    let names = build::nix(&[&eval[..], more].concat(), |_, _| {})?;
    let names: Vec<String> = serde_json::from_str(&names).unwrap_or_default();
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    choose(names, host.trim()).ok_or(Failure::SeveralConfigurations)
}

fn choose(names: Vec<String>, host: &str) -> Option<String> {
    let only = names.len() == 1;
    names
        .into_iter()
        .find(|name| only || name == host)
        .filter(|name| is_plain(name))
}

fn channel_of_root() -> Option<String> {
    let read = |file: &str| {
        std::fs::read_to_string(Path::new(CHANNEL).join("nixpkgs").join(file))
            .or_else(|_| std::fs::read_to_string(Path::new(CHANNEL).join(file)))
            .ok()
    };
    Some(channel_name(&read(".version")?, &read(".version-suffix")?))
}

fn installed_revision() -> Option<String> {
    let told = output(&format!("{PROFILE}/sw/bin/nixos-version"), &["--json"]).ok()?;
    let version: Value = serde_json::from_str(&told).ok()?;
    Some(version.get("nixpkgsRevision")?.as_str()?.to_owned())
}

fn needs_restart(root: &Path) -> bool {
    let at = |path: &str| resolved(&root.join(path));
    let (Some(running), Some(profile)) =
        (at("run/current-system"), at("nix/var/nix/profiles/system"))
    else {
        return false;
    };
    let specialised = || {
        std::fs::read_dir(profile.join("specialisation"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|one| resolved(&one.path()).as_ref() == Some(&running))
    };
    let booted = ["kernel", "initrd", "kernel-modules"].iter().any(|part| {
        at(&format!("run/booted-system/{part}")) != at(&format!("run/current-system/{part}"))
    });
    booted || (running != profile && !specialised())
}

fn generations(profiles: &Path) -> Vec<Generation> {
    let current = std::fs::read_link(profiles.join("system")).ok();
    let mut generations: Vec<Generation> = std::fs::read_dir(profiles)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|link| {
            let name = link.file_name().into_string().ok()?;
            let number = name
                .strip_prefix("system-")?
                .strip_suffix("-link")?
                .parse()
                .ok()?;
            let system = resolved(&link.path())?;
            let modules = std::fs::read_dir(system.join("kernel-modules/lib/modules"));
            let kernel = modules.into_iter().flatten().flatten().next();
            Some(Generation {
                number,
                installed: link.metadata().ok()?.modified().map(seconds).ok()?,
                version: std::fs::read_to_string(system.join("nixos-version"))
                    .ok()?
                    .trim()
                    .to_owned(),
                kernel: kernel
                    .and_then(|kernel| kernel.file_name().into_string().ok())
                    .unwrap_or_default(),
                current: current.as_deref().and_then(Path::file_name) == Some(name.as_ref()),
            })
        })
        .collect();
    generations.sort_by_key(|generation| std::cmp::Reverse(generation.number));
    generations
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn system(root: &Path, name: &str, kernel: &str) -> PathBuf {
        let system = root.join("nix/store").join(name);
        let modules = system.join("kernel-modules/lib/modules");
        std::fs::create_dir_all(modules.join(kernel)).unwrap();
        std::fs::write(system.join("nixos-version"), format!("{name}\n")).unwrap();
        for part in ["kernel", "initrd"] {
            let file = root.join(format!("nix/store/{part}-{kernel}"));
            std::fs::write(&file, "").unwrap();
            symlink(file, system.join(part)).unwrap();
        }
        system
    }

    fn point(link: &Path, target: &Path) {
        let _ = std::fs::remove_file(link);
        symlink(target, link).unwrap();
    }

    #[test]
    fn a_restart_is_needed_for_a_system_not_running_yet_and_for_a_new_kernel() {
        let root = std::env::temp_dir().join(format!("software-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let profiles = root.join("nix/var/nix/profiles");
        std::fs::create_dir_all(&profiles).unwrap();
        std::fs::create_dir_all(root.join("run")).unwrap();
        let old = system(&root, "27.05.1", "7.0.4");
        let new = system(&root, "27.05.2", "7.0.6");
        symlink(&old, profiles.join("system-9-link")).unwrap();
        symlink(&new, profiles.join("system-10-link")).unwrap();
        let (booted, running) = (
            root.join("run/booted-system"),
            root.join("run/current-system"),
        );
        point(&booted, &old);
        point(&running, &old);
        point(&profiles.join("system"), Path::new("system-9-link"));
        assert!(!needs_restart(&root));

        point(&profiles.join("system"), Path::new("system-10-link"));
        assert!(needs_restart(&root));
        let kept = |generation: &Generation| {
            let Generation {
                number, current, ..
            } = *generation;
            (
                number,
                generation.version.clone(),
                generation.kernel.clone(),
                current,
            )
        };
        assert_eq!(
            generations(&profiles).iter().map(kept).collect::<Vec<_>>(),
            [
                (10, "27.05.2".into(), "7.0.6".into(), true),
                (9, "27.05.1".into(), "7.0.4".into(), false),
            ]
        );

        point(&running, &new);
        assert!(needs_restart(&root));
        point(&booted, &new);
        assert!(!needs_restart(&root));

        let chosen = system(&root, "27.05.2-travel", "7.0.6");
        std::fs::create_dir_all(new.join("specialisation")).unwrap();
        symlink(&chosen, new.join("specialisation/travel")).unwrap();
        point(&booted, &chosen);
        point(&running, &chosen);
        std::fs::remove_dir_all(chosen.join("kernel-modules")).unwrap();
        symlink(new.join("kernel-modules"), chosen.join("kernel-modules")).unwrap();
        assert!(!needs_restart(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_finished_download_names_its_lock_and_leaves_only_it_and_the_installed_one() {
        let folder = std::env::temp_dir().join(format!("update-locks-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for name in ["flake.lock", "a-nixos.lock", "b-nixos.lock", "state.json"] {
            std::fs::write(folder.join(name), name).unwrap();
        }
        let system = |name: &str| Path::new("/nix/store").join(name);
        let new = folder.join("flake.lock");
        keep_lock(&new, &system("c-nixos"), &system("b-nixos")).unwrap();
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
        assert_eq!(read("c-nixos.lock").as_deref(), Some("flake.lock"));
        assert_eq!(read("b-nixos.lock").as_deref(), Some("b-nixos.lock"));
        assert_eq!(read("state.json").as_deref(), Some("state.json"));
        assert_eq!((read("a-nixos.lock"), read("flake.lock")), (None, None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_configuration_is_the_only_one_or_the_one_named_as_the_computer() {
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(
            choose(names(&["malaysia"]), "nixos").as_deref(),
            Some("malaysia")
        );
        assert_eq!(
            choose(names(&["a", "nixos"]), "nixos").as_deref(),
            Some("nixos")
        );
        assert_eq!(choose(names(&["a", "b"]), "nixos"), None);
        assert_eq!(choose(names(&["a\"; b"]), "nixos"), None);
    }
}
