use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::LazyLock;
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use bk::extension::connection;
use config::{GameMode, StageManager};
use ctappearance::desktop_entry::{DesktopAction, DesktopEntry};
use freya_core::current_context::CurrentContext;
use serde_json::Value;
use services::apps::data_dirs;
pub use services::apps::{colored_folder, generic_icon, themed_icon};
use services::gpu::{self, games};
use simple::launch::launch;
use simple::mime::Database;
use simple::recents::Bookmark;
use simple::{mime, recents};

use super::bus::session;
use crate::localize::tr;

const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
const RECENTS_KEPT: usize = 20;
const X11_BRIDGE: &str = "xwayland-satellite";
const DESKTOP: [&str; 3] = ["malaysia-compositor", "malaysia-shell", X11_BRIDGE];

pub const FUSHI: &str = "org.malaysia.Fushi";
pub const SETTINGS: &str = "org.malaysia.Settings";
pub const APPS: &str = "org.malaysia.Apps";

#[derive(Clone, PartialEq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub entry: DesktopEntry,
}

impl From<DesktopEntry> for App {
    fn from(entry: DesktopEntry) -> App {
        App {
            name: entry.name.clone(),
            id: services::apps::app_id(&entry.id).to_owned(),
            entry,
        }
    }
}

impl App {
    pub fn find(id: &str) -> Option<App> {
        services::apps::entry(id).map(App::from)
    }

    pub fn installed() -> Vec<App> {
        services::apps::installed()
            .into_iter()
            .map(App::from)
            .collect()
    }

    pub fn icon(&self) -> Option<PathBuf> {
        themed_icon(self.entry.icon.as_deref()?)
    }

    pub fn icon_document(&self) -> Option<PathBuf> {
        let name = self.entry.icon.as_deref()?;
        data_dirs()
            .map(|dir| dir.join(format!("icons/hicolor/scalable/apps/{name}.icon")))
            .find(|path| path.join("icon.json").is_file())
    }

    pub fn picture(&self) -> Option<PathBuf> {
        self.icon_document()
            .or_else(|| self.icon())
            .or_else(generic_icon)
    }

    pub fn open(&self, files: &[PathBuf]) {
        self.open_then(files, || {});
    }

    pub fn open_then(&self, files: &[PathBuf], ended: impl FnOnce() + Send + 'static) {
        self.launch(files, None, ended);
    }

    pub fn open_action(&self, action: &DesktopAction) {
        self.launch(&[], Some(action.clone()), || {});
    }

    pub fn open_without_token(&self, files: &[PathBuf]) -> JoinHandle<()> {
        self.start(files, None, std::future::ready(None), || {})
    }

    pub fn open_and_exit(&self) {
        let (entry, token) = (self.entry.clone(), bk::portal::activation_token(&self.id));
        std::thread::spawn(move || {
            let token = async_io::block_on(token);
            if let Err(error) = launch(&entry, None, &[], token.as_deref()) {
                eprintln!("{} did not open: {error}", entry.name);
            }
            std::process::exit(0);
        });
    }

    fn launch(
        &self,
        files: &[PathBuf],
        action: Option<DesktopAction>,
        ended: impl FnOnce() + Send + 'static,
    ) {
        self.start(files, action, bk::portal::activation_token(&self.id), ended);
    }

    fn start(
        &self,
        files: &[PathBuf],
        action: Option<DesktopAction>,
        token: impl Future<Output = Option<String>> + Send + 'static,
        ended: impl FnOnce() + Send + 'static,
    ) -> JoinHandle<()> {
        let (mut app, files) = (self.clone(), files.to_vec());
        std::thread::spawn(move || {
            let token = async_io::block_on(token);
            if action.is_none()
                && let Some(exec) = app.game_exec()
            {
                app.entry.exec = exec;
                app.entry.dbus_activatable = false;
            }
            match launch(&app.entry, action.as_ref(), &files, token.as_deref()) {
                Ok(started) if started.is_empty() => return,
                Ok(started) => started.into_iter().for_each(|child| app.wait(child)),
                Err(error) => eprintln!("{} did not open: {error}", app.name),
            }
            ended();
        })
    }

    fn game_exec(&self) -> Option<String> {
        let settings = GameMode::load();
        let mut games = settings.games.iter();
        let played = games.find(|(id, _)| App::find(id).is_some_and(|app| app.id == self.id));
        let listed = self.entry.categories.iter().any(|name| name == "Game");
        if self.entry.exec.is_empty() || played.is_none() && !listed {
            return None;
        }
        let card = played
            .and_then(|(_, game)| game.graphics_card.as_ref())
            .unwrap_or(&settings.graphics_card);
        let sync = played.map(|(_, game)| game.vertical_sync.environment());
        let variables: Vec<String> = sync
            .into_iter()
            .flatten()
            .map(|variable| (*variable).to_owned())
            .chain(games::environment(&gpu::cards(), card))
            .collect();
        (!variables.is_empty()).then(|| format!("env {} {}", variables.join(" "), self.entry.exec))
    }

