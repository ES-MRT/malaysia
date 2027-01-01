use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;

use bk::app::use_watched;
use bk::choices::RadioGroup;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    AlertStyle, AppNotifications, Grouping, Notifications, Previews, StoredValue, domain_path,
    store_app, store_previews,
};
use ctdesign::{Font, LIST_GROUP};

use crate::controls::{RED, StoredSwitch, app_icon, saved, use_synced};
use crate::localize::tr;

const PLACE: [f32; 2] = [88.0, 58.0];
const DESKTOP: &[u8] = include_bytes!("symbols/place-desktop.svg");
const CENTER: &[u8] = include_bytes!("symbols/place-center.svg");
const LOCK_SCREEN: &[u8] = include_bytes!("symbols/place-lock-screen.svg");

pub fn pane() -> Pane {
    let settings = use_watched(|| vec![domain_path("notifications")], Notifications::load);
    let settings = settings.read().clone();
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
                    Some(icon) => row.icon(app_icon(icon)),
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
        disabled: false,
        on_choose: Callback::new(|chosen: usize| {
            saved("Show previews", store_previews(Previews::ALL[chosen + 1]))
        }),
    };
    let form = Form::new()
        .section(
            Section::new().row(
                Row::new(tr!("notifications"))
                    .detail(tr!("notifications-description"))
                    .symbol(Symbol::BellBadgeFill, RED),
            ),
        )
        .section(
            Section::new()
                .header(SectionHeader {
                    title: tr!("notification-center"),
                    description: tr!("notification-center-description").into(),
                })
                .row(Row::new(tr!("show-previews")).control(global_previews))
                .row(Row::new(tr!("show-notifications")))
                .row(Row::new(tr!("when-locked")).control(StoredSwitch {
                    domain: "notifications",
                    key: "lock-screen",
                    label: tr!("when-locked"),
                    on: settings.lock_screen,
                })),
        )
        .section(apps);
    settings.apps.iter().fold(
        Pane::new(
            "notifications",
            tr!("notifications"),
            Symbol::BellBadgeFill,
            RED,
            form,
        ),
        |pane, (app_id, app)| pane.page(app_page(app_id, app)),
    )
}

fn page_id(app_id: &str) -> &'static str {
    kept(format!("notifications-{app_id}"))
}

pub fn kept(id: String) -> &'static str {
    thread_local! {
        static KEPT: RefCell<BTreeSet<&'static str>> = const { RefCell::new(BTreeSet::new()) };
    }
    KEPT.with_borrow_mut(|kept| {
        kept.get(id.as_str()).copied().unwrap_or_else(|| {
            let id: &'static str = Box::leak(id.into_boxed_str());
            kept.insert(id);
            id
        })
    })
}

fn summary(app: &AppNotifications) -> Option<String> {
    if !app.allow {
        return Some(tr!("notifications-off").to_owned());
    }
    let parts: Vec<&str> = [
        app.badge.then(|| tr!("badges-summary")),
        app.sound.then(|| tr!("sounds-summary")),
        app.urgent.then(|| tr!("urgent-summary")),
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
    let app_id = kept(app_id.to_owned());
    let header = Row::new(tr!("allow-notifications"))
        .detail(app.name.clone())
        .control(toggle(
            app_id,
            "allow",
            tr!("allow-notifications"),
            app.allow,
            Some(ControlSize::Small),
        ));
    let header = match &app.icon {
        Some(icon) => header.icon(app_icon(icon)),
        None => header.symbol(Symbol::BellBadgeFill, RED),
    };
    let places = Places {
        desktop: toggle(app_id, "desktop", tr!("place-desktop"), app.desktop, None),
        center: toggle(
            app_id,
            "center",
            tr!("notification-center"),
            app.center,
            None,
        ),
        lock_screen: toggle(
            app_id,
            "lock-screen",
            tr!("place-lock-screen"),
            app.lock_screen,
            None,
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
        disabled: !app.desktop,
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
        disabled: false,
        on_choose: Callback::new(move |chosen: usize| {
            save(app_id, "previews", Previews::ALL[chosen].key())
        }),
    };
    let grouping = Choice {
        label: tr!("notification-grouping"),
        choices: vec![tr!("grouping-automatic"), tr!("notifications-off")],
        chosen: Grouping::ALL
            .iter()
            .position(|grouping| *grouping == app.grouping)
            .unwrap_or_default(),
        radio: false,
        disabled: false,
        on_choose: Callback::new(move |chosen: usize| {
            save(app_id, "grouping", Grouping::ALL[chosen].key())
        }),
    };
    let switch = |key: &'static str, label: &'static str, on: bool| {
        Row::new(label).control(toggle(app_id, key, label, on, Some(ControlSize::Mini)))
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
                .row(switch("urgent", tr!("notifications-urgent"), app.urgent))
                .row(switch("badge", tr!("show-badges"), app.badge))
                .row(switch("sound", tr!("play-sound"), app.sound)),
        )
        .section(
            Section::new()
                .row(Row::new(tr!("show-previews")).control(previews))
                .row(Row::new(tr!("notification-grouping")).control(grouping)),
        );
    Pane::new(
        page_id(app_id),
        app.name.clone(),
        Symbol::BellBadgeFill,
        RED,
        form,
    )
}

fn toggle(
    app_id: &'static str,
    key: &'static str,
    label: &'static str,
    on: bool,
    switch: Option<ControlSize>,
) -> Toggle {
    Toggle {
        label: label.into(),
        on,
        switch,
        on_change: Callback::new(move |on: bool| save(app_id, key, on)),
    }
}

fn save(app_id: &str, key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(&format!("{key} of {app_id}"), store_app(app_id, key, value))
}

#[derive(PartialEq)]
pub struct SectionHeader {
    pub title: &'static str,
    pub description: Cow<'static, str>,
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
                Text::new(self.description.clone())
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
        let [width, height] = PLACE;
        let place = |picture: &'static [u8], toggle: &Toggle| {
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Center)
                .spacing(SPACE_2)
                .child(Image::data(picture).frame(width, height))
                .child(toggle.clone())
        };
        HStack::new()
            .width(Size::fill())
            .padding(SPACE_4)
            .child(place(DESKTOP, &self.desktop))
            .child(place(CENTER, &self.center))
            .child(place(LOCK_SCREEN, &self.lock_screen))
    }
}

#[derive(PartialEq)]
struct Choice {
    label: &'static str,
    choices: Vec<&'static str>,
    chosen: usize,
    radio: bool,
    disabled: bool,
    on_choose: Callback<usize, std::io::Result<()>>,
}

impl Component for Choice {
    fn render(&self) -> impl IntoElement {
        let on_choose = self.on_choose.clone();
        let selection = use_synced(self.chosen, move |chosen| on_choose.call(chosen));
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
                .disabled(self.disabled)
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
pub struct Toggle {
    pub label: std::borrow::Cow<'static, str>,
    pub on: bool,
    pub switch: Option<ControlSize>,
    pub on_change: Callback<bool, std::io::Result<()>>,
}

impl Component for Toggle {
    fn render(&self) -> impl IntoElement {
        let on_change = self.on_change.clone();
        let shown = use_synced(self.on, move |on| on_change.call(on));
        let element: Element = match self.switch {
            None => Checkbox::new(self.label.clone(), shown)
                .style(|style| CheckboxStyle {
                    label_position: Some(Edge::Top),
                    ..style
                })
                .into(),
            Some(size) => Switch::new(self.label.clone(), shown).size(size).into(),
        };
        element
    }
}
