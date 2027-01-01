use std::path::Path;
use std::time::Duration;

use bk::adornments::Badge;
use bk::app::use_watched;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{AppRule, Tiling, opened_by};
use design::SETTINGS_TILING_SHEET;
use services::apps::entry;
use services::bus::session;
use services::poll::use_polled;
use tools::SETTINGS_APP;
use torin::prelude::Content;

use super::more::BorderColor;
use super::{RULES_PAGE, list_sheet};
use crate::apps::{ListedApp, app_row, installed_except, named};
use crate::controls::{
    BLACK, app_icon, choice_popup, embedded, saved, secondary, sheet_button, use_loaded, use_synced,
};
use crate::localize::tr;
use crate::notifications::{SectionHeader, kept};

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

    fn is_called(&self, name: &str) -> bool {
        let tiling = Tiling {
            apps: vec![rule(name)],
            ..Tiling::default()
        };
        tiling.rule_of(&self.app_id, &self.command).is_some()
    }

    fn has_rule(&self, tiling: &Tiling) -> bool {
        tiling.rule_of(&self.app_id, &self.command).is_some()
    }

    fn add(&self) -> std::io::Result<()> {
        let mut apps = Tiling::load().apps;
        apps.extend(self.kept_as().map(rule));
        store(&apps)
    }
}

fn rule(app: &str) -> AppRule {
    AppRule {
        app: app.to_owned(),
        ..AppRule::default()
    }
}

fn store(apps: &[AppRule]) -> std::io::Result<()> {
    saved("the rules for apps", Tiling::store_apps(apps))
}

pub fn change(app: &str, edit: impl FnOnce(&mut AppRule)) -> std::io::Result<()> {
    let mut apps = Tiling::load().apps;
    if let Some(rule) = apps.iter_mut().find(|rule| rule.app == app) {
        edit(rule);
    }
    store(&apps)
}

fn here(tiling: &Tiling) -> impl Iterator<Item = &AppRule> {
    let shipped = Tiling::default().apps;
    let apps = tiling.apps.iter();
    apps.filter(move |rule| !shipped.contains(rule) || entry(&rule.app).is_some())
}

fn always_loose(rule: &AppRule) -> bool {
    rule.app == SETTINGS_APP
}

fn page_id(app: &str) -> &'static str {
    kept(format!("tiling-rules-{app}"))
}

fn tags(rule: &AppRule) -> Vec<&'static str> {
    let either = |chosen: Option<bool>, yes, no| chosen.map(|on| if on { yes } else { no });
    let border = either(
        rule.border,
        tr!("tiling-app-with-border"),
        tr!("tiling-app-without-border"),
    );
    let color = (rule.border != Some(false)).then_some(rule.border_color);
    let tags = [
        border,
        color.flatten().map(|_| tr!("tiling-app-own-color")),
        either(
            rule.window_buttons,
            tr!("tiling-app-with-buttons"),
            tr!("tiling-app-without-buttons"),
        ),
        either(
            rule.title_bar,
            tr!("tiling-app-with-title-bar"),
            tr!("tiling-app-without-title-bar"),
        ),
    ];
    tags.into_iter().flatten().collect()
}

pub fn section(tiling: &Tiling) -> Section {
    let section = Section::new().header(SectionHeader {
        title: tr!("tiling-apps"),
        description: tr!("tiling-apps-detail").into(),
    });
    let mut apps = here(tiling).peekable();
    match apps.peek() {
        None => section.row(Row::new(tr!("tiling-apps-empty"))),
        Some(_) => section.children(apps.map(|rule| AppLine { rule: rule.clone() })),
    }
}

pub fn add_button() -> Rect {
    sheet_button(tr!("tiling-apps-add"), |open| {
        ChooseApp { open }.into_element()
    })
}

#[derive(PartialEq)]
struct AppLine {
    rule: AppRule,
}