    fn wait(&self, mut child: Child) {
        match child.wait() {
            Ok(status) if !status.success() => {
                eprintln!("{} ({}) ended with {status}", self.name, self.entry.exec)
            }
            Ok(_) => {}
            Err(error) => eprintln!("{} was lost: {error}", self.name),
        }
    }
}

pub fn force_quit(id: &str, notify: fn(&str, &str, &str, &str) -> zbus::Result<u32>) {
    let app = App::find(id);
    let argv = app
        .as_ref()
        .and_then(|app| app.entry.command_lines(&[]).into_iter().next())
        .unwrap_or_default();
    if kill_processes(id, &argv) {
        return;
    }
    let name = app.map_or_else(|| id.to_owned(), |app| app.name);
    std::thread::spawn(move || {
        let summary = tr!("force-quit-failed", name = name);
        let body = tr!("force-quit-failed-body");
        if let Err(error) = notify(tr!("force-quit-title"), "", &summary, body) {
            eprintln!("the person was not told that the app is still open: {error}");
        }
    });
}

fn kill_processes(id: &str, argv: &[OsString]) -> bool {
    let shown = window_pids(id);
    let own = std::process::id().to_string();
    let session: Vec<Vec<u8>> = ["WAYLAND_DISPLAY", "XDG_RUNTIME_DIR"]
        .iter()
        .map(|name| format!("{name}={}", std::env::var(name).unwrap_or_default()).into_bytes())
        .collect();
    let mut ended = false;
    for process in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let pid = process.file_name();
        let Some(pid) = pid
            .to_str()
            .filter(|pid| pid.bytes().all(|byte| byte.is_ascii_digit()))
        else {
            continue;
        };
        let command = std::fs::read(process.path().join("cmdline")).unwrap_or_default();
        let environ = std::fs::read(process.path().join("environ")).unwrap_or_default();
        let ours = session.iter().all(|variable| {
            environ
                .split(|byte| *byte == 0)
                .any(|entry| entry == variable.as_slice())
        });
        let shows = shown.iter().any(|shown| shown == pid);
        let runs = runs_command(&command, argv);
        let named = !argv.is_empty() && is_named(&command, id);
        let theirs = match holds_the_desktop(&command) {
            true => shows && runs,
            false => shows || ours && (runs || named),
        };
        if theirs && pid != own {
            ended |= Command::new("kill")
                .args(["-KILL", pid])
                .status()
                .is_ok_and(|status| status.success());
        }
    }
    ended
}

fn window_pids(id: &str) -> Vec<String> {
    let listed = session().and_then(|bus| {
        bus.call_method(
            Some(tools::COMPOSITOR),
            tools::PATH,
            Some(tools::INTERFACE),
            "CallTool",
            &("list_windows", ""),
        )?
        .body()
        .deserialize::<String>()
    });
    let answer: Value = match listed {
        Ok(answer) => serde_json::from_str(&answer).unwrap_or_default(),
        Err(error) => {
            eprintln!("the compositor did not list the windows: {error}");
            return Vec::new();
        }
    };
    let windows = answer["structuredContent"]["windows"].as_array();
    windows
        .into_iter()
        .flatten()
        .filter(|window| window["app_id"] == id)
        .filter_map(|window| window["pid"].as_u64())
        .map(|pid| pid.to_string())
        .collect()
}

pub fn is_x11_bridge(pid: i32) -> bool {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .is_ok_and(|command| is_named(&command, X11_BRIDGE))
}

fn holds_the_desktop(command: &[u8]) -> bool {
    DESKTOP.iter().any(|name| is_named(command, name))
}

fn runs_command(command: &[u8], argv: &[OsString]) -> bool {
    let mut running = command.split(|byte| *byte == 0);
    let Some((first, rest)) = argv.split_first() else {
        return false;
    };
    running.next().and_then(program) == program(first.as_bytes())
        && rest
            .iter()
            .all(|argument| running.next() == Some(argument.as_bytes()))
}

fn is_named(command: &[u8], id: &str) -> bool {
    command.split(|byte| *byte == 0).next().and_then(program) == Some(std::ffi::OsStr::new(id))
}

fn program(path: &[u8]) -> Option<&std::ffi::OsStr> {
    Path::new(std::ffi::OsStr::from_bytes(path)).file_name()
}

pub fn ask_fushi(member: &'static str, path: &Path) {
    let uris = vec![ctappearance::file_uri(path)];
    std::thread::spawn(move || {
        let shown = async_io::block_on(async {
            connection()
                .await?
                .call_method(
                    Some(FILE_MANAGER),
                    FILE_MANAGER_PATH,
                    Some(FILE_MANAGER),
                    member,
                    &(uris, ""),
                )
                .await
                .map(drop)
        });
        if let Err(error) = shown {
            eprintln!("Fushi does not show the item: {error}");
        }
    });
}

