use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};

use crate::index::{Fs, FsClass};
use crate::rules::{self, Events, Supply};

const BTRFS_SUPER_MAGIC: libc::c_long = 0x9123_683e;
const BTRFS_FIRST_FREE_OBJECTID: u64 = 256;
const BTRFS_IOC_INO_LOOKUP: libc::c_ulong = 0xd000_9412;
const BTRFS_IOC_SUBVOL_GETFLAGS: libc::c_ulong = 0x8008_9419;
const BTRFS_SUBVOL_RDONLY: u64 = 1 << 1;
const IOPRIO_WHO_PROCESS: libc::c_int = 1;
const IOPRIO_CLASS_IDLE: libc::c_int = 3 << 13;
const MAX_HANDLE_SZ: usize = 128;
const TAGS: &std::ffi::CStr = c"user.xdg.tags";

#[repr(C)]
struct InoLookup {
    treeid: u64,
    objectid: u64,
    name: [u8; 4080],
}

fn c_path(path: &Path) -> Option<CString> {
    CString::new(path.as_os_str().as_bytes()).ok()
}

fn open_folder(path: &CString) -> Option<OwnedFd> {
    // SAFETY: `path` is NUL-terminated; a non-negative result is a descriptor this call owns.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
        )
    };
    // SAFETY: as above.
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
}

fn subvolume(path: &CString, btrfs: bool) -> u64 {
    // SAFETY: an all-zero statx is a valid value for the call to fill.
    let mut stx: libc::statx = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is NUL-terminated and `stx` is writable.
    let done = unsafe {
        libc::statx(
            libc::AT_FDCWD,
            path.as_ptr(),
            0,
            libc::STATX_SUBVOL,
            &mut stx,
        )
    } == 0;
    if done && stx.stx_mask & libc::STATX_SUBVOL != 0 {
        return stx.stx_subvol;
    }
    let Some(folder) = btrfs.then(|| open_folder(path)).flatten() else {
        return 0;
    };
    let mut args = InoLookup {
        treeid: 0,
        objectid: BTRFS_FIRST_FREE_OBJECTID,
        name: [0; 4080],
    };
    // SAFETY: `args` matches `struct btrfs_ioctl_ino_lookup_args` and is writable.
    let done = unsafe { libc::ioctl(folder.as_raw_fd(), BTRFS_IOC_INO_LOOKUP, &mut args) } == 0;
    if done { args.treeid } else { 0 }
}

fn read_only_subvolume(point: &Path) -> bool {
    let Some(folder) = c_path(point).and_then(|point| open_folder(&point)) else {
        return false;
    };
    let mut flags = 0u64;
    // SAFETY: the ioctl writes one u64; it fails with EINVAL unless `point` is a subvolume's root.
    let done =
        unsafe { libc::ioctl(folder.as_raw_fd(), BTRFS_IOC_SUBVOL_GETFLAGS, &mut flags) } == 0;
    done && flags & BTRFS_SUBVOL_RDONLY != 0
}

pub fn index_volume(path: &Path) -> Option<Fs> {
    let mountinfo = fs::read_to_string("/proc/self/mountinfo").ok()?;
    let mount = rules::mount_of(&mountinfo, path)?;
    let mut class = rules::class(&mount);
    if !matches!(class, FsClass::Local | FsClass::Volatile) {
        return Some(Fs {
            id: (0, 0),
            class,
            mount: mount.point,
        });
    }
    let c_path = c_path(path)?;
    // SAFETY: all-zero is a valid statfs/statvfs for the calls to fill; `c_path` is NUL-terminated.
    let (mut vfs, mut sfs): (libc::statvfs, libc::statfs) = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    if unsafe { libc::statvfs(c_path.as_ptr(), &mut vfs) | libc::statfs(c_path.as_ptr(), &mut sfs) }
        != 0
    {
        return None;
    }
    let btrfs = sfs.f_type as libc::c_long == BTRFS_SUPER_MAGIC;
    if btrfs && read_only_subvolume(&mount.point) {
        class = FsClass::Snapshot;
    }
    Some(Fs {
        id: (vfs.f_fsid, subvolume(&c_path, btrfs)),
        class,
        mount: mount.point,
    })
}

