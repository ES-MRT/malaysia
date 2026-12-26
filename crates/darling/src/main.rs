mod bundle;
mod entry;
mod icns;
mod launch;
mod localize {
    ctappearance::localize!();
}
mod macho;
mod plist;

use bundle::App;
use ctappearance::xdg;
use entry::Change;
use launch::Refusal;
use localize::tr;
use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf, absolute};
use std::process::{Command, ExitCode};
use zbus::zvariant::Value;

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";

fn default_folders() -> Vec<PathBuf> {
    let home = xdg::home().unwrap_or_default();
    let prefix = env::var_os("DPREFIX").map_or_else(|| home.join(".darling"), PathBuf::from);
    vec![home.join("Applications"), prefix.join("Applications")]
}

fn comment(app: &App) -> String {
    match &app.version {
        Some(version) => tr!("entry-comment-version", version = version.as_str()),
        None => tr!("entry-comment").to_owned(),
    }
}

fn sync(folders: &[OsString]) -> ExitCode {
    let folders: Vec<PathBuf> = match folders {
        [] => default_folders(),
        folders => folders.iter().flat_map(absolute).collect(),
    };
    let changes = xdg::data_home()
        .ok_or_else(|| std::io::ErrorKind::NotFound.into())
        .and_then(|data_home| entry::sync(&folders, &data_home, &xdg::data_dirs(), comment));
    match changes {
        Ok(changes) => {
            for change in changes {
                println!(
                    "{}",
                    match change {
                        Change::Added(app) => tr!("entry-added", app = app),
                        Change::Taken(app) => tr!("entry-taken", app = app),
                        Change::Removed(app) => tr!("entry-removed", app = app),
                    }
                );
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn command(bundle: &Path, files: &[OsString]) -> Result<Command, String> {
    let darling = launch::darling(env::var_os("PATH").as_deref());
    launch::command(bundle, files, env::consts::ARCH, darling).map_err(|refusal| match refusal {
        Refusal::NotAnApp => tr!("not-an-app", path = bundle.display().to_string()),
        Refusal::OtherProcessor { app, made_for } => {
            tr!("other-processor", app = app, made = made_for)
        }
        Refusal::DarlingMissing { app } => tr!("darling-missing", app = app),
    })
}

fn notify(title: &str, message: &str) -> zbus::Result<()> {
    zbus::blocking::Connection::session()?.call_method(
        Some(NOTIFICATIONS),
        "/org/freedesktop/Notifications",
        Some(NOTIFICATIONS),
        "Notify",
        &(
            "malaysia-darling",
            0u32,
            "",
            title,
            message,
            Vec::<&str>::new(),
            HashMap::<&str, Value>::new(),
            -1i32,
        ),
    )?;
    Ok(())
}

fn open(bundle: &Path, files: &[OsString]) -> ExitCode {
    let message = match command(bundle, files) {
        Ok(mut command) => command.exec().to_string(),
        Err(refusal) => refusal,
    };
    eprintln!("{message}");
    let title = bundle.file_stem().unwrap_or_default().to_string_lossy();
    let _ = notify(&title, &message);
    ExitCode::FAILURE
}

fn info(bundle: &Path) -> ExitCode {
    let Some(app) = App::read(bundle) else {
        eprintln!("{}", tr!("not-an-app", path = bundle.display().to_string()));
        return ExitCode::FAILURE;
    };
    let architectures: Vec<&str> = app.architectures.iter().map(|arch| arch.name()).collect();
    let documents: Vec<String> = app
        .documents
        .iter()
        .map(|(name, extensions)| format!("{name} ({})", extensions.join(", ")))
        .collect();
    let path = |path: &Path| path.display().to_string();
    println!("{}", app.name);
    println!("{}", tr!("info-window", id = app.id.as_str()));
    for line in [
        app.identifier
            .map(|value| tr!("info-identifier", value = value)),
        app.version.map(|value| tr!("info-version", value = value)),
        Some(tr!("info-program", value = path(&app.executable))),
        Some(tr!("info-processors", value = architectures.join(", "))),
        app.icon.map(|icon| tr!("info-icon", value = path(&icon))),
        (!documents.is_empty()).then(|| tr!("info-documents", value = documents.join("; "))),
    ]
    .into_iter()
    .flatten()
    {
        println!("{line}");
    }
    match command(bundle, &[]) {
        Ok(command) => println!("{}", tr!("info-starts", command = format!("{command:?}"))),
        Err(refusal) => println!("{refusal}"),
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = env::args_os().skip(1).collect();
    let bundle = |bundle: &OsString| absolute(bundle).unwrap_or_else(|_| bundle.into());
    match (
        arguments.first().and_then(|word| word.to_str()),
        &arguments[..],
    ) {
        (Some("sync"), [_, folders @ ..]) => sync(folders),
        (Some("open"), [_, app, files @ ..]) => open(&bundle(app), files),
        (Some("info"), [_, app]) => info(&bundle(app)),
        _ => {
            eprintln!("{}", tr!("usage"));
            ExitCode::from(2)
        }
    }
}
