use crate::bundle::App;
use crate::macho::Arch;
use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNS: [(&str, &[Arch]); 2] = [
    ("x86_64", &[Arch::X86_64, Arch::I386, Arch::Ppc]),
    ("aarch64", &[Arch::Arm64, Arch::X86_64, Arch::I386]),
];
const NIGHTLY_BIN: &str = "/opt/darling/bin";
const HOST_ROOT_IN_DARLING: &str = "/Volumes/SystemRoot";

#[derive(Debug, PartialEq)]
pub enum Refusal {
    NotAnApp,
    OtherProcessor { app: String, made_for: String },
    DarlingMissing { app: String },
}

pub fn darling(path: Option<&OsStr>) -> Option<PathBuf> {
    env::split_paths(path.unwrap_or_default())
        .chain([PathBuf::from(NIGHTLY_BIN)])
        .map(|folder| folder.join("darling"))
        .find(|program| program.is_file())
}

fn runs_on(host: &str, architectures: &[Arch]) -> bool {
    architectures.is_empty()
        || RUNS.iter().any(|(processor, runs)| {
            *processor == host && architectures.iter().any(|arch| runs.contains(arch))
        })
}

pub fn command(
    bundle: &Path,
    files: &[OsString],
    host: &str,
    darling: Option<PathBuf>,
) -> Result<Command, Refusal> {
    let app = App::read(bundle).ok_or(Refusal::NotAnApp)?;
    if !runs_on(host, &app.architectures) {
        let made_for: Vec<&str> = app.architectures.iter().map(|arch| arch.name()).collect();
        return Err(Refusal::OtherProcessor {
            app: app.name,
            made_for: made_for.join(", "),
        });
    }
    let mut command = Command::new(darling.ok_or(Refusal::DarlingMissing { app: app.name })?);
    command.arg("open");
    if files.is_empty() {
        command.arg(bundle);
    } else {
        let mut inside = OsString::from(HOST_ROOT_IN_DARLING);
        inside.push(bundle);
        command.arg("-a").arg(inside).args(files);
    }
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::tests::{ARM64_PROGRAM, bundle, folder, info};

    #[test]
    fn an_app_starts_through_darling_and_names_itself_from_inside_when_it_opens_files() {
        let folder = folder("launch");
        let app = bundle(
            &folder,
            "Pad.app",
            &info(""),
            &[("MacOS/Pad", ARM64_PROGRAM)],
        );
        let arguments = |files: &[OsString]| {
            let command = command(&app, files, "aarch64", Some("/bin/darling".into())).unwrap();
            assert_eq!(command.get_program(), "/bin/darling");
            command
                .get_args()
                .map(OsStr::to_owned)
                .collect::<Vec<OsString>>()
        };
        assert_eq!(
            arguments(&[]),
            ["open".into(), app.clone().into_os_string()]
        );
        let mut inside = OsString::from("/Volumes/SystemRoot");
        inside.push(&app);
        assert_eq!(
            arguments(&["/home/me/a.txt".into()]),
            ["open".into(), "-a".into(), inside, "/home/me/a.txt".into()]
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_app_is_refused_with_its_reason_before_darling_is_tried() {
        let folder = folder("refusal");
        let app = bundle(
            &folder,
            "Pad.app",
            &info(""),
            &[("MacOS/Pad", ARM64_PROGRAM)],
        );
        let script = bundle(
            &folder,
            "Script.app",
            &info(""),
            &[("MacOS/Script", b"#!/bin/sh\n")],
        );
        assert_eq!(
            command(&app, &[], "x86_64", Some("/bin/darling".into())).unwrap_err(),
            Refusal::OtherProcessor {
                app: "Pad".to_owned(),
                made_for: "arm64".to_owned()
            }
        );
        assert_eq!(
            command(&app, &[], "aarch64", None).unwrap_err(),
            Refusal::DarlingMissing {
                app: "Pad".to_owned()
            }
        );
        assert!(command(&script, &[], "x86_64", Some("/bin/darling".into())).is_ok());
        assert_eq!(
            command(&folder, &[], "x86_64", None).unwrap_err(),
            Refusal::NotAnApp
        );
        std::fs::remove_dir_all(folder).unwrap();
    }
}
