use std::io;
use std::sync::OnceLock;

use smithay::reexports::rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

static GIVEN: OnceLock<Rlimit> = OnceLock::new();

pub fn raise_limit() {
    let given = *GIVEN.get_or_init(|| getrlimit(Resource::Nofile));
    let raised = Rlimit {
        current: given.maximum,
        ..given
    };
    if let Err(error) = setrlimit(Resource::Nofile, raised) {
        tracing::warn!(%error, ?given, "the limit of open files was not raised");
    }
}

pub fn restore_limit() -> io::Result<()> {
    match GIVEN.get() {
        Some(given) => Ok(setrlimit(Resource::Nofile, *given)?),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    use super::*;

    #[test]
    fn the_compositor_may_open_all_it_is_allowed_and_its_programs_get_the_limit_it_was_given() {
        let given = getrlimit(Resource::Nofile);
        let shown = |limit: Option<u64>| limit.map_or("unlimited".to_owned(), |n| n.to_string());
        raise_limit();
        assert_eq!(getrlimit(Resource::Nofile).current, given.maximum);
        let mut program = Command::new("sh");
        program.args(["-c", "ulimit -Sn"]);
        unsafe { program.pre_exec(restore_limit) };
        let seen = String::from_utf8(program.output().unwrap().stdout).unwrap();
        assert_eq!(seen.trim(), shown(given.current));
    }
}