pub fn idle_priority() {
    // SAFETY: plain syscalls on the calling thread with valid arguments.
    unsafe {
        libc::syscall(
            libc::SYS_ioprio_set,
            IOPRIO_WHO_PROCESS,
            0,
            IOPRIO_CLASS_IDLE,
        );
        let param = libc::sched_param { sched_priority: 0 };
        libc::sched_setscheduler(0, libc::SCHED_IDLE, &param);
    }
}

pub fn idle() -> bool {
    let load: Option<f64> = fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|text| text.split_whitespace().next()?.parse().ok());
    let cpus = std::thread::available_parallelism().map_or(1, usize::from) as f64;
    load.is_some_and(|load| load < (cpus / 2.0).max(1.5))
}

pub fn on_battery() -> bool {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let read = |dir: &Path, name: &str| {
        fs::read_to_string(dir.join(name))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let supplies: Vec<Supply> = entries
        .filter_map(Result::ok)
        .map(|entry| {
            let dir = entry.path();
            Supply {
                kind: read(&dir, "type"),
                online: match read(&dir, "online").as_str() {
                    "1" => Some(true),
                    "0" => Some(false),
                    _ => None,
                },
                status: read(&dir, "status"),
            }
        })
        .collect();
    rules::on_battery(&supplies)
}

#[derive(Default)]
struct Keys {
    tokens: HashMap<Vec<u8>, u64>,
    keys: HashMap<u64, Vec<u8>>,
    counts: [usize; 2],
}

struct Source {
    fd: OwnedFd,
    fanotify: bool,
    capacity: usize,
}

struct Shared {
    sources: Vec<Source>,
    rename: AtomicBool,
    keys: Mutex<Keys>,
}

pub struct IndexWatch {
    shared: Arc<Shared>,
    _stop: io::PipeWriter,
}

const FAN_EVENTS: u64 = libc::FAN_CREATE
    | libc::FAN_DELETE
    | libc::FAN_MOVED_FROM
    | libc::FAN_MOVED_TO
    | libc::FAN_ATTRIB
    | libc::FAN_CLOSE_WRITE
    | libc::FAN_DELETE_SELF
    | libc::FAN_MOVE_SELF
    | libc::FAN_ONDIR
    | libc::FAN_EVENT_ON_CHILD;

const IN_EVENTS: u32 = libc::IN_CREATE
    | libc::IN_DELETE
    | libc::IN_MOVED_FROM
    | libc::IN_MOVED_TO
    | libc::IN_ATTRIB
    | libc::IN_CLOSE_WRITE
    | libc::IN_DELETE_SELF
    | libc::IN_MOVE_SELF
    | libc::IN_ONLYDIR
    | libc::IN_DONT_FOLLOW
    | libc::IN_EXCL_UNLINK;

const AT_HANDLE_FID: libc::c_int = 0x200;

fn limit(file: &str) -> usize {
    let limit = fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse().ok());
    limit.unwrap_or(8192_usize) / 5 * 4
}

fn handle(path: &CString) -> Option<Vec<u8>> {
    #[repr(C)]
    struct Handle {
        bytes: u32,
        kind: i32,
        handle: [u8; MAX_HANDLE_SZ],
    }
    [AT_HANDLE_FID, 0].into_iter().find_map(|flags| {
        let mut handle = Handle {
            bytes: MAX_HANDLE_SZ as u32,
            kind: 0,
            handle: [0; MAX_HANDLE_SZ],
        };
        let mut mount = 0;
        // SAFETY: `Handle` is `struct file_handle` with room for MAX_HANDLE_SZ bytes, as `bytes` says.
        let done = unsafe {
            libc::name_to_handle_at(
                libc::AT_FDCWD,
                path.as_ptr(),
                (&raw mut handle).cast(),
                &mut mount,
                flags,
            )
        } == 0;
        let length = (handle.bytes as usize).min(MAX_HANDLE_SZ);
        done.then(|| rules::handle_key(handle.kind, &handle.handle[..length]))
    })
}

