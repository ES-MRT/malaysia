use bk::choices::RadioGroup;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::{Font, LIST_GROUP};
use malaysia_config::{
    AlertStyle, AppNotifications, Notifications, Previews, StoredValue, store_app, store_previews,
};

use crate::controls::RED;
use crate::localize::tr;

pub fn pane() -> Pane {
    let settings = Notifications::load();
    let apps = match settings.apps.is_empty() {
        true => Section::titled(tr!("application-notifications"))
            .row(Row::new(tr!("no-notifying-apps"))),
        false => settings.apps.iter().fold(
            Section::titled(tr!("application-notifications")),
            |section, (app_id, app)| {
                let row = Row::page(app.name.clone(), page_id(app_id));
                let row = match summary(app) {
                    Some(detail) => row.detail(detail),
                    None => row,
                };
                section.row(match &app.icon {
                    Some(icon) => row.icon(Image::contents_of_file(icon).app_icon()),
                    None => row,
                })
            },
        ),
    };
    let global_previews = Choice {
        label: tr!("show-previews"),
        choices: vec![
            tr!("previews-always"),
            tr!("previews-when-unlocked"),
            tr!("previews-never"),
        ],
        chosen: Previews::ALL[1..]
            .iter()
            .position(|previews| *previews == settings.previews)
            .unwrap_or_default(),
        radio: false,
        on_choose: Callback::new(|chosen: usize| {
            if let Err(error) = store_previews(Previews::ALL[chosen + 1]) {
                eprintln!("Show previews was not saved: {error}");
            }
        }),
    };
    let form = Form::new()
        .section(
            Section::new().row(
                Row::new(tr!("notifications"))
                    .detail(tr!("notifications-description"))
                    .symbol(Symbol::Bell, RED),
            ),
        )
        .section(
            Section::new()
                .header(SectionHeader {
                    title: tr!("notification-center"),
                    description: tr!("notification-center-description"),
                })
                .row(Row::new(tr!("show-previews")).control(global_previews)),
        )
        .section(apps);
    settings.apps.iter().fold(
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

fn summary(app: &AppNotifications) -> Option<String> {
    if !app.allow {
        return Some(tr!("notifications-off").to_owned());
    }
    let parts: Vec<&str> = [
        app.badge.then(|| tr!("badges-summary")),
        app.sound.then(|| tr!("sounds-summary")),
        app.desktop.then(|| tr!("desktop-summary")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (last, rest) = parts.split_last()?;
    Some(match rest {
        [] => (*last).to_owned(),
        _ => format!("{}{}{last}", rest.join(", "), tr!("summary-last-separator")),
    })
}

fn app_page(app_id: &str, app: &AppNotifications) -> Pane {
    let app_id: &'static str = Box::leak(app_id.to_owned().into_boxed_str());
    let header = Row::new(tr!("allow-notifications"))
        .detail(app.name.clone())
        .control(toggle(
            app_id,
            "allow",
            tr!("allow-notifications"),
            app.allow,
            false,
        ));
    let header = match &app.icon {
        Some(icon) => header.icon(Image::contents_of_file(icon).app_icon()),
        None => header.symbol(Symbol::Bell, RED),
    };
    let places = Places {
        desktop: toggle(app_id, "desktop", tr!("place-desktop"), app.desktop, true),
        center: toggle(
            app_id,
            "center",
            tr!("notification-center"),
            app.center,
            true,
        ),
        lock_screen: toggle(
            app_id,
            "lock-screen",
            tr!("place-lock-screen"),
            app.lock_screen,
            true,
        ),
    };
    let style = Choice {
        label: tr!("alert-style"),
        choices: vec![tr!("style-temporary"), tr!("style-persistent")],
        chosen: AlertStyle::ALL
            .iter()
            .position(|style| *style == app.style)
            .unwrap_or_default(),
        radio: true,
        on_choose: Callback::new(move |chosen: usize| {
            save(app_id, "style", AlertStyle::ALL[chosen].key())
        }),
    };
    let previews = Choice {
        label: tr!("show-previews"),
        choices: vec![
            tr!("previews-default"),
            tr!("previews-always"),
            tr!("previews-when-unlocked"),
            tr!("previews-never"),
        ],
        chosen: Previews::ALL
            .iter()
            .position(|previews| *previews == app.previews)
            .unwrap_or_default(),
        radio: false,
        on_choose: Callback::new(move |chosen: usize| {
            save(app_id, "previews", Previews::ALL[chosen].key())
        }),
    };
    let switch = |key: &'static str, label: &'static str, on: bool| {
        Row::new(label).control(toggle(app_id, key, label, on, false))
    };
    let form = Form::new()
        .section(Section::new().row(header))
        .section(
            Section::new()
                .illustration(places)
                .row(Row::new(tr!("alert-style")).control(style)),
        )
        .section(
            Section::new()
                .row(switch("badge", tr!("show-badges"), app.badge))
                .row(switch("sound", tr!("play-sound"), app.sound)),
        )
        .section(Section::new().row(Row::new(tr!("show-previews")).control(previews)));
    Pane::new(page_id(app_id), app.name.clone(), Symbol::Bell, RED, form)
}

fn toggle(
    app_id: &'static str,
    key: &'static str,
    label: &'static str,
    on: bool,
    checkbox: bool,
) -> Toggle {
    Toggle {
        label,
        on,
        checkbox,
        on_change: Callback::new(move |on: bool| save(app_id, key, on)),
    }
}

fn save(app_id: &str, key: &str, value: impl Into<StoredValue>) {
    if let Err(error) = store_app(app_id, key, value) {
        eprintln!("{key} of {app_id} was not saved: {error}");
    }
}

#[derive(PartialEq)]
struct SectionHeader {
    title: &'static str,
    description: &'static str,
}

impl Component for SectionHeader {
    fn render(&self) -> impl IntoElement {
        VStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Start)
            .spacing(SPACE_1)
            .child(Text::new(self.title).font(Font {
                weight: LIST_GROUP.header_weight,
                ..HEADLINE
            }))
            .child(
                Text::new(self.description)
                    .font(CAPTION)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                    .width(Size::fill()),
            )
    }
}

#[derive(PartialEq)]
struct Places {
    desktop: Toggle,
    center: Toggle,
    lock_screen: Toggle,
}

impl Component for Places {
    fn render(&self) -> impl IntoElement {
        let place = |toggle: &Toggle| {
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Center)
                .child(toggle.clone())
        };
        HStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .child(place(&self.desktop))
            .child(place(&self.center))
            .child(place(&self.lock_screen))
    }
}

#[derive(PartialEq)]
struct Choice {
    label: &'static str,
    choices: Vec<&'static str>,
    chosen: usize,
    radio: bool,
    on_choose: Callback<usize, ()>,
}

impl Component for Choice {
    fn render(&self) -> impl IntoElement {
        let selection = use_state(|| self.chosen);
        let mut stored = use_state(|| self.chosen);
        let on_choose = self.on_choose.clone();
        use_side_effect(move || {
            let chosen = *selection.read();
            if chosen != *stored.peek() {
                stored.set(chosen);
                on_choose.call(chosen);
            }
        });
        let element: Element = match self.radio {
            true => self
                .choices
                .iter()
                .fold(
                    RadioGroup::new(self.label, selection).style(|style| RadioGroupStyle {
                        axis: Axis::Horizontal,
                        ..style
                    }),
                    |radio, label| radio.option(*label),
                )
                .into(),
            false => self
                .choices
                .iter()
                .fold(PopUpButton::new(self.label, selection), |popup, label| {
                    popup.item(*label)
                })
                .into(),
        };
        element
    }
}

#[derive(Clone, PartialEq)]
struct Toggle {
    label: &'static str,
    on: bool,
    checkbox: bool,
    on_change: Callback<bool, ()>,
}

impl Component for Toggle {
    fn render(&self) -> impl IntoElement {
        let shown = use_state(|| self.on);
        let mut stored = use_state(|| self.on);
        let on_change = self.on_change.clone();
        use_side_effect(move || {
            let wanted = *shown.read();
            if wanted != *stored.peek() {
                stored.set(wanted);
                on_change.call(wanted);
            }
        });
        let element: Element = match self.checkbox {
            true => Checkbox::new(self.label, shown)
                .style(|style| CheckboxStyle {
                    label_position: Some(Edge::Top),
                    ..style
                })
                .into(),
            false => Switch::new(self.label, shown)
                .size(ControlSize::Mini)
                .into(),
        };
        element
    }
}
