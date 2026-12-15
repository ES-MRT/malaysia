use bk::patterns::settings::Pane;
use bk::prelude::*;
use malaysia_config::{AlertStyle, AppNotifications, Notifications, Previews, store_app};

use crate::controls::{RED, unavailable};
use crate::localize::tr;

pub fn pane() -> Pane {
    let apps = Notifications::load().apps;
    let form = match apps.is_empty() {
        true => unavailable(tr!("no-notifying-apps")),
        false => Form::new().section(apps.iter().fold(
            Section::titled(tr!("application-notifications")),
            |section, (app_id, app)| {
                let row = Row::page(app.name.clone(), page_id(app_id)).detail(summary(app));
                match &app.icon {
                    Some(icon) => section.row(row.icon(Image::contents_of_file(icon).app_icon())),
                    None => section.row(row),
                }
            },
        )),
    };
    apps.iter().fold(
        Pane::new(
            "notifications",
            tr!("notifications"),
            Symbol::Bell,
            RED,
            form,
        ),
        |pane, (app_id, app)| pane.page(app_page(app_id, app)),
    )
}

fn page_id(app_id: &str) -> &'static str {
    Box::leak(format!("notifications-{app_id}").into_boxed_str())
}

fn summary(app: &AppNotifications) -> String {
    if !app.allow {
        return tr!("notifications-off").to_owned();
    }
    let style = match app.style {
        AlertStyle::None => None,
        AlertStyle::Temporary => Some(tr!("style-summary-temporary")),
        AlertStyle::Persistent => Some(tr!("style-summary-persistent")),
    };
    let parts: Vec<&str> = style
        .into_iter()
        .chain(app.sound.then(|| tr!("sound-summary")))
        .chain(app.badge.then(|| tr!("badge-summary")))
        .collect();
    parts.join(", ")
}

fn app_page(app_id: &str, app: &AppNotifications) -> Pane {
    let app_id: &'static str = Box::leak(app_id.to_owned().into_boxed_str());
    let switch = |key: &'static str, label: &'static str, on: bool| {
        Row::new(label).control(AppSwitch {
            app_id,
            key,
            label,
            on,
        })
    };
    let style = Row::new(tr!("alert-style")).control(AppChoice {
        app_id,
        key: "style",
        label: tr!("alert-style"),
        choices: AlertStyle::ALL
            .iter()
            .map(|style| style.key())
            .zip([
                tr!("style-none"),
                tr!("style-temporary"),
                tr!("style-persistent"),
            ])
            .collect(),
        chosen: AlertStyle::ALL
            .iter()
            .position(|style| *style == app.style)
            .unwrap_or_default(),
    });
    let previews = Row::new(tr!("show-previews")).control(AppChoice {
        app_id,
        key: "previews",
        label: tr!("show-previews"),
        choices: Previews::ALL
            .iter()
            .map(|previews| previews.key())
            .zip([
                tr!("previews-always"),
                tr!("previews-when-unlocked"),
                tr!("previews-never"),
            ])
            .collect(),
        chosen: Previews::ALL
            .iter()
            .position(|previews| *previews == app.previews)
            .unwrap_or_default(),
    });
    let form = Form::new()
        .section(Section::new().row(switch("allow", tr!("allow-notifications"), app.allow)))
        .section(
            Section::new()
                .row(style)
                .row(switch(
                    "lock-screen",
                    tr!("show-on-lock-screen"),
                    app.lock_screen,
                ))
                .row(switch(
                    "center",
                    tr!("show-in-notification-center"),
                    app.center,
                ))
                .row(switch("badge", tr!("badge-app-icon"), app.badge))
                .row(switch("sound", tr!("play-sound"), app.sound)),
        )
        .section(Section::new().row(previews));
    Pane::new(page_id(app_id), app.name.clone(), Symbol::Bell, RED, form)
}

#[derive(PartialEq)]
struct AppChoice {
    app_id: &'static str,
    key: &'static str,
    label: &'static str,
    choices: Vec<(&'static str, &'static str)>,
    chosen: usize,
}

impl Component for AppChoice {
    fn render(&self) -> impl IntoElement {
        let selection = use_state(|| self.chosen);
        let mut stored = use_state(|| self.chosen);
        let (app_id, key, choices) = (self.app_id, self.key, self.choices.clone());
        use_side_effect(move || {
            let chosen = *selection.read();
            if chosen != *stored.peek() {
                stored.set(chosen);
                if let Err(error) = store_app(app_id, key, choices[chosen].0) {
                    eprintln!("{key} of {app_id} was not saved: {error}");
                }
            }
        });
        self.choices.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, label)| popup.item(*label),
        )
    }
}

#[derive(PartialEq)]
struct AppSwitch {
    app_id: &'static str,
    key: &'static str,
    label: &'static str,
    on: bool,
}

impl Component for AppSwitch {
    fn render(&self) -> impl IntoElement {
        let shown = use_state(|| self.on);
        let mut stored = use_state(|| self.on);
        let (app_id, key) = (self.app_id, self.key);
        use_side_effect(move || {
            let wanted = *shown.read();
            if wanted != *stored.peek() {
                stored.set(wanted);
                if let Err(error) = store_app(app_id, key, wanted) {
                    eprintln!("{key} of {app_id} was not saved: {error}");
                }
            }
        });
        Switch::new(self.label, shown).size(ControlSize::Mini)
    }
}