fn open_source(fanotify: bool) -> Option<Source> {
    let flags =
        libc::FAN_CLASS_NOTIF | libc::FAN_CLOEXEC | libc::FAN_NONBLOCK | libc::FAN_REPORT_DFID_NAME;
    // SAFETY: plain syscalls; a non-negative result is a descriptor this call owns.
    let fd = unsafe {
        match fanotify {
            true => libc::fanotify_init(flags, (libc::O_RDONLY | libc::O_CLOEXEC) as u32),
            false => libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC),
        }
    };
    (fd >= 0).then(|| Source {
        // SAFETY: `fd` was just opened and is owned here alone.
        fd: unsafe { OwnedFd::from_raw_fd(fd) },
        fanotify,
        capacity: match fanotify {
            true => limit("/proc/sys/fs/fanotify/max_user_marks"),
            false => limit("/proc/sys/fs/inotify/max_user_watches"),
        },
    })
}

impl Shared {
    fn drain(&self, index: usize, buffer: &mut [u8], changed: &impl Fn(Option<(u64, bool)>)) {
        let source = &self.sources[index];
        loop {
            // SAFETY: `buffer` is writable for its length.
            let read = unsafe {
                libc::read(
                    source.fd.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                )
            };
            let Ok(read) = usize::try_from(read) else {
                return;
            };
            let events: Events = match source.fanotify {
                true => rules::fanotify_events(&buffer[..read]),
                false => rules::inotify_events(&buffer[..read]),
            };
            if events.overflow {
                changed(None);
            }
            let tagged = |key: Vec<u8>| [vec![index as u8], key].concat();
            let mut keys = lock(&self.keys);
            for key in events.ignored {
                if let Some(token) = keys.tokens.remove(&tagged(key)) {
                    keys.keys.remove(&token);
                    keys.counts[index] -= 1;
                }
            }
            let own = events.own.into_iter().map(|key| (key, true));
            let mut tokens: Vec<(u64, bool)> = events
                .changed
                .into_iter()
                .map(|key| (key, false))
                .chain(own)
                .filter_map(|(key, own)| Some((*keys.tokens.get(&tagged(key))?, own)))
                .collect();
            drop(keys);
            tokens.sort_unstable();
            tokens.dedup();
            tokens.into_iter().for_each(|token| changed(Some(token)));
        }
    }

    fn mark(&self, source: &Source, path: &CString) -> Option<Vec<u8>> {
        let fd = source.fd.as_raw_fd();
        if !source.fanotify {
            // SAFETY: `path` is NUL-terminated; the watch is on the inotify descriptor this watch owns.
            let wd = unsafe { libc::inotify_add_watch(fd, path.as_ptr(), IN_EVENTS) };
            return (wd >= 0).then(|| wd.to_ne_bytes().to_vec());
        }
        let mark = |events| {
            let flags = libc::FAN_MARK_ADD | libc::FAN_MARK_ONLYDIR;
            // SAFETY: as above, on the fanotify descriptor.
            unsafe { libc::fanotify_mark(fd, flags, events, libc::AT_FDCWD, path.as_ptr()) == 0 }
        };
        let mut marked = self.rename.load(Ordering::Relaxed) && mark(FAN_EVENTS | libc::FAN_RENAME);
        if !marked && Errno::last() == Errno::EINVAL {
            self.rename.store(false, Ordering::Relaxed);
        }
        marked = marked || mark(FAN_EVENTS);
        let key = marked.then(|| handle(path)).flatten();
        if marked && key.is_none() {
            // SAFETY: as above; the mark is useless without a handle to match its events.
            unsafe {
                libc::fanotify_mark(
                    fd,
                    libc::FAN_MARK_REMOVE,
                    FAN_EVENTS | libc::FAN_RENAME,
                    libc::AT_FDCWD,
                    path.as_ptr(),
                )
            };
        }
        key
    }
}