impl Component for AppLine {
    fn render(&self) -> impl IntoElement {
        let app = named(&self.rule.app);
        let (name, rule) = (app.name.clone(), self.rule.clone());
        let id = page_id(&rule.app);
        let link = PageLink::current();
        Button::new(name.clone())
            .label(move || line(&app, &rule))
            .style(|style| ButtonStyle {
                height: design::SETTINGS_RULE_HEIGHT,
                ..style.plain()
            })
            .width(Size::fill())
            .on_press(move |()| {
                if let Some(link) = link {
                    link.open(id);
                }
            })
    }
}

fn line(app: &ListedApp, rule: &AppRule) -> HStack {
    let tag = |text: &'static str, chosen: bool| {
        Badge::new(text).style(move |style| BadgeStyle {
            background: StateValue::new(match chosen {
                true => ShapeStyle::Color(Rgba {
                    a: design::SETTINGS_RULE_TAG_OPACITY,
                    ..bk::theme::resolved().control_accent
                }),
                false => ShapeStyle::Role(Role::SystemFill),
            }),
            label: StateValue::new(ShapeStyle::Role(Role::Label)),
            ..style
        })
    };
    let loose = rule.loose || always_loose(rule);
    let about = tags(rule);
    let plain = !loose && about.is_empty();
    let tags = HStack::new()
        .spacing(SPACE_1)
        .maybe_child(loose.then(|| tag(tr!("tiling-app-loose"), true)))
        .children(about.into_iter().map(|text| tag(text, false)))
        .maybe_child(plain.then(|| secondary(tr!("tiling-app-as-the-rest")).font(CAPTION)));
    HStack::new()
        .width(Size::fill())
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .maybe_child(app.icon.as_deref().map(app_icon))
        .child(
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Start)
                .spacing(SPACE_1)
                .child(Text::new(app.name.clone()))
                .child(tags),
        )
        .child(
            Image::system(Symbol::ChevronRight)
                .size(FormStyle::tengen().chevron_size)
                .color(Palette::current().tertiary_label),
        )
}

pub fn pages(page: Pane, tiling: &Tiling) -> Pane {
    here(tiling).fold(page, |page, rule| {
        page.page(Pane::new(
            page_id(&rule.app),
            named(&rule.app).name,
            Symbol::MenubarDockRectangle,
            BLACK,
            form(rule),
        ))
    })
}

fn form(rule: &AppRule) -> Form {
    let app = rule.app.clone();
    let switch = LooseSwitch {
        on: rule.loose || always_loose(rule),
        app: app.clone(),
    };
    let loose = Row::new(tr!("tiling-app-loose-switch")).detail(tr!("tiling-app-loose-detail"));
    let loose = match always_loose(rule) {
        true => loose
            .detail(tr!("tiling-loose-always"))
            .control(switch.disabled(true)),
        false => loose.control(switch),
    };
    let choice = |part: Part, title: &'static str| {
        Row::new(title).control(PartChoice {
            app: app.clone(),
            part,
            title,
            chosen: *part.of(&mut rule.clone()),
        })
    };
    let look =
        Section::titled(tr!("tiling-app-look")).row(choice(Part::Border, tr!("tiling-app-border")));
    let look = match rule.border {
        Some(false) => look,
        _ => look.row(Row::new(tr!("tiling-border-color")).control(BorderColor {
            app: Some(app.clone()),
            stored: rule.border_color,
        })),
    };
    Form::new()
        .section(Section::titled(tr!("tiling-app-place")).row(loose))
        .section(
            look.row(choice(Part::WindowButtons, tr!("tiling-tab-buttons")))
                .row(
                    choice(Part::TitleBar, tr!("tiling-app-title-bar"))
                        .detail(tr!("tiling-app-title-bar-detail")),
                ),
        )
        .section(Section::new().header(RemoveRule { app }))
}

#[derive(PartialEq)]
struct RemoveRule {
    app: String,
}

