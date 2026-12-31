use std::fs::metadata;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::LazyLock;

use smithay::reexports::wayland_server::Client;

use crate::security::{pid_of, unsandboxed};

pub static INSTALL_DIR: LazyLock<Option<PathBuf>> =
    LazyLock::new(|| Some(std::env::current_exe().ok()?.parent()?.to_path_buf()));

pub fn runs_sibling(client: &Client, name: &str) -> bool {
    if !unsandboxed(client) {
        return false;
    }
    let file = |path: PathBuf| metadata(path).ok().map(|file| (file.dev(), file.ino()));
    let Some(sibling) = INSTALL_DIR.as_deref().and_then(|dir| file(dir.join(name))) else {
        return false;
    };
    pid_of(client).and_then(|pid| file(format!("/proc/{pid}/exe").into())) == Some(sibling)
}
