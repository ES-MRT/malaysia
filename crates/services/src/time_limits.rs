use std::io;

use config::TimeLimits;

use crate::command::output;

const SHELL: &str = "/bin/sh";
const WRITE: &str = include_str!("write-time-limits.sh");

pub fn store(user: u64, limits: &TimeLimits) -> io::Result<()> {
    let arguments = [
        SHELL,
        "-c",
        WRITE,
        SHELL,
        &user.to_string(),
        &limits.written(),
    ];
    output("pkexec", &arguments).map(drop)
}