impl Component for RemoveRule {
    fn render(&self) -> impl IntoElement {
        let app = self.app.clone();
        let link = PageLink::current();
        Button::new(tr!("tiling-rule-remove")).on_press(move |_| {
            let mut apps = Tiling::load().apps;
            apps.retain(|rule| rule.app != app);
            if store(&apps).is_ok()
                && let Some(link) = link
            {
                link.replace(RULES_PAGE);
            }
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Border,
    WindowButtons,
    TitleBar,
}

impl Part {
    fn of(self, rule: &mut AppRule) -> &mut Option<bool> {
        match self {
            Part::Border => &mut rule.border,
            Part::WindowButtons => &mut rule.window_buttons,
            Part::TitleBar => &mut rule.title_bar,
        }
    }
}

#[derive(PartialEq)]
struct PartChoice {
    app: String,
    part: Part,
    title: &'static str,
    chosen: Option<bool>,
}

impl Component for PartChoice {
    fn render(&self) -> impl IntoElement {
        let (app, part) = (self.app.clone(), self.part);
        let choices = [
            (None, tr!("tiling-app-as-the-rest")),
            (Some(true), tr!("tiling-app-always")),
            (Some(false), tr!("tiling-app-never")),
        ];
        choice_popup(self.title, choices, self.chosen, move |chosen| {
            change(&app, |rule| *part.of(rule) = chosen)
        })
    }
}

#[derive(PartialEq)]
struct LooseSwitch {
    app: String,
    on: bool,
}

impl Component for LooseSwitch {
    fn render(&self) -> impl IntoElement {
        let app = self.app.clone();
        let shown = use_synced(self.on, move |on| change(&app, |rule| rule.loose = on));
        Switch::new(tr!("tiling-app-loose-switch"), shown).size(ControlSize::Mini)
    }
}

fn installed() -> Vec<ListedApp> {
    let apps = installed_except(&[]);
    apps.into_iter().map(ListedApp::from).collect()
}

#[derive(PartialEq)]
struct ChooseApp {
    open: State<bool>,
}

impl Component for ChooseApp {
    fn render(&self) -> impl IntoElement {
        let tiling = use_watched(|| vec![config::domain_path(Tiling::DOMAIN)], Tiling::load);
        let windows = use_polled(EVERY, Vec::new, open_windows);
        let installed = use_loaded(installed);
        let mut by_command = use_state(|| false);
        if *by_command.read() {
            return AddApp {
                windows: windows.read().clone(),
                open: self.open,
            }
            .into_element();
        }
        let tiling = tiling.read();
        let windows = windows.read();
        let mut nameless: Vec<&Window> = Vec::new();
        for window in windows.iter().filter(|window| !window.names_its_app) {
            let kept_as = window.kept_as();
            let listed = || nameless.iter().any(|other| other.kept_as() == kept_as);
            if kept_as.is_some() && !window.has_rule(&tiling) && !listed() {
                nameless.push(window);
            }
        }
        let open = self.open;
        let section = Section::new().header(SectionHeader {
            title: tr!("tiling-loose-add-title"),
            description: tr!("tiling-apps-add-detail").into(),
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
            section.row(row.control(add(window.clone(), open)))
        });
        let installed = installed.read();
        let without_rule = installed
            .iter()
            .map(|app| (app, Window::of_app(&app.id, &app.name)))
            .filter(|(_, window)| !window.has_rule(&tiling));
        let section = without_rule.fold(section, |section, (app, window)| {
            section.row(app_row(app).control(add(window, open)))
        });
        let other =
            Button::new(tr!("tiling-apps-by-command")).on_press(move |_| by_command.set(true));
        list_sheet(section, other, self.open).into_element()
    }
}

fn add(app: Window, mut open: State<bool>) -> Button {
    Button::new(tr!("add")).on_press(move |_| {
        if app.add().is_ok() {
            open.set(false);
        }
    })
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
        let mut add = move || {
            let name = typed.peek().trim().to_owned();
            if !name.is_empty() && Window::of_app(&name, &name).add().is_ok() {
                open.set(false);
            }
        };
        let field = TextField::new(typed, tr!("tiling-loose-name"))
            .prompt("visor.py")
            .autocorrection_disabled(true)
            .auto_focus(true)
            .on_submit(move |_| add());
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
                    move |_| add(),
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
