use std::path::Path;
use std::time::Duration;

use bk::app::use_watched;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{Tiling, opened_by};
use design::SETTINGS_TILING_SHEET;
use services::apps::entry;
use services::bus::session;
use services::poll::use_polled;
use tools::SETTINGS_APP;

use super::list_sheet;
use crate::apps::{ListedApp, app_row, installed_except, named};
use crate::controls::{embedded, keep, secondary, sheet_button, use_loaded, use_synced};
use crate::localize::tr;
use crate::notifications::SectionHeader;

const COMPOSITOR: &str = "org.malaysia.Spaces";
const PATH: &str = "/org/malaysia/Spaces";
const INTERFACE: &str = "org.malaysia.Spaces1";
const EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq)]
struct Window {
    title: String,
    app_id: String,
    command: Vec<String>,
    names_its_app: bool,
}

fn open_windows() -> Vec<Window> {
    let told = session().and_then(|bus| {
        let reply = bus.call_method(Some(COMPOSITOR), PATH, Some(INTERFACE), "Windows", &())?;
        reply.body().deserialize()
    });
    let told: Vec<(String, String, Vec<String>)> = told.unwrap_or_default();
    told.into_iter()
        .map(|(title, app_id, command)| Window {
            names_its_app: entry(&app_id).is_some(),
            title,
            app_id,
            command,
        })
        .collect()
}

impl Window {
    fn of_app(id: &str, name: &str) -> Window {
        Window {
            title: name.to_owned(),
            app_id: id.to_owned(),
            ..Window::default()
        }
    }

    fn opened(&self) -> impl Iterator<Item = &str> {
        opened_by(self.command.iter().map(String::as_str))
            .filter_map(|path| Path::new(path).file_name()?.to_str())
    }

    fn kept_as(&self) -> Option<&str> {
        let program = self.opened().next();
        let named = Some(self.app_id.as_str()).filter(|id| !id.is_empty() && Some(*id) != program);
        named.or(self.opened().last())
    }

    fn is_loose(&self, tiling: &Tiling) -> bool {
        tiling.leaves_loose(&self.app_id, self.command.iter().map(String::as_str))
    }

    fn is_called(&self, name: &str) -> bool {
        self.is_loose(&Tiling {
            loose_apps: vec![name.to_owned()],
            ..Tiling::default()
        })
    }

    fn store(&self, loose: bool) -> std::io::Result<()> {
        let mut apps = Tiling::load().loose_apps;
        apps.retain(|name| !self.is_called(name));
        apps.extend(self.kept_as().filter(|_| loose).map(str::to_owned));
        keep(Tiling::DOMAIN, "loose-apps", apps)
    }
}

fn here(tiling: &Tiling) -> Vec<String> {
    let shipped = Tiling::default().loose_apps;
    let mut apps = tiling.loose_apps.clone();
    apps.retain(|app| !shipped.contains(app) || entry(app).is_some());
    apps
}

pub fn row(tiling: &Tiling) -> Row {
    let names: Vec<String> = here(tiling).iter().map(|app| named(app).name).collect();
    let names = match names.is_empty() {
        true => tr!("tiling-loose-none").to_owned(),
        false => names.join(", "),
    };
    Row::new(tr!("tiling-loose-apps"))
        .detail(names)
        .control(ChooseApps)
}

#[derive(PartialEq)]
struct ChooseApps;

impl Component for ChooseApps {
    fn render(&self) -> impl IntoElement {
        sheet_button(tr!("tiling-loose-choose"), |open| {
            LooseApps { open }.into_element()
        })
    }
}

fn installed() -> Vec<ListedApp> {
    let apps = installed_except(&[]);
    apps.into_iter().map(ListedApp::from).collect()
}

fn saved_by_hand(tiling: &Tiling) -> Vec<String> {
    let mut apps = here(tiling);
    apps.retain(|app| entry(app).is_none());
    apps
}

#[derive(PartialEq)]
struct LooseApps {
    open: State<bool>,
}

