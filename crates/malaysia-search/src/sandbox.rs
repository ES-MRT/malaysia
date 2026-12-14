use std::os::fd::RawFd;

use crate::frame::Confinement;

pub const MAX_CPU_SECONDS: u64 = 30;
pub const MAX_MEMORY: u64 = 256 << 20;

const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1;
const LANDLOCK_RULE_PATH_BENEATH: u32 = 1;
const READ_FILE: u64 = 1 << 2;
const FS_RIGHTS: [u64; 6] = [
    0,
    (1 << 13) - 1,
    (1 << 14) - 1,
    (1 << 15) - 1,
    (1 << 15) - 1,
    (1 << 16) - 1,
];
const NET_RIGHTS: u64 = 0b11;
const SCOPES: u64 = 0b11;
const AUDIT_ARCH: u32 = if cfg!(target_arch = "aarch64") {
    0xc000_00b7
} else {
    0xc000_003e
};
const OFFSET_NR: u32 = 0;
const OFFSET_ARCH: u32 = 4;
const OFFSET_ARGS: u32 = 16;
const ALLOWED: [libc::c_long; 22] = [
    libc::SYS_read,
    libc::SYS_readv,
    libc::SYS_pread64,
    libc::SYS_lseek,
    libc::SYS_fstat,
    libc::SYS_newfstatat,
    libc::SYS_statx,
    libc::SYS_close,
    libc::SYS_munmap,
    libc::SYS_mremap,
    libc::SYS_brk,
    libc::SYS_madvise,
    libc::SYS_exit,
    libc::SYS_exit_group,
    libc::SYS_rt_sigreturn,
    libc::SYS_rt_sigprocmask,
    libc::SYS_sigaltstack,
    libc::SYS_futex,
    libc::SYS_getrandom,
    libc::SYS_clock_gettime,
    libc::SYS_sched_yield,
    libc::SYS_rseq,
];
const BOUNDED_PROTECTION: [libc::c_long; 2] = [libc::SYS_mmap, libc::SYS_mprotect];

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

pub fn limit_child() {
    let limit = |resource, value: u64| {
        let limit = libc::rlimit {
            rlim_cur: value,
            rlim_max: value,
        };
        // SAFETY: setrlimit reads `limit`, which outlives the call.
        unsafe { libc::setrlimit(resource, &limit) };
    };
    limit(libc::RLIMIT_CPU, MAX_CPU_SECONDS);
    limit(libc::RLIMIT_AS, MAX_MEMORY);
    limit(libc::RLIMIT_FSIZE, 0);
    limit(libc::RLIMIT_CORE, 0);
    // SAFETY: plain syscalls with valid arguments, safe between fork and exec.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
    }
}

pub fn confine(files: &[RawFd]) -> Confinement {
    // SAFETY: PR_SET_NO_NEW_PRIVS takes integer arguments only.
    let private = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } == 0;
    Confinement {
        landlock: landlock(files),
        seccomp: private && seccomp(),
    }
}

pub fn landlock(files: &[RawFd]) -> u32 {
    // SAFETY: the version query takes no attribute.
    let abi = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    let Ok(abi) = usize::try_from(abi) else {
        return 0;
    };
    let attr = RulesetAttr {
        handled_access_fs: FS_RIGHTS[abi.min(FS_RIGHTS.len() - 1)],
        handled_access_net: if abi >= 4 { NET_RIGHTS } else { 0 },
        scoped: if abi >= 6 { SCOPES } else { 0 },
    };
    let size = match abi {
        ..4 => 8,
        4 | 5 => 16,
        _ => size_of::<RulesetAttr>(),
    };
    // SAFETY: `attr` is valid for `size` bytes, a prefix the kernel of this ABI reads.
    let ruleset = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, &attr, size, 0) };
    let Ok(ruleset) = RawFd::try_from(ruleset) else {
        return 0;
    };
    let added = files.iter().all(|&file| {
        let rule = PathBeneathAttr {
            allowed_access: READ_FILE,
            parent_fd: file,
        };
        // SAFETY: `rule` is a valid path-beneath attribute for the call.
        let added = unsafe {
            libc::syscall(
                libc::SYS_landlock_add_rule,
                ruleset,
                LANDLOCK_RULE_PATH_BENEATH,
                &rule,
                0,
            )
        };
        added == 0
    });
    // SAFETY: `ruleset` is the descriptor made above; it is closed once the domain holds it.
    let restricted =
        added && unsafe { libc::syscall(libc::SYS_landlock_restrict_self, ruleset, 0) } == 0;
    // SAFETY: as above.
    unsafe { libc::close(ruleset) };
    if restricted { abi as u32 } else { 0 }
}