pub fn recent_files(opened_by: Option<&str>, after: &str) -> Vec<PathBuf> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs() as i64);
    let after = recents::seconds(after);
    recents::listed(&recents::read(), now, "")
        .into_iter()
        .filter(|item| opened_by.is_none_or(|program| opened_with(item, program)))
        .filter(|item| after.is_none() || item.last_use() > after)
        .filter_map(|item| ctappearance::file_path(&item.href))
        .filter(|path| match opened_by {
            None => path.is_file(),
            Some("fushi") => path.is_dir(),
            Some(_) => path.exists(),
        })
        .take(RECENTS_KEPT)
        .collect()
}

pub(crate) fn opened_with(item: &Bookmark, program: &str) -> bool {
    item.applications.iter().any(|application| {
        application
            .exec
            .trim_start_matches('\'')
            .split_whitespace()
            .next()
            .and_then(|command| Path::new(command).file_name())
            .is_some_and(|name| name == program)
    })
}

pub fn file_icon(path: &Path, folder: bool) -> Option<PathBuf> {
    static TYPES: LazyLock<Database> = LazyLock::new(|| Database::load(&mime::dirs()));
    if folder {
        return themed_icon("folder");
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let kind = TYPES.by_name(&name).first().copied();
    kind.into_iter()
        .flat_map(|kind| TYPES.icon_names(kind))
        .find_map(|icon| themed_icon(&icon))
        .or_else(|| themed_icon("text-x-generic"))
}

pub(crate) fn open_shell(args: &[&str]) {
    let args: Vec<String> = args.iter().map(ToString::to_string).collect();
    let token = CurrentContext::try_with(|_| ()).map(|()| bk::portal::activation_token(""));
    std::thread::spawn(move || {
        let token = token
            .and_then(async_io::block_on)
            .map(|token| ("XDG_ACTIVATION_TOKEN", token));
        let opened = std::env::current_exe()
            .and_then(|shell| Command::new(shell).args(&args).envs(token).status());
        if let Err(error) = opened {
            eprintln!("malaysia-shell {} did not open: {error}", args.join(" "));
        }
    });
}

pub(crate) fn toggle_stage_manager() {
    let stage = StageManager::load();
    if stage.asks_first() {
        return open_shell(&["stage-manager"]);
    }
    if let Err(error) = StageManager::store_enabled(!stage.enabled) {
        eprintln!("Stage Manager was not changed: {error}");
    }
}

pub(crate) fn settings_pane(pane: &'static str) {
    match settings_app(pane) {
        Some(settings) => settings.open(&[]),
        None => eprintln!("System Settings is not installed"),
    }
}

pub(crate) fn settings_app(pane: &'static str) -> Option<App> {
    let settings = App::find(SETTINGS)?;
    let entry = DesktopEntry {
        exec: format!("{} x-malaysia-settings:{pane}", settings.entry.exec),
        ..settings.entry.clone()
    };
    Some(App { entry, ..settings })
}

#[cfg(test)]
mod tests {
    use simple::recents::Application;

    use super::*;

    #[test]
    fn force_quit_matches_the_whole_command_not_just_its_interpreter() {
        let script = ["python3".into(), "/usr/share/foo/foo.py".into()];
        assert!(runs_command(
            b"/usr/bin/python3\0/usr/share/foo/foo.py\0--x\0",
            &script
        ));
        assert!(!runs_command(
            b"/usr/bin/python3\0/home/u/ide.py\0",
            &script
        ));
        assert!(!runs_command(b"/usr/bin/python3\0", &script));
        assert!(runs_command(
            b"/usr/lib/firefox/firefox\0-contentproc\0",
            &["firefox".into()]
        ));
        assert!(!runs_command(b"", &["firefox".into()]));
    }

    #[test]
    fn force_quit_finds_an_app_its_launcher_left_running_by_the_name_of_its_program() {
        assert!(is_named(
            b"/Volumes/SystemRoot/Applications/Text Edit.app/Contents/MacOS/Text Edit\0\0",
            "Text Edit"
        ));
        assert!(!is_named(
            b"/usr/bin/malaysia-darling\0open\0Text Edit\0",
            "Text Edit"
        ));
        assert!(!is_named(b"", ""));
    }

    #[test]
    fn force_quit_spares_the_programs_that_hold_every_window() {
        assert!(holds_the_desktop(
            b"/nix/store/a-xwayland-satellite/bin/xwayland-satellite\0:0\0"
        ));
        assert!(holds_the_desktop(b"/usr/bin/malaysia-shell\0dock\0"));
        assert!(holds_the_desktop(b"malaysia-compositor\0"));
        assert!(!holds_the_desktop(b"/usr/bin/malaysia-settings\0"));
        assert!(!holds_the_desktop(
            b"/usr/bin/flatpak\0run\0malaysia-shell\0"
        ));
    }

    #[test]
    fn an_item_is_opened_with_the_program_its_application_execs_whatever_its_path_or_quotes() {
        let application = |exec: &str| Application {
            exec: exec.to_owned(),
            ..Application::default()
        };
        let item = Bookmark {
            applications: vec![
                application("'/usr/bin/gnome-text-editor %u'"),
                application("foot"),
            ],
            ..Bookmark::default()
        };
        assert!(opened_with(&item, "gnome-text-editor"));
        assert!(opened_with(&item, "foot"));
        assert!(!opened_with(&item, "gedit"));
    }
}
