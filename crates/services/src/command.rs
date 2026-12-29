use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const DISMISSED: &str = "dismissed";
const SYSTEM: [&str; 5] = [
    "/run/current-system/sw/bin",
    "/usr/sbin",
    "/usr/bin",
    "/sbin",
    "/bin",
];

pub(crate) fn output(program: &str, arguments: &[&str]) -> io::Result<String> {
    let output = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()?;
    match output.status.success() {
        true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        false => Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )),
    }
}

pub(crate) fn can_ask_an_administrator() -> bool {
    on_path("pkexec")
}

pub(crate) fn on_path(tool: &str) -> bool {
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders).any(|folder| folder.join(tool).is_file())
}

pub(crate) fn installed(tool: &str) -> Option<PathBuf> {
    SYSTEM
        .iter()
        .map(|folder| Path::new(folder).join(tool))
        .find(|path| path.is_file())
}