fn statement(code: u32, k: u32) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt: 0,
        jf: 0,
        k,
    }
}

fn jump(code: u32, k: u32, jt: u8, jf: u8) -> libc::sock_filter {
    libc::sock_filter {
        code: code as u16,
        jt,
        jf,
        k,
    }
}

pub fn filter() -> Vec<libc::sock_filter> {
    let load = |offset| statement(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, offset);
    let equal = |k, jt, jf| jump(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, k, jt, jf);
    let ret = |k| statement(libc::BPF_RET | libc::BPF_K, k);
    let allow = ret(libc::SECCOMP_RET_ALLOW);
    let refuse = ret(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
    let mut program = vec![
        load(OFFSET_ARCH),
        equal(AUDIT_ARCH, 1, 0),
        ret(libc::SECCOMP_RET_KILL_PROCESS),
        load(OFFSET_NR),
    ];
    for call in ALLOWED {
        program.extend([equal(call as u32, 0, 1), allow]);
    }
    program.extend([
        equal(libc::SYS_write as u32, 0, 5),
        load(OFFSET_ARGS),
        equal(1, 2, 0),
        equal(2, 1, 0),
        refuse,
        allow,
    ]);
    for call in BOUNDED_PROTECTION {
        program.extend([
            load(OFFSET_NR),
            equal(call as u32, 0, 4),
            load(OFFSET_ARGS + 16),
            jump(
                libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K,
                libc::PROT_EXEC as u32,
                0,
                1,
            ),
            refuse,
            allow,
        ]);
    }
    program.push(refuse);
    program
}

pub fn seccomp() -> bool {
    let mut program = filter();
    let prog = libc::sock_fprog {
        len: program.len() as u16,
        filter: program.as_mut_ptr(),
    };
    // SAFETY: `prog` points at `program`, which outlives the call.
    unsafe { libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, 0, &prog) == 0 }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::process::Command;

    use super::*;

    const PROBE: &str = "MALAYSIA_SEARCH_SANDBOX_PROBE";

    fn probe(full: bool) -> ! {
        let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let mut allowed = File::open(manifest).unwrap();
        let elsewhere = std::env::temp_dir().join(format!("sandbox-probe-{}", std::process::id()));
        let abi = match full {
            true => {
                let confinement = confine(&[allowed.as_raw_fd()]);
                assert!(confinement.seccomp);
                confinement.landlock
            }
            false => {
                // SAFETY: PR_SET_NO_NEW_PRIVS takes integer arguments only.
                unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
                landlock(&[allowed.as_raw_fd()])
            }
        };
        let mut text = String::new();
        let read = allowed.read_to_string(&mut text).is_ok() && !text.is_empty();
        let created = File::create(&elsewhere).is_ok();
        let rewritten = File::options().write(true).open(manifest).is_ok();
        let other = File::open(concat!(env!("CARGO_MANIFEST_DIR"), "/src/lib.rs")).is_ok();
        // SAFETY: socket takes integer arguments; a descriptor it returns is leaked on purpose.
        let socket = |domain| unsafe { libc::socket(domain, libc::SOCK_STREAM, 0) } >= 0;
        let sockets = socket(libc::AF_INET) || socket(libc::AF_UNIX);
        let refused = !created && !rewritten && !other && !(full && sockets);
        std::process::exit(match (read, refused, abi) {
            (true, true, _) => 0,
            (true, false, 0) if !full => 3,
            _ => 1,
        })
    }

    #[test]
    fn a_confined_extractor_reads_its_file_but_cannot_write_open_others_or_make_sockets() {
        if let Ok(mode) = std::env::var(PROBE) {
            probe(mode == "full");
        }
        let run = |mode: &str| {
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "sandbox::tests::a_confined_extractor_reads_its_file_but_cannot_write_open_others_or_make_sockets", "--test-threads=1"])
                .env(PROBE, mode)
                .status()
                .unwrap()
                .code()
        };
        assert_eq!(run("full"), Some(0));
        assert!(matches!(run("landlock"), Some(0 | 3)));
    }
}
