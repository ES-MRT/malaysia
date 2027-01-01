mod content;
mod extraction;
mod fold;
mod format;
mod journal;
mod predicate;
mod volume;
mod words;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, Metadata};
use std::io::{self, Read, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use config::Haibara;
use ctappearance::xdg;
use haibara::frame::Confinement;
use simple::text::{Format, MAX_FILE};

use crate::system::{self, lock};
use extraction::Ran;
use journal::Record;
pub use predicate::Prepared;
use volume::{Child, ROOT, Volume, shortest, unchanged};
pub use volume::{Hit, Kind, Match, Query};
use words::{Seen, Words};

const WORKERS: usize = 2;
const IN_FLIGHT: usize = 16;
const SEARCH_THREADS: usize = 4;
const GATHER: Duration = Duration::from_millis(100);
const TICK: Duration = Duration::from_secs(1);
const BATTERY_CHECK: Duration = Duration::from_secs(30);
const SAVE_AFTER: Duration = Duration::from_secs(10);
const RESCAN: Duration = Duration::from_secs(15 * 60);
const STALE_FILE: Duration = Duration::from_secs(90 * 24 * 60 * 60);
const BATCH_FILES: usize = 32;
const BATCH_BYTES: u64 = 32 << 20;
const EXTRACTOR_STARTS: u8 = 3;
const HIDDEN_BYTES: u64 = 64 << 10;
const CACHEDIR_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";
const REPOSITORY_MARKS: [&str; 2] = [".git", ".hg"];
const OPENED: usize = 1024;
const NIX: &str = "/nix";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsClass {
    Local,
    Volatile,
    Remote,
    Pseudo,
    Snapshot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fs {
    pub id: (u64, u64),
    pub class: FsClass,
    pub mount: PathBuf,
}

struct Root {
    path: PathBuf,
    id: (u64, u64),
    file: Option<PathBuf>,
    device: u64,
    volume: RwLock<Volume>,
    words: RwLock<Words>,
    ready: AtomicBool,
    full: AtomicBool,
    gone: AtomicBool,
}

#[derive(Default)]
struct Counters {
    read: AtomicU64,
    checked: AtomicU64,
    saved: AtomicU64,
    pending: AtomicU64,
    state: AtomicU8,
    content_pending: AtomicU64,
    content_state: AtomicU8,
    sandbox: AtomicU8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Crawling,
    Paused,
}

impl State {
    pub fn name(self) -> &'static str {
        ["idle", "crawling", "paused"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentState {
    Idle,
    Extracting,
    Paused,
    Disabled,
    Full,
}

impl ContentState {
    pub fn name(self) -> &'static str {
        ["idle", "extracting", "paused", "disabled", "full"][self as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sandbox {
    Unknown,
    Confined,
    WithoutLandlock,
    WithoutSeccomp,
    Refused,
}

impl Sandbox {
    pub fn name(self) -> &'static str {
        [
            "unknown",
            "confined",
            "degraded: no landlock",
            "degraded: no seccomp",
            "refused: no landlock or seccomp",
        ][self as usize]
    }

    fn of(confinement: Confinement) -> Self {
        match (confinement.landlock > 0, confinement.seccomp) {
            (true, true) => Sandbox::Confined,
            (false, true) => Sandbox::WithoutLandlock,
            (true, false) => Sandbox::WithoutSeccomp,
            (false, false) => Sandbox::Refused,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContentStatus {
    pub state: ContentState,
    pub files: u64,
    pub pending: u64,
    pub quarantined: u64,
    pub sandbox: Sandbox,
}

type Picked = (u32, Seen, Format, PathBuf);

struct Batch {
    root: usize,
    generation: u32,
    files: Vec<(u32, Seen)>,
    ran: Ran,
}

#[derive(Default)]
struct Idle {
    state: Mutex<(bool, u64)>,
    changed: Condvar,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Job {
    Read { verify: bool },
    Check { descend: bool },
    Relist,
}

impl Job {
    fn deep(self) -> bool {
        match self {
            Job::Read { verify } => verify,
            Job::Check { descend } => descend,
            Job::Relist => true,
        }
    }

    fn merge(self, other: Job) -> Job {
        match (self, other) {
            (Job::Relist, _) | (_, Job::Relist) => Job::Relist,
            (Job::Check { .. }, Job::Check { .. }) => Job::Check {
                descend: self.deep() || other.deep(),
            },
            _ => Job::Read {
                verify: self.deep() || other.deep(),
            },
        }
    }
}

struct Work {
    root: usize,
    folder: u32,
    path: PathBuf,
    device: u64,
    check: Option<i64>,
    job: Job,
    generation: u32,
    excluded: Arc<[PathBuf]>,
}

enum Outcome {
    Same,
    Listed(i64, Vec<Child>, Vec<String>),
    Gone,
}

enum Message {
    #[cfg(test)]
    Add(PathBuf, Fs),
    Open(PathBuf),
    Watch(Option<(u64, bool)>),
    Done(Work, io::Result<Outcome>),
    Extracted(Batch),
    Flush(Sender<()>),
    Settings(Haibara),
    Rebuild,
    Stop,
}

#[derive(Clone, Copy)]
struct Config {
    save_after: Duration,
    rescan: Duration,
    battery_check: Duration,
    on_battery: fn() -> bool,
}

pub struct Index {
    roots: Arc<RwLock<Vec<Arc<Root>>>>,
    engine: Sender<Message>,
    counters: Arc<Counters>,
    idle: Arc<Idle>,
    adds: AtomicU64,
    last_opened: Mutex<PathBuf>,
    thread: Option<JoinHandle<()>>,
}

fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    lock.read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn cache_dir() -> Option<PathBuf> {
    Some(xdg::cache_home()?.join("malaysia").join("haibara"))
}

fn nanoseconds(seconds: i64, nanoseconds: i64) -> i64 {
    seconds
        .saturating_mul(1_000_000_000)
        .saturating_add(nanoseconds)
}

fn stamp(metadata: &Metadata) -> i64 {
    let modified = nanoseconds(metadata.mtime(), metadata.mtime_nsec());
    match metadata.is_dir() {
        true => modified.max(nanoseconds(metadata.ctime(), metadata.ctime_nsec())),
        false => modified,
    }
}

fn hidden_names(dir: &Path) -> String {
    let mut names = String::new();
    let file = fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(dir.join(".hidden"));
    if let Ok(file) = file
        && file.metadata().is_ok_and(|metadata| metadata.is_file())
    {
        let _ = file.take(HIDDEN_BYTES).read_to_string(&mut names);
    }
    names
}

fn is_cache_dir(dir: &Path) -> bool {
    let mut signature = [0; CACHEDIR_SIGNATURE.len()];
    fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(dir.join("CACHEDIR.TAG"))
        .and_then(|mut file| file.read_exact(&mut signature))
        .is_ok_and(|()| signature == CACHEDIR_SIGNATURE)
}

fn in_repository(top: &Path, file: &Path) -> bool {
    file.ancestors()
        .skip(1)
        .take_while(|folder| *folder != top)
        .any(|folder| {
            REPOSITORY_MARKS
                .iter()
                .any(|mark| folder.join(mark).exists())
        })
}

fn list(dir: &Path, device: u64, excluded: &[PathBuf]) -> io::Result<Vec<Child>> {
    if is_cache_dir(dir) {
        return Ok(Vec::new());
    }
    let hidden = hidden_names(dir);
    let hidden: HashSet<&str> = hidden
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let mut children = Vec::new();
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        if name.as_bytes().starts_with(b".")
            || name.to_str().is_some_and(|name| hidden.contains(name))
            || entry.path() == Path::new(NIX)
            || excluded.iter().any(|path| *path == entry.path())
        {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let file_type = metadata.file_type();
        let kind = if file_type.is_dir() {
            Kind::Folder
        } else if file_type.is_file() {
            Kind::File
        } else if file_type.is_symlink() {
            Kind::Link
        } else {
            Kind::Other
        };
        let mount = kind == Kind::Folder && metadata.dev() != device;
        children.push(Child {
            tags: match kind == Kind::Link || mount {
                true => Vec::new(),
                false => system::tags(&entry.path()),
            },
            name: name.into_vec(),
            kind,
            mount,
            size: metadata.len(),
            blocks: metadata.blocks(),
            stamp: stamp(&metadata),
        });
    }
    Ok(children)
}

fn visit(work: &Work) -> io::Result<Outcome> {
    let metadata = match fs::symlink_metadata(&work.path) {
        Ok(metadata) if metadata.is_dir() && metadata.dev() == work.device => metadata,
        Ok(_) => return Ok(Outcome::Gone),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(Outcome::Gone);
        }
        Err(error) => return Err(error),
    };
    let stamp = stamp(&metadata);
    if work.check.is_some_and(|stored| unchanged(stored, stamp)) {
        return Ok(Outcome::Same);
    }
    let children = list(&work.path, work.device, &work.excluded)?;
    Ok(Outcome::Listed(stamp, children, system::tags(&work.path)))
}

fn worker(jobs: Arc<Mutex<Receiver<Work>>>, engine: Sender<Message>) {
    system::idle_priority();
    loop {
        let Ok(work) = lock(&jobs).recv() else { return };
        let outcome = visit(&work);
        if engine.send(Message::Done(work, outcome)).is_err() {
            return;
        }
    }
}

fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    ctappearance::create_private_dir(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    ctappearance::replace_file(file, bytes, 0o600)
}

fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let age = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .unwrap_or_default();
        let temporary = name.to_string_lossy().ends_with(".tmp");
        if (temporary && age > Duration::from_secs(24 * 60 * 60))
            || (!temporary && age > STALE_FILE)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn words_file(index: &Path) -> PathBuf {
    index.with_extension("words")
}

fn crawl_root(fs: &Fs, home: Option<&(PathBuf, (u64, u64))>) -> PathBuf {
    match home {
        Some((home, id)) if *id == fs.id => home.clone(),
        _ => fs.mount.clone(),
    }
}

impl Index {
    pub fn start(settings: Haibara, changed: impl Fn() + Send + 'static) -> Self {
        let cache = cache_dir();
        if let Some(cache) = &cache {
            prune(cache);
        }
        let index = Index::new(
            cache,
            Config {
                save_after: SAVE_AFTER,
                rescan: RESCAN,
                battery_check: BATTERY_CHECK,
                on_battery: system::on_battery,
            },
            settings,
            Box::new(changed),
        );
        if let Some(home) = xdg::home() {
            index.add_root(&home);
        }
        index
    }

    fn new(
        cache: Option<PathBuf>,
        config: Config,
        settings: Haibara,
        changed: Box<dyn Fn() + Send>,
    ) -> Self {
        let (engine, inbox) = mpsc::channel();
        let (work, jobs) = mpsc::channel();
        let jobs = Arc::new(Mutex::new(jobs));
        for _ in 0..WORKERS {
            let (jobs, engine) = (jobs.clone(), engine.clone());
            std::thread::spawn(move || worker(jobs, engine));
        }
        let watch_inbox = engine.clone();
        let watch = system::IndexWatch::new(move |token| {
            let _ = watch_inbox.send(Message::Watch(token));
        })
        .ok();
        let (roots, counters, idle) = (Arc::default(), Arc::default(), Arc::default());
        let state = Engine {
            roots: Arc::clone(&roots),
            counters: Arc::clone(&counters),
            idle: Arc::clone(&idle),
            config,
            cache,
            work,
            jobs: HashMap::new(),
            live: VecDeque::new(),
            crawl: VecDeque::new(),
            pending: Vec::new(),
            generation: Vec::new(),
            dirty: Vec::new(),
            journaled: Vec::new(),
            in_flight: 0,
            gathered: HashSet::new(),
            gathered_since: None,
            watch,
            marked: HashSet::new(),
            unwatched: HashSet::new(),
            changed_at: Instant::now(),
            battery: (false, None),
            rescan_at: Instant::now() + config.rescan,
            added: 0,
            home: None,
            opened: HashSet::new(),
            excluded: Arc::from(settings.excluded.as_slice()),
            settings,
            changed,
            notify: false,
            extractor: extraction::program(),
            outbox: engine.clone(),
            content_scan: true,
            extracting: false,
            extractor_starts: 0,
            words_full: Vec::new(),
        };
        Self {
            roots,
            engine,
            counters,
            idle,
            adds: AtomicU64::new(0),
            last_opened: Mutex::default(),
            thread: Some(std::thread::spawn(move || state.run(inbox))),
        }
    }

    #[cfg(test)]
    fn add(&self, root: PathBuf, fs: Fs) {
        self.adds.fetch_add(1, Ordering::SeqCst);
        let _ = self.engine.send(Message::Add(root, fs));
    }

    pub fn add_root(&self, path: &Path) {
        let mut last = lock(&self.last_opened);
        if *last != path {
            path.clone_into(&mut last);
            self.adds.fetch_add(1, Ordering::SeqCst);
            let _ = self.engine.send(Message::Open(path.to_path_buf()));
        }
    }

    pub fn configure(&self, settings: Haibara) {
        let _ = self.engine.send(Message::Settings(settings));
    }

    pub fn rebuild(&self) {
        let _ = self.engine.send(Message::Rebuild);
    }

    pub fn status(&self) -> (State, u64, u64) {
        let indexed = read(&self.roots)
            .iter()
            .map(|root| read(&root.volume).live() as u64)
            .sum();
        let state = [State::Idle, State::Crawling, State::Paused]
            [usize::from(self.counters.state.load(Ordering::Relaxed))];
        (
            state,
            indexed,
            self.counters.pending.load(Ordering::Relaxed),
        )
    }

    pub fn content_status(&self) -> ContentStatus {
        let (files, quarantined) =
            read(&self.roots)
                .iter()
                .fold((0, 0), |(files, quarantined), root| {
                    let words = read(&root.words);
                    (
                        files + words.files() as u64,
                        quarantined + words.quarantined() as u64,
                    )
                });
        let state = [
            ContentState::Idle,
            ContentState::Extracting,
            ContentState::Paused,
            ContentState::Disabled,
            ContentState::Full,
        ][usize::from(self.counters.content_state.load(Ordering::Relaxed))];
        let sandbox = [
            Sandbox::Unknown,
            Sandbox::Confined,
            Sandbox::WithoutLandlock,
            Sandbox::WithoutSeccomp,
            Sandbox::Refused,
        ][usize::from(self.counters.sandbox.load(Ordering::Relaxed))];
        ContentStatus {
            state,
            files,
            pending: self.counters.content_pending.load(Ordering::Relaxed),
            quarantined,
            sandbox,
        }
    }

    fn covering(&self, path: &Path) -> Option<(Arc<Root>, u32)> {
        let roots = read(&self.roots);
        roots.iter().find_map(|root| {
            let relative = path.strip_prefix(&root.path).ok()?;
            let usable = root.ready.load(Ordering::Relaxed)
                && !root.full.load(Ordering::Relaxed)
                && !root.gone.load(Ordering::Relaxed);
            let id = usable
                .then(|| read(&root.volume).lookup(relative))
                .flatten()?;
            Some((root.clone(), id))
        })
    }

    pub fn measure(&self, path: &Path) -> Option<(u64, u64, u64)> {
        let (root, id) = self.covering(path)?;
        Some(read(&root.volume).measure(id))
    }

    pub fn tags_within(&self, scope: &Path) -> Option<Vec<String>> {
        let (root, id) = self.covering(scope)?;
        let volume = read(&root.volume);
        Some(
            volume
                .tags_within(id)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        )
    }

    fn wait_idle(&self) {
        let wanted = self.adds.load(Ordering::SeqCst);
        let mut state = lock(&self.idle.state);
        while !(state.0 && state.1 >= wanted) {
            state = self
                .idle
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        if self.engine.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv();
        }
    }

    pub fn hits(
        &self,
        prepared: &Prepared,
        scope: Option<&Path>,
        limit: usize,
    ) -> (Vec<Hit>, bool) {
        let roots: Vec<Arc<Root>> = read(&self.roots)
            .iter()
            .filter(|root| !root.gone.load(Ordering::Relaxed))
            .cloned()
            .collect();
        let mut complete = false;
        let mut hits = Vec::new();
        for root in roots {
            let volume = read(&root.volume);
            let scope = match scope {
                None => Some(ROOT),
                Some(scope) => match scope.strip_prefix(&root.path) {
                    Ok(relative) => {
                        let found = volume.lookup(relative);
                        complete |= found.is_some()
                            && root.ready.load(Ordering::Relaxed)
                            && !root.full.load(Ordering::Relaxed);
                        found
                    }
                    Err(_) => root.path.starts_with(scope).then_some(ROOT),
                },
            };
            let Some(scope) = scope else { continue };
            let matched = prepared.matched(&read(&root.words));
            let mut ids = volume.find(prepared, &root.path, scope, SEARCH_THREADS, &matched);
            let length = |&id: &u32| volume.folded_name(id).len();
            shortest(&mut ids, limit, length);
            hits.extend(
                ids.into_iter()
                    .map(|id| (length(&id), volume.hit(&root.path, id))),
            );
        }
        shortest(&mut hits, limit, |hit| hit.0);
        (hits.into_iter().map(|(_, hit)| hit).collect(), complete)
    }

    pub fn known_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = Vec::new();
        for root in read(&self.roots).iter() {
            for tag in read(&root.volume).tags_in_use() {
                if !tags.iter().any(|known| known == tag) {
                    tags.push(tag.to_owned());
                }
            }
        }
        tags
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        let _ = self.engine.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Engine {
    roots: Arc<RwLock<Vec<Arc<Root>>>>,
    counters: Arc<Counters>,
    idle: Arc<Idle>,
    config: Config,
    cache: Option<PathBuf>,
    work: Sender<Work>,
    jobs: HashMap<(usize, u32), Job>,
    live: VecDeque<(usize, u32)>,
    crawl: VecDeque<(usize, u32)>,
    pending: Vec<usize>,
    generation: Vec<u32>,
    dirty: Vec<bool>,
    journaled: Vec<Option<u64>>,
    in_flight: usize,
    gathered: HashSet<(usize, u32)>,
    gathered_since: Option<Instant>,
    watch: Option<system::IndexWatch>,
    marked: HashSet<u64>,
    unwatched: HashSet<(usize, u32)>,
    changed_at: Instant,
    battery: (bool, Option<Instant>),
    rescan_at: Instant,
    added: u64,
    opened: HashSet<PathBuf>,
    home: Option<Option<(PathBuf, (u64, u64))>>,
    settings: Haibara,
    excluded: Arc<[PathBuf]>,
    changed: Box<dyn Fn() + Send>,
    notify: bool,
    extractor: Option<PathBuf>,
    outbox: Sender<Message>,
    content_scan: bool,
    extracting: bool,
    extractor_starts: u8,
    words_full: Vec<bool>,
}

fn token(root: usize, generation: u32, folder: u32) -> u64 {
    (root as u64) << 56 | u64::from(generation & 0xff_ffff) << 32 | u64::from(folder)
}

impl Engine {
    fn run(mut self, inbox: Receiver<Message>) {
        loop {
            self.dispatch();
            self.publish_idle();
            let wait = match self.gathered_since {
                Some(since) => GATHER.saturating_sub(since.elapsed()),
                None if self.saves() => TICK,
                None if self.waits() => match self.held() {
                    true => self.config.battery_check.max(TICK),
                    false => TICK,
                },
                None => self.rescan_at.saturating_duration_since(Instant::now()),
            };
            match inbox.recv_timeout(wait) {
                #[cfg(test)]
                Ok(Message::Add(path, fs)) => {
                    self.add(path, fs);
                    self.added += 1;
                }
                Ok(Message::Open(path)) => {
                    if self.opened.len() >= OPENED {
                        self.opened.clear();
                    }
                    if self.opened.insert(path.clone())
                        && let Some(fs) = system::index_volume(&path)
                        && matches!(fs.class, FsClass::Local | FsClass::Volatile)
                    {
                        let home = self.home.get_or_insert_with(|| {
                            let home = xdg::home()?;
                            let id = system::index_volume(&home)?.id;
                            Some((home, id))
                        });
                        let root = crawl_root(&fs, home.as_ref());
                        self.add(root, fs);
                    }
                    self.added += 1;
                }
                Ok(Message::Watch(token)) => self.changed(token),
                Ok(Message::Done(work, outcome)) => self.done(work, outcome),
                Ok(Message::Extracted(batch)) => self.extracted(batch),
                Ok(Message::Flush(done)) => {
                    self.save(true);
                    let _ = done.send(());
                }
                Ok(Message::Settings(settings)) => self.configure(settings),
                Ok(Message::Rebuild) => self.rebuild(),
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tick();
            if std::mem::take(&mut self.notify) {
                (self.changed)();
            }
        }
        self.save(true);
    }

    fn root(&self, index: usize) -> Arc<Root> {
        read(&self.roots)[index].clone()
    }

    fn on_battery(&mut self) -> bool {
        if self
            .battery
            .1
            .is_none_or(|at| at.elapsed() >= self.config.battery_check)
        {
            self.battery = ((self.config.on_battery)(), Some(Instant::now()));
        }
        self.battery.0
    }

    fn held(&mut self) -> bool {
        self.settings.paused || self.on_battery()
    }

    fn waits(&self) -> bool {
        let content = self.counters.content_state.load(Ordering::Relaxed);
        !self.jobs.is_empty()
            || content == ContentState::Paused as u8
            || self.content_scan && content != ContentState::Disabled as u8
    }

    fn needs_save(&self, index: usize) -> bool {
        self.dirty[index]
            && match wasteful(&read(&self.root(index).volume)) {
                true => self.settled(),
                false => self.journaled[index].is_none(),
            }
    }

    fn settled(&self) -> bool {
        self.jobs.is_empty() && self.in_flight == 0 && self.gathered.is_empty()
    }

    fn saves(&self) -> bool {
        (0..self.dirty.len()).any(|index| self.needs_save(index))
    }

    fn quiet(&mut self) -> bool {
        self.in_flight == 0
            && self.gathered.is_empty()
            && self.live.is_empty()
            && (self.jobs.is_empty() || self.held())
    }

    fn publish_idle(&mut self) {
        let idle = self.quiet();
        let state = match (idle, self.jobs.is_empty()) {
            (false, _) => State::Crawling,
            (true, false) => State::Paused,
            (true, true) => State::Idle,
        };
        let pending = self.jobs.len() as u64 + self.in_flight as u64;
        let published = self.counters.state.swap(state as u8, Ordering::Relaxed);
        if published != state as u8 {
            self.notify = true;
        }
        self.counters.pending.store(pending, Ordering::Relaxed);
        let mut state = lock(&self.idle.state);
        if *state != (idle, self.added) {
            *state = (idle, self.added);
            self.idle.changed.notify_all();
        }
    }

    fn queue(&mut self, root: usize, folder: u32, job: Job, live: bool) {
        match self.jobs.entry((root, folder)) {
            Entry::Occupied(mut queued) => {
                let merged = queued.get().merge(job);
                queued.insert(merged);
                if !live {
                    return;
                }
            }
            Entry::Vacant(slot) => {
                slot.insert(job);
                self.pending[root] += 1;
            }
        }
        match live {
            true => self.live.push_back((root, folder)),
            false => self.crawl.push_back((root, folder)),
        }
    }

    fn finish(&mut self, root: usize) {
        self.pending[root] -= 1;
        if self.pending[root] == 0 {
            self.root(root).ready.store(true, Ordering::Relaxed);
        }
    }

    fn dispatch(&mut self) {
        while self.in_flight < IN_FLIGHT {
            let key = match self.live.pop_front() {
                Some(key) => key,
                None if self.crawl.is_empty() || self.held() => break,
                None => match self.crawl.pop_front() {
                    Some(key) => key,
                    None => break,
                },
            };
            let Some(job) = self.jobs.remove(&key) else {
                continue;
            };
            let (index, folder) = key;
            let root = self.root(index);
            let target = {
                let volume = read(&root.volume);
                (!root.gone.load(Ordering::Relaxed) && volume.entered(folder)).then(|| {
                    let check = matches!(job, Job::Check { .. }).then(|| volume.stamp(folder));
                    (volume.path(&root.path, folder), check)
                })
            };
            let Some((path, check)) = target else {
                self.finish(index);
                continue;
            };
            self.mark(index, folder, &path);
            let work = Work {
                root: index,
                folder,
                path,
                device: root.device,
                check,
                job,
                generation: self.generation[index],
                excluded: Arc::clone(&self.excluded),
            };
            if self.work.send(work).is_err() {
                return;
            }
            self.in_flight += 1;
        }
    }

    fn done(&mut self, work: Work, outcome: io::Result<Outcome>) {
        self.in_flight -= 1;
        if work.generation != self.generation[work.root] {
            return;
        }
        let root = self.root(work.root);
        if !read(&root.volume).alive(work.folder) {
            self.finish(work.root);
            return;
        }
        match outcome {
            Err(_) => {}
            Ok(Outcome::Gone) if work.folder == ROOT => self.lose(work.root),
            Ok(Outcome::Gone) => {
                self.journal(work.root, &work.path, |folder| Record::Gone { folder });
                let removed = write(&root.volume).forget(work.folder);
                self.unmark(work.root, &removed);
                self.touch(work.root);
            }
            Ok(Outcome::Same) => {
                self.counters.checked.fetch_add(1, Ordering::Relaxed);
                if work.job.deep() {
                    let subfolders = read(&root.volume).subfolders(work.folder);
                    for folder in subfolders {
                        self.queue(work.root, folder, Job::Check { descend: true }, false);
                    }
                }
            }
            Ok(Outcome::Listed(stamp, children, own_tags)) => {
                if work.check.is_some() {
                    self.counters.checked.fetch_add(1, Ordering::Relaxed);
                }
                self.counters.read.fetch_add(1, Ordering::Relaxed);
                self.journal(work.root, &work.path, |folder| Record::Listed {
                    folder,
                    stamp,
                    tags: own_tags.clone(),
                    children: children.clone(),
                });
                let applied = {
                    let mut volume = write(&root.volume);
                    if work.folder != ROOT {
                        volume.set_tags(work.folder, &own_tags);
                    }
                    volume.apply(work.folder, stamp, children)
                };
                if applied.truncated {
                    root.full.store(true, Ordering::Relaxed);
                }
                self.unmark(work.root, &applied.removed);
                for (folder, changed) in applied.subfolders {
                    match changed {
                        _ if work.job == Job::Relist => {
                            self.queue(work.root, folder, Job::Relist, false)
                        }
                        true => self.queue(work.root, folder, Job::Read { verify: true }, false),
                        false if work.job.deep() => {
                            self.queue(work.root, folder, Job::Check { descend: true }, false)
                        }
                        false => {}
                    }
                }
                self.touch(work.root);
            }
        }
        self.finish(work.root);
    }

    fn lose(&mut self, index: usize) {
        let root = self.root(index);
        self.save_root(index, true);
        root.gone.store(true, Ordering::Relaxed);
        root.ready.store(false, Ordering::Relaxed);
        *write(&root.volume) = Volume::default();
        *write(&root.words) = Words::default();
        self.forget_marks(index);
        self.generation[index] = self.generation[index].wrapping_add(1);
        self.opened.clear();
        self.notify = true;
    }

    fn journal(&mut self, index: usize, path: &Path, record: impl FnOnce(PathBuf) -> Record) {
        let root = self.root(index);
        let folder = path.strip_prefix(&root.path).map(Path::to_path_buf);
        self.journaled[index] = match (&root.file, self.journaled[index], folder) {
            (Some(file), Some(bytes), Ok(folder))
                if root.ready.load(Ordering::Relaxed) && bytes < journal::MAX_BYTES =>
            {
                journal::append(file, &record(folder))
                    .ok()
                    .map(|written| bytes + written)
            }
            _ => None,
        };
    }

    fn touch(&mut self, root: usize) {
        self.content_scan = true;
        self.dirty[root] = true;
        self.changed_at = Instant::now();
        self.notify = true;
    }

    fn mark(&mut self, root: usize, folder: u32, path: &Path) {
        let token = token(root, self.generation[root], folder);
        if self.marked.contains(&token) || self.unwatched.contains(&(root, folder)) {
            return;
        }
        match &self.watch {
            Some(watch) if watch.add(path, token) => self.marked.insert(token),
            _ => self.unwatched.insert((root, folder)),
        };
    }

    fn unmark(&mut self, root: usize, folders: &[u32]) {
        for &folder in folders {
            let token = token(root, self.generation[root], folder);
            if self.marked.remove(&token)
                && let Some(watch) = &self.watch
            {
                watch.remove(token);
            }
            self.unwatched.remove(&(root, folder));
        }
    }

    fn forget_marks(&mut self, root: usize) {
        let mine: Vec<u64> = self
            .marked
            .iter()
            .copied()
            .filter(|token| (token >> 56) as usize == root)
            .collect();
        for token in mine {
            self.marked.remove(&token);
            if let Some(watch) = &self.watch {
                watch.remove(token);
            }
        }
        self.unwatched.retain(|&(index, _)| index != root);
    }

    fn changed(&mut self, token: Option<(u64, bool)>) {
        let Some((token, own)) = token else {
            for root in 0..self.pending.len() {
                self.queue(root, ROOT, Job::Relist, true);
            }
            return;
        };
        let (root, generation, folder) = (
            (token >> 56) as usize,
            (token >> 32) as u32 & 0xff_ffff,
            token as u32,
        );
        if root >= self.generation.len() {
            return;
        }
        if generation != self.generation[root] & 0xff_ffff {
            self.queue(root, ROOT, Job::Check { descend: true }, true);
            return;
        }
        self.gathered.insert((root, folder));
        if own && folder != ROOT {
            let parent = read(&read(&self.roots)[root].volume).parent[folder as usize];
            self.gathered.insert((root, parent));
        }
        self.gathered_since.get_or_insert_with(Instant::now);
    }

    fn tick(&mut self) {
        self.extract();
        let now = Instant::now();
        if self
            .gathered_since
            .is_some_and(|since| now.duration_since(since) >= GATHER)
        {
            self.gathered_since = None;
            for (root, folder) in std::mem::take(&mut self.gathered) {
                self.queue(root, folder, Job::Read { verify: false }, true);
            }
        }
        if now >= self.rescan_at {
            self.rescan_at = now + self.config.rescan;
            for full in &mut self.words_full {
                self.content_scan |= std::mem::take(full);
            }
            let unwatched: Vec<(usize, u32)> = self.unwatched.iter().copied().collect();
            for (root, folder) in unwatched {
                self.queue(root, folder, Job::Read { verify: false }, false);
            }
        }
        if now.duration_since(self.changed_at) >= self.config.save_after
            && self.saves()
            && self.quiet()
        {
            self.save(false);
        }
    }

    fn publish_content(&mut self, state: ContentState) {
        if self
            .counters
            .content_state
            .swap(state as u8, Ordering::Relaxed)
            != state as u8
        {
            self.notify = true;
        }
    }

    fn resting(&self) -> ContentState {
        match self.words_full.contains(&true) {
            true => ContentState::Full,
            false => ContentState::Idle,
        }
    }

    fn extract(&mut self) {
        if self.extracting {
            return;
        }
        let refused = self.counters.sandbox.load(Ordering::Relaxed) == Sandbox::Refused as u8;
        let Some(program) = self
            .extractor
            .clone()
            .filter(|_| !refused && self.extractor_starts < EXTRACTOR_STARTS)
        else {
            return self.publish_content(ContentState::Disabled);
        };
        if self.counters.content_pending.load(Ordering::Relaxed) == 0 && !self.content_scan {
            return self.publish_content(self.resting());
        }
        if self.held() || !self.quiet() || !system::idle() {
            return self.publish_content(ContentState::Paused);
        }
        if !std::mem::take(&mut self.content_scan) {
            return self.publish_content(self.resting());
        }
        let Some((root, picked)) = self.next_batch() else {
            return self.publish_content(self.resting());
        };
        self.publish_content(ContentState::Extracting);
        self.extracting = true;
        let generation = self.generation[root];
        let top = self.root(root).path.clone();
        let outbox = self.outbox.clone();
        std::thread::spawn(move || {
            let (code, documents): (Vec<Picked>, Vec<Picked>) = picked
                .into_iter()
                .partition(|(.., path)| in_repository(&top, path));
            let (mut files, listed): (Vec<_>, Vec<_>) = documents
                .into_iter()
                .map(|(id, seen, format, path)| ((id, seen), (format, path)))
                .unzip();
            let mut ran = extraction::run(&program, &listed);
            for (id, seen, ..) in code {
                files.push((id, seen));
                ran.outcomes.push(extraction::Outcome::Text(String::new()));
            }
            let _ = outbox.send(Message::Extracted(Batch {
                root,
                generation,
                files,
                ran,
            }));
        });
    }

    fn next_batch(&mut self) -> Option<(usize, Vec<Picked>)> {
        let roots: Vec<Arc<Root>> = read(&self.roots).clone();
        let (mut pending, mut batch) = (0, None);
        for (index, root) in roots.iter().enumerate() {
            if root.gone.load(Ordering::Relaxed)
                || !root.ready.load(Ordering::Relaxed)
                || self.words_full[index]
            {
                continue;
            }
            let (volume, words) = (read(&root.volume), read(&root.words));
            let (mut files, mut bytes) = (Vec::new(), 0);
            for id in 1..volume.slots() as u32 {
                let size = volume.size[id as usize];
                if !volume.alive(id)
                    || volume.kind(id) != Kind::File
                    || size == 0
                    || size > MAX_FILE
                {
                    continue;
                }
                let Some(format) = content::format(content::of(Kind::File, volume.name(id))) else {
                    continue;
                };
                let seen = Seen {
                    stamp: volume.stamp(id),
                    size,
                };
                if !words.needs(id, seen) {
                    continue;
                }
                pending += 1;
                if batch.is_none()
                    && files.len() < BATCH_FILES
                    && (files.is_empty() || bytes + size <= BATCH_BYTES)
                {
                    let path = volume.path(&root.path, id);
                    if path.as_os_str().len() > haibara::frame::MAX_PATH {
                        pending -= 1;
                        continue;
                    }
                    bytes += size;
                    files.push((id, seen, format, path));
                }
            }
            if batch.is_none() && !files.is_empty() {
                batch = Some((index, files));
            }
        }
        self.counters
            .content_pending
            .store(pending, Ordering::Relaxed);
        batch
    }

    fn extracted(&mut self, batch: Batch) {
        self.extracting = false;
        self.content_scan = true;
        let Batch {
            root: index,
            generation,
            files,
            ran,
        } = batch;
        match ran.confinement {
            None => self.extractor_starts += 1,
            Some(confinement) => {
                self.extractor_starts = 0;
                let sandbox = Sandbox::of(confinement);
                if self.counters.sandbox.swap(sandbox as u8, Ordering::Relaxed) != sandbox as u8 {
                    self.notify = true;
                    if sandbox != Sandbox::Confined {
                        eprintln!("haibarad: content extractor {}", sandbox.name());
                    }
                }
            }
        }
        if generation != self.generation[index] {
            return;
        }
        let root = self.root(index);
        for ((id, seen), outcome) in files.into_iter().zip(ran.outcomes) {
            let path = read(&root.volume).path(&root.path, id);
            match outcome {
                extraction::Outcome::Text(text) => {
                    let found = words::tokens(&text);
                    self.journal(index, &path, |file| Record::Text {
                        file,
                        seen,
                        words: found.clone(),
                    });
                    let volume = read(&root.volume);
                    let mut words = write(&root.words);
                    if !words.set(id, seen, &found) {
                        words.retain(|id| volume.alive(id));
                        self.words_full[index] = !words.set(id, seen, &found);
                    }
                }
                extraction::Outcome::Failed => {
                    self.journal(index, &path, |file| Record::Strike { file, seen });
                    write(&root.words).strike(id, seen);
                }
                extraction::Outcome::Skipped => {}
            }
        }
        self.touch(index);
        if self.journaled[index].is_none() {
            self.save_root(index, false);
        }
    }

    fn add(&mut self, path: PathBuf, fs: Fs) {
        let existing = read(&self.roots).iter().position(|root| root.id == fs.id);
        if existing.is_some_and(|index| !self.root(index).gone.load(Ordering::Relaxed)) {
            return;
        }
        let Ok(metadata) = fs::metadata(&path) else {
            return;
        };
        let file = match (fs.class, &self.cache) {
            (FsClass::Local, Some(cache)) => {
                Some(cache.join(format!("{:016x}-{:016x}.idx", fs.id.0, fs.id.1)))
            }
            _ => None,
        };
        let mut replayed = false;
        let mut words = Words::default();
        let saved = file.as_ref().and_then(|file| {
            let bytes = fs::read(file).ok()?;
            let mut saved =
                format::decode(&bytes).filter(|saved| saved.id == fs.id && saved.root == path);
            match &mut saved {
                None => {
                    _ = fs::remove_file(file);
                    _ = fs::remove_file(words_file(file));
                    journal::remove(file);
                }
                Some(saved) => {
                    let records =
                        journal::decode(&fs::read(journal::file(file)).unwrap_or_default());
                    replayed = !records.is_empty();
                    if !replayed {
                        journal::remove(file);
                    }
                    words = fs::read(words_file(file))
                        .ok()
                        .and_then(|bytes| Words::decode(&bytes, &saved.volume))
                        .unwrap_or_default();
                    journal::replay(&mut saved.volume, &mut words, records);
                    for kept in [file.clone(), words_file(file)] {
                        let opened = fs::File::options().append(true).open(kept);
                        let _ = opened.and_then(|opened| opened.set_modified(SystemTime::now()));
                    }
                }
            }
            saved
        });
        let root = Root {
            ready: AtomicBool::new(saved.is_some()),
            volume: RwLock::new(saved.map_or_else(Volume::default, |saved| saved.volume)),
            words: RwLock::new(words),
            path,
            id: fs.id,
            file,
            device: metadata.dev(),
            full: AtomicBool::new(false),
            gone: AtomicBool::new(false),
        };
        if let Some(index) = existing {
            self.reset(index, root);
            self.dirty[index] |= replayed;
            self.journaled[index] = (!replayed).then_some(0);
            return;
        }
        let index = {
            let mut roots = write(&self.roots);
            if roots.len() > usize::from(u8::MAX) {
                return;
            }
            roots.push(Arc::new(root));
            roots.len() - 1
        };
        self.pending.push(0);
        self.generation.push(0);
        self.words_full.push(false);
        self.dirty.push(replayed);
        self.journaled.push((!replayed).then_some(0));
        self.queue(index, ROOT, Job::Check { descend: true }, false);
    }

    fn reset(&mut self, index: usize, root: Root) {
        self.forget_marks(index);
        write(&self.roots)[index] = Arc::new(root);
        self.generation[index] = self.generation[index].wrapping_add(1);
        self.jobs.retain(|&(at, _), _| at != index);
        self.pending[index] = 0;
        self.words_full[index] = false;
        self.queue(index, ROOT, Job::Check { descend: true }, false);
    }

    fn rebuild(&mut self) {
        let roots: Vec<Arc<Root>> = read(&self.roots).clone();
        for (index, root) in roots.iter().enumerate() {
            if root.gone.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(file) = &root.file {
                let _ = fs::remove_file(file);
                let _ = fs::remove_file(words_file(file));
                journal::remove(file);
            }
            self.reset(
                index,
                Root {
                    path: root.path.clone(),
                    id: root.id,
                    file: root.file.clone(),
                    device: root.device,
                    volume: RwLock::default(),
                    words: RwLock::default(),
                    ready: AtomicBool::new(false),
                    full: AtomicBool::new(false),
                    gone: AtomicBool::new(false),
                },
            );
            self.touch(index);
        }
    }

    fn configure(&mut self, settings: Haibara) {
        let excluded_changed = settings.excluded != self.settings.excluded;
        self.excluded = Arc::from(settings.excluded.as_slice());
        self.settings = settings;
        if excluded_changed {
            self.rebuild();
        }
    }

    fn save_root(&mut self, index: usize, always: bool) {
        if !self.dirty[index] {
            return;
        }
        let root = self.root(index);
        let waste = wasteful(&read(&root.volume));
        let compacts = waste && self.settled();
        let compaction_waits = waste && !compacts;
        if compaction_waits && !always {
            return;
        }
        if root.file.is_none() && !compacts {
            self.dirty[index] = compaction_waits;
            return;
        }
        let bytes = format::encode(root.id, &root.path, &read(&root.volume));
        let words = read(&root.words).encode(&read(&root.volume));
        if let Some(file) = &root.file {
            if write_atomic(file, &bytes)
                .and_then(|()| write_atomic(&words_file(file), &words))
                .is_err()
            {
                self.changed_at = Instant::now();
                return;
            }
            journal::remove(file);
            self.journaled[index] = Some(0);
            self.counters.saved.fetch_add(1, Ordering::Relaxed);
        }
        self.dirty[index] = compaction_waits;
        if compacts {
            let Some(saved) = format::decode(&bytes) else {
                return;
            };
            {
                let mut volume = write(&root.volume);
                *write(&root.words) = Words::decode(&words, &saved.volume).unwrap_or_default();
                *volume = saved.volume;
            }
            self.forget_marks(index);
            self.generation[index] = self.generation[index].wrapping_add(1);
            let folders: Vec<(u32, PathBuf)> = {
                let volume = read(&root.volume);
                volume
                    .folders()
                    .into_iter()
                    .map(|id| (id, volume.path(&root.path, id)))
                    .collect()
            };
            for (folder, path) in folders {
                self.mark(index, folder, &path);
            }
        }
    }

    fn save(&mut self, always: bool) {
        for index in 0..self.dirty.len() {
            if always || self.needs_save(index) {
                self.save_root(index, always);
            }
        }
    }
}

fn wasteful(volume: &Volume) -> bool {
    volume.slots() - volume.live() > volume.live() / 4
}

pub fn locate(arguments: &[String]) {
    let mut query = Query::default();
    let mut words = Vec::new();
    let mut tags = false;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--prefix" => query.mode = Match::Prefix,
            "--files" => query.kinds |= Kind::File.bit(),
            "--folders" => query.kinds |= Kind::Folder.bit(),
            "--tag" => query.tag = arguments.next().cloned(),
            "--in" => query.scope = arguments.next().map(PathBuf::from),
            "--tags" => tags = true,
            "--predicate" => {
                match ctappearance::query::parse(arguments.next().map_or("", String::as_str)) {
                    Ok(predicate) => query.predicate = Some(predicate),
                    Err(error) => {
                        eprintln!("haibarad: {error}");
                        std::process::exit(2);
                    }
                }
            }
            word => words.push(word.to_owned()),
        }
    }
    query.text = words.join(" ");
    let prepared = match Prepared::new(&query) {
        Ok(prepared) => prepared,
        Err(error) => {
            eprintln!("haibarad: {error}");
            std::process::exit(2);
        }
    };
    let index = Index::start(Haibara::load(), || {});
    if let Some(scope) = &query.scope {
        index.add_root(scope);
    }
    let begun = Instant::now();
    index.wait_idle();
    let updated = begun.elapsed();
    let begun = Instant::now();
    let mut out = io::stdout().lock();
    let mut count = 0;
    let complete = match tags {
        true => {
            for tag in index.known_tags() {
                count += 1;
                let _ = writeln!(out, "{tag}");
            }
            true
        }
        false => {
            let (hits, complete) = index.hits(&prepared, query.scope.as_deref(), usize::MAX);
            count = hits.len();
            for hit in hits {
                let _ = writeln!(out, "{}", hit.path.display());
            }
            complete
        }
    };
    let searched = begun.elapsed();
    index.flush();
    let roots = read(&index.roots);
    let (names, bytes) = roots.iter().fold((0, 0), |(names, bytes), root| {
        let volume = read(&root.volume);
        (
            names + volume.live(),
            bytes + volume.bytes() + read(&root.words).bytes(),
        )
    });
    eprintln!(
        "found={count} complete={complete} search_ms={:.2} update_ms={} volumes={} names={names} ram_bytes={bytes} \
         folders_read={} folders_checked={} saves={}",
        searched.as_secs_f64() * 1000.0,
        updated.as_millis(),
        roots.len(),
        index.counters.read.load(Ordering::Relaxed),
        index.counters.checked.load(Ordering::Relaxed),
        index.counters.saved.load(Ordering::Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: Config = Config {
        save_after: Duration::ZERO,
        rescan: Duration::from_secs(3600),
        battery_check: Duration::ZERO,
        on_battery: || false,
    };

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("malaysia-search-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn index(cache: &Path) -> Index {
        Index::new(
            Some(cache.to_path_buf()),
            CONFIG,
            Haibara::default(),
            Box::new(|| {}),
        )
    }

    fn local(root: &Path) -> Fs {
        Fs {
            id: (7, 1),
            class: FsClass::Local,
            mount: root.to_path_buf(),
        }
    }

    fn hits(index: &Index, query: &Query) -> (Vec<Hit>, bool) {
        index.hits(
            &Prepared::new(query).unwrap(),
            query.scope.as_deref(),
            usize::MAX,
        )
    }

    fn names(index: &Index, query: Query) -> Vec<String> {
        let mut names: Vec<String> = hits(index, &query)
            .0
            .into_iter()
            .map(|hit| hit.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn text(text: &str) -> Query {
        Query {
            text: text.into(),
            ..Query::default()
        }
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("Docs/Deep")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        for file in [
            "Docs/Ünïcode.txt",
            "Docs/Deep/report.pdf",
            "Docs/Secret.txt",
            "readme.md",
            ".git/config",
        ] {
            fs::write(root.join(file), file).unwrap();
        }
        fs::write(root.join("Docs/.hidden"), "Secret.txt\n").unwrap();
        let fifo =
            std::ffi::CString::new(root.join("Docs/Deep/.hidden").into_os_string().into_vec());
        assert_eq!(unsafe { libc::mkfifo(fifo.unwrap().as_ptr(), 0o600) }, 0);
    }

    #[test]
    fn a_crawl_indexes_names_and_leaves_hidden_items_out() {
        let scratch = Scratch::new("crawl");
        let root = scratch.0.join("root");
        tree(&root);
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(names(&index, text("unicode")), ["Ünïcode.txt"]);
        assert_eq!(
            names(&index, text("")),
            ["Deep", "Docs", "readme.md", "report.pdf", "Ünïcode.txt"]
        );
        assert!(
            names(&index, text("secret")).is_empty() && names(&index, text("config")).is_empty()
        );
        let scoped = |folder: &str| Query {
            scope: Some(root.join(folder)),
            ..text("")
        };
        assert_eq!(names(&index, scoped("Docs/Deep")), ["report.pdf"]);
        assert!(hits(&index, &scoped("Docs/Deep")).1);
        assert!(
            !hits(&index, &scoped(".git")).1,
            "a hidden folder is not covered"
        );
        assert!(
            !hits(&index, &text("readme")).1,
            "no scope: not everything is indexed"
        );
    }

    #[test]
    fn a_folder_tagged_as_a_cache_is_named_but_its_contents_are_left_out() {
        let scratch = Scratch::new("cachedir");
        let root = scratch.0.join("root");
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("target/CACHEDIR.TAG"), CACHEDIR_SIGNATURE).unwrap();
        fs::write(root.join("target/output.o"), "object").unwrap();
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(names(&index, text("")), ["target"]);
    }

    #[test]
    fn a_file_is_in_a_repository_when_a_folder_between_it_and_the_crawl_root_holds_one() {
        let scratch = Scratch::new("repository");
        let root = scratch.0.join("root");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("project/.git")).unwrap();
        assert!(in_repository(&root, &root.join("project/README.md")));
        assert!(in_repository(&root, &root.join("project/docs/guide.md")));
        assert!(!in_repository(&root, &root.join("Docs/contrato.pdf")));
        assert!(!in_repository(&root, &root.join("notas.txt")));
    }

    #[test]
    fn a_crawl_held_on_battery_goes_on_once_the_charger_is_plugged_in() {
        static ON_BATTERY: AtomicBool = AtomicBool::new(true);
        let scratch = Scratch::new("battery");
        let root = scratch.0.join("root");
        tree(&root);
        let index = Index::new(
            Some(scratch.0.join("cache")),
            Config {
                on_battery: || ON_BATTERY.load(Ordering::Relaxed),
                ..CONFIG
            },
            Haibara::default(),
            Box::new(|| {}),
        );
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(index.status().0, State::Paused);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(names(&index, text("report")).is_empty());
        ON_BATTERY.store(false, Ordering::Relaxed);
        let begun = Instant::now();
        while names(&index, text("report")).is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(5), "still held");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_restart_reads_only_folders_whose_stamp_changed() {
        let scratch = Scratch::new("resume");
        let root = scratch.0.join("root");
        let cache = scratch.0.join("cache");
        tree(&root);
        let first = index(&cache);
        first.add(root.clone(), local(&root));
        first.wait_idle();
        assert_eq!(first.counters.read.load(Ordering::Relaxed), 3);
        drop(first);
        let file = cache.join(format!("{:016x}-{:016x}.idx", 7, 1));
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(
            (
                mode & 0o777,
                fs::metadata(&cache).unwrap().permissions().mode() & 0o777
            ),
            (0o600, 0o700)
        );

        let second = index(&cache);
        assert!(
            names(&second, text("")).is_empty(),
            "nothing before the root is added"
        );
        second.add(root.clone(), local(&root));
        second.wait_idle();
        assert_eq!(second.counters.read.load(Ordering::Relaxed), 0);
        assert_eq!(second.counters.checked.load(Ordering::Relaxed), 3);
        assert_eq!(names(&second, text("report")), ["report.pdf"]);
        drop(second);

        fs::write(root.join("Docs/Deep/new.txt"), "").unwrap();
        let third = index(&cache);
        third.add(root.clone(), local(&root));
        third.wait_idle();
        assert_eq!(third.counters.read.load(Ordering::Relaxed), 1);
        assert_eq!(names(&third, text("new")), ["new.txt"]);
        drop(third);
        fs::remove_dir_all(root.join("Docs/Deep")).unwrap();
        let fourth = index(&cache);
        fourth.add(root.clone(), local(&root));
        fourth.wait_idle();
        assert_eq!(fourth.counters.read.load(Ordering::Relaxed), 1);
        assert!(names(&fourth, text("report")).is_empty());
    }

    #[test]
    fn a_damaged_file_is_rebuilt_from_the_disk() {
        let scratch = Scratch::new("damaged");
        let root = scratch.0.join("root");
        let cache = scratch.0.join("cache");
        tree(&root);
        fs::create_dir_all(&cache).unwrap();
        let file = cache.join(format!("{:016x}-{:016x}.idx", 7, 1));
        fs::write(&file, b"MALAYIDX garbage").unwrap();
        let index = index(&cache);
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(index.counters.read.load(Ordering::Relaxed), 3);
        index.flush();
        let saved = format::decode(&fs::read(&file).unwrap()).unwrap();
        assert_eq!((saved.id, saved.root), ((7, 1), root));
    }

    #[test]
    fn a_change_in_the_journal_does_not_rewrite_the_index_and_is_there_after_a_crash() {
        let scratch = Scratch::new("quiet");
        let root = scratch.0.join("root");
        let cache = scratch.0.join("cache");
        tree(&root);
        let index = self::index(&cache);
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(index.counters.saved.load(Ordering::Relaxed), 1);
        let readme = read(&read(&index.roots)[0].volume)
            .lookup(Path::new("readme.md"))
            .unwrap();
        let seen = Seen { stamp: 1, size: 1 };
        let batch = Batch {
            root: 0,
            generation: 0,
            files: vec![(readme, seen)],
            ran: Ran {
                confinement: None,
                outcomes: vec![extraction::Outcome::Text("quarterly".into())],
            },
        };
        index.engine.send(Message::Extracted(batch)).unwrap();
        fs::write(root.join("Docs/arrived.txt"), "").unwrap();
        index.engine.send(Message::Watch(None)).unwrap();
        let begun = Instant::now();
        while names(&index, text("arrived")).is_empty() {
            assert!(begun.elapsed() < Duration::from_secs(5), "not read again");
            std::thread::sleep(Duration::from_millis(20));
        }
        for _ in 0..3 {
            index.add(root.clone(), local(&root));
            index.wait_idle();
        }
        assert_eq!(index.counters.saved.load(Ordering::Relaxed), 1);

        let crashed = scratch.0.join("crashed");
        fs::create_dir(&crashed).unwrap();
        for file in fs::read_dir(&cache).unwrap().flatten() {
            fs::copy(file.path(), crashed.join(file.file_name())).unwrap();
        }
        let after = self::index(&crashed);
        after.add(root.clone(), local(&root));
        after.wait_idle();
        assert_eq!(after.counters.read.load(Ordering::Relaxed), 0);
        assert_eq!(names(&after, text("arrived")), ["arrived.txt"]);
        let readme = read(&read(&after.roots)[0].volume)
            .lookup(Path::new("readme.md"))
            .unwrap();
        assert!(!read(&read(&after.roots)[0].words).needs(readme, seen));
    }

    #[test]
    fn a_limit_keeps_the_shortest_names_of_all_volumes() {
        let scratch = Scratch::new("limit");
        let (first, second) = (scratch.0.join("first"), scratch.0.join("second"));
        for (root, name) in [
            (&first, "notes-archive.txt"),
            (&first, "notes-backup.txt"),
            (&first, "notes.txt"),
            (&second, "note"),
        ] {
            fs::create_dir_all(root).unwrap();
            fs::write(root.join(name), "").unwrap();
        }
        let index = index(&scratch.0.join("cache"));
        index.add(first.clone(), local(&first));
        let other = Fs {
            id: (7, 2),
            ..local(&second)
        };
        index.add(second.clone(), other);
        index.wait_idle();
        let (hits, _) = index.hits(&Prepared::new(&text("note")).unwrap(), None, 2);
        let mut paths: Vec<PathBuf> = hits.into_iter().map(|hit| hit.path).collect();
        paths.sort();
        assert_eq!(paths, [first.join("notes.txt"), second.join("note")]);
    }

    #[test]
    fn live_changes_reach_the_index() {
        let scratch = Scratch::new("live");
        let root = scratch.0.join("root");
        tree(&root);
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        let live = !read(&index.roots).is_empty() && system::IndexWatch::new(|_| {}).is_ok();
        if !live {
            return;
        }
        fs::write(root.join("Docs/arrived.txt"), "").unwrap();
        fs::remove_file(root.join("readme.md")).unwrap();
        let begun = Instant::now();
        while names(&index, text("arrived")).is_empty() || !names(&index, text("readme")).is_empty()
        {
            assert!(begun.elapsed() < Duration::from_secs(5), "no live update");
            std::thread::sleep(Duration::from_millis(20));
        }
        if system::set_tags(&root.join("Docs/Deep"), &["Green".into()]).is_ok() {
            let begun = Instant::now();
            while index.tags_within(&root) != Some(vec!["Green".into()]) {
                assert!(begun.elapsed() < Duration::from_secs(5), "no live tag");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn tags_are_indexed_when_the_file_system_keeps_them() {
        let scratch = Scratch::new("tags");
        let root = scratch.0.join("root");
        tree(&root);
        if system::set_tags(&root.join("readme.md"), &["Red".into(), "Work".into()]).is_err() {
            return;
        }
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        assert_eq!(index.known_tags(), ["Red", "Work"]);
        let tagged = Query {
            tag: Some("Work".into()),
            scope: Some(root.clone()),
            ..Query::default()
        };
        assert_eq!(names(&index, tagged), ["readme.md"]);
    }

    #[test]
    fn lost_events_recheck_every_folder_and_a_wasteful_table_is_compacted() {
        let scratch = Scratch::new("compact");
        let root = scratch.0.join("root");
        tree(&root);
        for n in 0..40 {
            fs::write(root.join(format!("Docs/file{n}.txt")), "").unwrap();
        }
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        for n in 0..30 {
            fs::remove_file(root.join(format!("Docs/file{n}.txt"))).unwrap();
        }
        fs::write(root.join("Docs/Deep/report.pdf"), "rewritten in place").unwrap();
        let _ = index.engine.send(Message::Watch(None));
        let begun = Instant::now();
        while names(&index, text("file")).len() != 10
            || hits(&index, &text("report")).0[0].size != 18
        {
            assert!(begun.elapsed() < Duration::from_secs(5), "no re-check");
            std::thread::sleep(Duration::from_millis(20));
        }
        index.flush();
        let begun = Instant::now();
        while read(&read(&index.roots)[0].volume).slots() != 16 {
            assert!(
                begun.elapsed() < Duration::from_secs(5),
                "not compacted to the live entries"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(names(&index, text("deep")), ["Deep"]);
    }

    #[test]
    fn measure_and_tags_answer_for_covered_folders() {
        let scratch = Scratch::new("measure");
        let root = scratch.0.join("root");
        tree(&root);
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        let bytes = ("Docs/Ünïcode.txt".len() + "Docs/Deep/report.pdf".len()) as u64;
        let (counted, disk, items) = index.measure(&root.join("Docs")).unwrap();
        assert_eq!(
            (counted, items),
            (bytes, 4),
            "hidden Secret.txt is not counted"
        );
        assert!(disk >= bytes || disk == 0);
        assert_eq!(index.measure(&root.join(".git")), None);
        assert_eq!(index.measure(Path::new("/elsewhere")), None);
        assert_eq!(index.tags_within(&root), Some(Vec::new()));
        let tagged = system::set_tags(&root.join("Docs/Deep/report.pdf"), &["Blue".into()]).is_ok();
        fs::write(root.join("Docs/added.txt"), "").unwrap();
        let begun = Instant::now();
        while names(&index, text("added")).is_empty()
            || (tagged && index.tags_within(&root.join("Docs")) != Some(vec!["Blue".into()]))
        {
            assert!(begun.elapsed() < Duration::from_secs(5), "no live update");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            index
                .tags_within(&root.join("Docs/Deep/report.pdf"))
                .map(|tags| tags.len()),
            Some(0)
        );
    }

    #[test]
    fn an_excluded_folder_is_left_out_after_a_rebuild() {
        let scratch = Scratch::new("excluded");
        let root = scratch.0.join("root");
        tree(&root);
        let index = index(&scratch.0.join("cache"));
        index.add(root.clone(), local(&root));
        index.wait_idle();
        index.configure(Haibara {
            excluded: vec![root.join("Docs/Deep")],
            ..Haibara::default()
        });
        let begun = Instant::now();
        while !names(&index, text("report")).is_empty() || names(&index, text("readme")).is_empty()
        {
            assert!(begun.elapsed() < Duration::from_secs(5), "no rebuild");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(names(&index, text("deep")), Vec::<String>::new());
    }

    #[test]
    fn a_root_that_is_the_whole_disk_leaves_the_nix_store_out() {
        let device = fs::metadata("/").unwrap().dev();
        let top = list(Path::new("/"), device, &[]).unwrap();
        assert!(top.iter().all(|child| child.name != b"nix"));
    }

    #[test]
    fn a_folder_on_another_device_is_listed_but_not_entered() {
        let scratch = Scratch::new("mount");
        tree(&scratch.0);
        let device = fs::metadata(&scratch.0).unwrap().dev();
        let same = list(&scratch.0, device, &[]).unwrap();
        assert!(same.iter().all(|child| !child.mount));
        let other = list(&scratch.0, device.wrapping_add(1), &[]).unwrap();
        let docs = other.iter().find(|child| child.name == b"Docs").unwrap();
        assert!(docs.mount && docs.kind == Kind::Folder);
        assert!(other.iter().all(|child| child.name != b".git"));
    }

    #[test]
    fn the_home_volume_is_crawled_from_home_only() {
        let fs = |mount: &str| Fs {
            id: (1, 0),
            class: FsClass::Local,
            mount: mount.into(),
        };
        let home = (PathBuf::from("/home/ana"), (1, 0));
        assert_eq!(crawl_root(&fs("/"), Some(&home)), home.0);
        assert_eq!(crawl_root(&fs("/System/Volumes/Data"), Some(&home)), home.0);
        let usb = Fs {
            id: (2, 0),
            ..fs("/run/media/ana/USB")
        };
        assert_eq!(crawl_root(&usb, Some(&home)), usb.mount);
        assert_eq!(crawl_root(&fs("/"), None), Path::new("/"));
    }

    #[test]
    fn jobs_merge_into_the_deepest_one() {
        let read = |verify| Job::Read { verify };
        let check = |descend| Job::Check { descend };
        assert_eq!(check(false).merge(check(true)), check(true));
        assert_eq!(check(true).merge(read(false)), read(true));
        assert_eq!(read(false).merge(read(false)), read(false));
        assert_eq!(check(true).merge(Job::Relist), Job::Relist);
        assert_eq!(token(3, 0x1ff_ffff, 9) >> 56, 3);
    }
}