impl IndexWatch {
    pub fn new(changed: impl Fn(Option<(u64, bool)>) + Send + 'static) -> io::Result<Self> {
        let sources: Vec<Source> = [true, false].into_iter().filter_map(open_source).collect();
        if sources.is_empty() {
            return Err(io::Error::last_os_error());
        }
        let shared = Arc::new(Shared {
            sources,
            rename: AtomicBool::new(true),
            keys: Mutex::default(),
        });
        let (stopped, stop) = io::pipe()?;
        let reader = shared.clone();
        std::thread::spawn(move || {
            let mut buffer = vec![0u8; 64 * 1024];
            loop {
                let mut fds: Vec<PollFd> = reader
                    .sources
                    .iter()
                    .map(|source| PollFd::new(source.fd.as_fd(), PollFlags::POLLIN))
                    .chain([PollFd::new(stopped.as_fd(), PollFlags::POLLIN)])
                    .collect();
                match poll(&mut fds, PollTimeout::NONE) {
                    Ok(_) | Err(Errno::EINTR) => {}
                    Err(_) => return,
                }
                let ready = |fd: &PollFd| fd.revents().is_some_and(|events| !events.is_empty());
                if fds.last().is_some_and(ready) {
                    return;
                }
                let readable: Vec<usize> = (0..reader.sources.len())
                    .filter(|&at| ready(&fds[at]))
                    .collect();
                for index in readable {
                    reader.drain(index, &mut buffer, &changed);
                }
            }
        });
        Ok(Self {
            shared,
            _stop: stop,
        })
    }

    pub fn add(&self, folder: &Path, token: u64) -> bool {
        let shared = &self.shared;
        let Some(path) = c_path(folder) else {
            return false;
        };
        for (index, source) in shared.sources.iter().enumerate() {
            if lock(&shared.keys).counts[index] >= source.capacity {
                continue;
            }
            let Some(key) = shared.mark(source, &path) else {
                continue;
            };
            let key = [vec![index as u8], key].concat();
            let mut keys = lock(&shared.keys);
            match keys.tokens.insert(key.clone(), token) {
                Some(old) => _ = keys.keys.remove(&old),
                None => keys.counts[index] += 1,
            }
            if let Some(stale) = keys.keys.insert(token, key) {
                keys.tokens.remove(&stale);
            }
            return true;
        }
        false
    }

    pub fn remove(&self, token: u64) {
        let mut keys = lock(&self.shared.keys);
        let Some(key) = keys.keys.remove(&token) else {
            return;
        };
        keys.tokens.remove(&key);
        let index = usize::from(key[0]);
        keys.counts[index] -= 1;
        let source = &self.shared.sources[index];
        if !source.fanotify
            && let Ok(wd) = <[u8; 4]>::try_from(&key[1..])
        {
            // SAFETY: a watch descriptor of the inotify descriptor this watch owns; a stale one fails harmlessly.
            unsafe { libc::inotify_rm_watch(source.fd.as_raw_fd(), i32::from_ne_bytes(wd)) };
        }
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn tags(path: &Path) -> Vec<String> {
    let Some(path) = c_path(path) else {
        return Vec::new();
    };
    // SAFETY: both strings are NUL-terminated; a null buffer of size 0 asks only for the value's size.
    let size = unsafe { libc::getxattr(path.as_ptr(), TAGS.as_ptr(), std::ptr::null_mut(), 0) };
    let Ok(size) = usize::try_from(size) else {
        return Vec::new();
    };
    let mut value = vec![0u8; size];
    // SAFETY: `value` holds `value.len()` writable bytes for the call to fill.
    let read = unsafe {
        libc::getxattr(
            path.as_ptr(),
            TAGS.as_ptr(),
            value.as_mut_ptr().cast(),
            value.len(),
        )
    };
    value.truncate(usize::try_from(read).unwrap_or(0));
    rules::tags(&value)
}

#[cfg(test)]
pub fn set_tags(path: &Path, tags: &[String]) -> io::Result<()> {
    let path = c_path(path).ok_or(io::ErrorKind::InvalidInput)?;
    let value = tags.join(",");
    // SAFETY: both strings are NUL-terminated and `value` is readable for its length.
    let result = unsafe {
        libc::setxattr(
            path.as_ptr(),
            TAGS.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
        )
    };
    match result {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}