impl Component for LooseApps {
    fn render(&self) -> impl IntoElement {
        let tiling = use_watched(|| vec![config::domain_path(Tiling::DOMAIN)], Tiling::load);
        let windows = use_polled(EVERY, Vec::new, open_windows);
        let installed = use_loaded(installed);
        let mut by_hand = use_hook(|| saved_by_hand(&Tiling::load()));
        let mut adding = use_state(|| false);
        if *adding.read() {
            return AddApp {
                windows: windows.read().clone(),
                open: adding,
            }
            .into_element();
        }
        let tiling = tiling.read();
        let windows = windows.read();
        let mut nameless: Vec<&Window> = Vec::new();
        for window in windows.iter().filter(|window| !window.names_its_app) {
            let kept_as = window.kept_as();
            if kept_as.is_some() && !nameless.iter().any(|other| other.kept_as() == kept_as) {
                nameless.push(window);
            }
        }
        for app in saved_by_hand(&tiling) {
            if !by_hand.contains(&app) {
                by_hand.push(app);
            }
        }
        by_hand.retain(|app| !nameless.iter().any(|window| window.is_called(app)));

        let switch = |app: Window| LooseSwitch {
            on: app.is_loose(&tiling),
            app,
        };
        let section = Section::new().header(SectionHeader {
            title: tr!("tiling-loose-title"),
            description: tr!("tiling-loose-detail").into(),
        });
        let section = by_hand.iter().fold(section, |section, app| {
            section.row(app_row(&named(app)).control(switch(Window::of_app(app, app))))
        });
        let section = nameless.into_iter().fold(section, |section, window| {
            let opened = window.opened().collect::<Vec<_>>().join(" ");
            let detail = match opened.is_empty() {
                true => tr!("tiling-loose-internal-name", name = window.app_id.as_str()),
                false => tr!("tiling-loose-nameless", command = opened),
            };
            let shown = ListedApp {
                name: window.title.clone(),
                ..named(&window.app_id)
            };
            let row = app_row(&shown).detail(detail);
            section.row(row.control(switch(window.clone())))
        });
        let section = installed.read().iter().fold(section, |section, app| {
            let row = app_row(app);
            let switch = switch(Window::of_app(&app.id, &app.name));
            section.row(match app.id == SETTINGS_APP {
                true => row
                    .detail(tr!("tiling-loose-always"))
                    .control(LooseSwitch { on: true, ..switch }.disabled(true)),
                false => row.control(switch),
            })
        });
        let add = Button::new(tr!("tiling-loose-add")).on_press(move |_| adding.set(true));
        list_sheet(section, add, self.open).into_element()
    }
}

#[derive(PartialEq)]
struct LooseSwitch {
    app: Window,
    on: bool,
}

impl Component for LooseSwitch {
    fn render(&self) -> impl IntoElement {
        let app = self.app.clone();
        let shown = use_synced(self.on, move |on| app.store(on));
        Switch::new(self.app.title.clone(), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct AddApp {
    windows: Vec<Window>,
    open: State<bool>,
}

impl Component for AddApp {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let typed = use_state(String::new);
        let name = typed.read().trim().to_owned();
        let called: Vec<&str> = self
            .windows
            .iter()
            .filter(|window| window.is_called(&name))
            .map(|window| window.title.as_str())
            .collect();
        let told = match called.is_empty() {
            true => tr!("tiling-loose-not-open").to_owned(),
            false => tr!("tiling-loose-open", windows = called.join(", ")),
        };
        let field = TextField::new(typed, tr!("tiling-loose-name"))
            .prompt("visor.py")
            .autocorrection_disabled(true)
            .auto_focus(true);
        let section = Section::new()
            .header(SectionHeader {
                title: tr!("tiling-loose-add-title"),
                description: tr!("tiling-loose-add-detail").into(),
            })
            .row(Row::new(tr!("tiling-loose-name")).control(field))
            .footer(tr!("tiling-loose-name-help"));
        let unnamed = name.is_empty();
        let [width, _] = SETTINGS_TILING_SHEET;
        VStack::new()
            .width(Size::px(width))
            .spacing(SPACE_3)
            .child(embedded(Form::new().section(section)))
            .maybe_child((!unnamed).then(|| secondary(told)))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| open.set(false),
                    tr!("add"),
                    move |_| {
                        if Window::of_app(&name, &name).store(true).is_ok() {
                            open.set(false);
                        }
                    },
                )
                .confirm_disabled(unnamed),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_kept_by_a_name_that_finds_it_again_and_not_by_its_interpreter() {
        let window = |app_id: &str, command: &[&str]| Window {
            app_id: app_id.to_owned(),
            command: command.iter().map(|part| (*part).to_owned()).collect(),
            ..Window::default()
        };
        let camera = ["/usr/bin/python3", "-u", "/home/ana/visor.py"];
        for (window, name) in [
            (window("", &camera), "visor.py"),
            (window("python3", &camera), "visor.py"),
            (window("org.gimp.GIMP", &["/usr/bin/gimp"]), "org.gimp.GIMP"),
            (window("Gimp", &[]), "Gimp"),
            (window("game", &["/opt/game/game"]), "game"),
        ] {
            assert_eq!(window.kept_as(), Some(name));
            assert!(window.is_called(name));
        }
        assert_eq!(window("", &[]).kept_as(), None);
    }
}
