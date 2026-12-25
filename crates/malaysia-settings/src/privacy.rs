use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::bus::{Presence, presence, run_on, run_while_shown, session, system};
use cursetools::permissions::{self, AppPermissions};
use cursetools::volumes::startup_disk_encrypted;
use malaysia_config::{Privacy, domain_path};

use crate::apps::{app_row, named};
use crate::controls::{
    BLUE, CYAN, GRAY, GREEN, INDIGO, LiveSwitch, ORANGE, RED, StoredSwitch, embedded, not_changed,
    pane_form,
};
use crate::localize::tr;
use crate::network::FIREWALL;

const LOCATION_PAGE: &str = "privacy-location";

#[derive(Clone, Copy, PartialEq)]
enum Kept {
    PerApp {
        id: &'static str,
        on: &'static [&'static str],
        off: &'static [&'static str],
    },
    PerGrant,
}

#[derive(Clone, Copy, PartialEq)]
struct Permission {
    page: &'static str,
    table: &'static str,
    kept: Kept,
    symbol: Symbol,
    tint: Rgba,
}

const YES: &[&str] = &["yes"];
const NO: &[&str] = &["no"];

const LOCATION: Permission = Permission {
    page: LOCATION_PAGE,
    table: "location",
    kept: Kept::PerApp {
        id: "location",
        on: &["EXACT", "0"],
        off: &["NONE", "0"],
    },
    symbol: Symbol::PaperPlane,
    tint: BLUE,
};

const PERMISSIONS: [Permission; 7] = [
    Permission {
        page: "privacy-camera",
        table: "devices",
        kept: Kept::PerApp {
            id: "camera",
            on: YES,
            off: NO,
        },
        symbol: Symbol::Camera,
        tint: GREEN,
    },
    Permission {
        page: "privacy-screen-recording",
        table: "screencast",
        kept: Kept::PerGrant,
        symbol: Symbol::Display,
        tint: RED,
    },
    Permission {
        page: "privacy-screenshots",
        table: "screenshot",
        kept: Kept::PerApp {
            id: "screenshot",
            on: YES,
            off: NO,
        },
        symbol: Symbol::RectangleDashed,
        tint: ORANGE,
    },
    Permission {
        page: "privacy-remote-control",
        table: "remote-desktop",
        kept: Kept::PerGrant,
        symbol: Symbol::DesktopComputer,
        tint: INDIGO,
    },
    Permission {
        page: "privacy-background",
        table: "background",
        kept: Kept::PerApp {
            id: "background",
            on: YES,
            off: NO,
        },
        symbol: Symbol::Clock,
        tint: GRAY,
    },
    Permission {
        page: "privacy-notifications",
        table: "notifications",
        kept: Kept::PerApp {
            id: "notification",
            on: YES,
            off: NO,
        },
        symbol: Symbol::BellBadgeFill,
        tint: RED,
    },
    Permission {
        page: "privacy-wallpaper",
        table: "wallpaper",
        kept: Kept::PerApp {
            id: "wallpaper",
            on: YES,
            off: NO,
        },
        symbol: Symbol::Photo,
        tint: CYAN,
    },
];

impl Permission {
    fn title(self) -> &'static str {
        match self.table {
            "location" => tr!("location-services"),
            "devices" => tr!("camera"),
            "screencast" => tr!("screen-recording"),
            "screenshot" => tr!("screenshots"),
            "remote-desktop" => tr!("remote-control"),
            "background" => tr!("run-in-background"),
            "notifications" => tr!("notifications"),
            _ => tr!("change-wallpaper"),
        }
    }

    fn description(self) -> &'static str {
        match self.table {
            "location" => tr!("location-apps-footer"),
            "devices" => tr!("camera-footer"),
            "screencast" => tr!("screen-recording-footer"),
            "screenshot" => tr!("screenshots-footer"),
            "remote-desktop" => tr!("remote-control-footer"),
            "background" => tr!("run-in-background-footer"),
            "notifications" => tr!("portal-notifications-footer"),
            _ => tr!("change-wallpaper-footer"),
        }
    }

    fn read(self, bus: &zbus::blocking::Connection) -> zbus::Result<Vec<Entry>> {
        match self.kept {
            Kept::PerApp { id, off, .. } => {
                Ok(entries(permissions::lookup(bus, self.table, id)?, off))
            }
            Kept::PerGrant => Ok(permissions::grants(bus, self.table)?
                .into_iter()
                .map(|(app, grant)| Entry {
                    app,
                    allowed: true,
                    grant: Some(grant),
                })
                .collect()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    app: String,
    allowed: bool,
    grant: Option<String>,
}

fn entries(apps: AppPermissions, off: &[&str]) -> Vec<Entry> {
    apps.into_iter()
        .map(|(app, stored)| {
            let stored = stored.first().map(String::as_str);
            let refused = stored == off.first().copied();
            Entry {
                app,
                allowed: !refused && !matches!(stored, None | Some("ask")),
                grant: None,
            }
        })
        .collect()
}

pub fn pane() -> Pane {
    let location = Pane::new(
        LOCATION_PAGE,
        tr!("location-services"),
        LOCATION.symbol,
        LOCATION.tint,
        pane_form(Location),
    );
    PERMISSIONS.into_iter().fold(
        Pane::new(
            "privacy",
            tr!("privacy-security"),
            Symbol::HandRaisedFill,
            BLUE,
            pane_form(Overview),
        )
        .topic(tr!("disk-encryption"))
        .topic(tr!("firewall"))
        .page(location),
        |pane, permission| {
            pane.page(Pane::new(
                permission.page,
                permission.title(),
                permission.symbol,
                permission.tint,
                pane_form(Apps { permission }),
            ))
        },
    )
}

fn allowed_count(entries: &[Entry]) -> String {
    match entries.iter().filter(|entry| entry.allowed).count() {
        0 => tr!("none").to_owned(),
        count => tr!("allowed-count", count = count),
    }
}

fn use_location_services() -> bool {
    let privacy = use_watched(
        || vec![domain_path("privacy")],
        || Privacy::load().location_services,
    );
    *privacy.read()
}

#[derive(PartialEq)]
struct Overview;

impl Component for Overview {
    fn render(&self) -> impl IntoElement {
        let mut counts = use_state(|| None::<Vec<String>>);
        let mut encrypted = use_state(|| None::<bool>);
        let mut fire = use_state(|| Presence::Missing);
        use_hook(move || {
            run_while_shown(
                || {
                    let bus = session()?;
                    PERMISSIONS
                        .iter()
                        .map(|permission| Ok(allowed_count(&permission.read(&bus)?)))
                        .collect::<zbus::Result<Vec<String>>>()
                },
                move |read| counts.set(read.ok()),
            );
            run_while_shown(startup_disk_encrypted, move |read| encrypted.set(read));
            run_while_shown(
                || system().and_then(|bus| presence(&bus, FIREWALL)),
                move |read| fire.set(read.unwrap_or(Presence::Missing)),
            );
        });
        let location_on = match use_location_services() {
            true => tr!("on"),
            false => tr!("off"),
        };
        let mut form = Form::new()
            .section(
                Section::new().row(
                    Row::new(tr!("privacy"))
                        .detail(tr!("privacy-description"))
                        .symbol(Symbol::HandRaisedFill, BLUE),
                ),
            )
            .section(
                Section::new().row(
                    Row::page(LOCATION.title(), LOCATION.page)
                        .detail(location_on)
                        .symbol(LOCATION.symbol, LOCATION.tint),
                ),
            );
        if let Some(counts) = &*counts.read() {
            form = form.section(
                PERMISSIONS
                    .iter()
                    .zip(counts)
                    .fold(Section::new(), |section, (permission, count)| {
                        section.row(
                            Row::page(permission.title(), permission.page)
                                .detail(count.clone())
                                .symbol(permission.symbol, permission.tint),
                        )
                    })
                    .footer(tr!("portal-footer")),
            );
        }
        form = form.section(
            Section::new()
                .row(
                    Row::page(tr!("accessibility"), "assistant")
                        .detail(tr!("privacy-accessibility-detail"))
                        .symbol(Symbol::Accessibility, BLUE),
                )
                .row(
                    Row::page(tr!("automation"), "assistant-apps")
                        .detail(tr!("automation-detail"))
                        .symbol(Symbol::Gear, GRAY),
                ),
        );
        let encryption = (*encrypted.read()).map(|on| {
            let (dot, detail) = match on {
                true => (SystemColor::Green, tr!("disk-encryption-on")),
                false => (SystemColor::Orange, tr!("disk-encryption-off")),
            };
            Row::new(tr!("disk-encryption"))
                .detail(detail)
                .status(dot)
                .symbol(Symbol::InternalDrive, GRAY)
        });
        let wall = match *fire.read() {
            Presence::Missing => None,
            Presence::Active => Some((SystemColor::Green, tr!("active"))),
            Presence::Inactive => Some((SystemColor::Red, tr!("inactive"))),
        }
        .map(|(dot, detail)| {
            Row::page(tr!("firewall"), "network")
                .detail(detail)
                .status(dot)
                .symbol(Symbol::Lock, ORANGE)
        });
        let security: Vec<Row> = encryption.into_iter().chain(wall).collect();
        if !security.is_empty() {
            form = form.section(
                security
                    .into_iter()
                    .fold(Section::titled(tr!("security")), Section::row),
            );
        }
        embedded(form)
    }
}

#[derive(PartialEq)]
struct Location;

impl Component for Location {
    fn render(&self) -> impl IntoElement {
        let mut available = use_state(|| true);
        use_hook(move || {
            run_while_shown(cursetools::geoclue::installed, move |found| {
                available.set(found)
            })
        });
        let on = use_location_services();
        let footer = match *available.read() {
            true => tr!("location-services-footer"),
            false => tr!("location-services-unavailable"),
        };
        let switch = Section::new()
            .row(Row::new(tr!("location-services")).control(StoredSwitch {
                domain: "privacy",
                key: "location-services",
                label: tr!("location-services"),
                on,
            }))
            .footer(footer);
        VStack::new()
            .width(Size::fill())
            .child(embedded(Form::new().section(switch)))
            .maybe_child(on.then_some(Apps {
                permission: LOCATION,
            }))
    }
}

#[derive(PartialEq)]
struct Apps {
    permission: Permission,
}

impl Component for Apps {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.permission.page)
    }

    fn render(&self) -> impl IntoElement {
        let permission = self.permission;
        let mut listed = use_state(|| None::<Result<Vec<Entry>, ()>>);
        let mut failure = use_state(|| None::<String>);
        let mut attempts = use_state(|| 0u32);
        use_hook(move || {
            run_while_shown(
                move || session().and_then(|bus| permission.read(&bus)),
                move |read| listed.set(Some(read.map_err(drop))),
            )
        });
        let entries = match listed.read().clone() {
            None => return rect().into_element(),
            Some(Err(())) => {
                return embedded(
                    Form::new()
                        .section(Section::new().row(Row::new(tr!("permissions-unavailable")))),
                )
                .into_element();
            }
            Some(Ok(entries)) => entries,
        };
        let store = move |entry: Entry, on: bool| {
            run_on(
                session,
                move |bus| {
                    let stored = match (permission.kept, &entry.grant) {
                        (Kept::PerApp { id, on: yes, off }, _) => {
                            let value = if on { yes } else { off };
                            permissions::set(bus, permission.table, id, &entry.app, value)
                        }
                        (Kept::PerGrant, Some(grant)) => {
                            permissions::revoke(bus, permission.table, grant)
                        }
                        (Kept::PerGrant, None) => Ok(()),
                    };
                    Ok((stored, permission.read(bus)?))
                },
                move |result| {
                    if attempts.try_peek().is_none() {
                        return;
                    }
                    *attempts.write() += 1;
                    match result {
                        Ok((stored, read)) => {
                            failure.set(stored.err().map(|error| not_changed(&error)));
                            listed.set(Some(Ok(read)));
                        }
                        Err(error) => failure.set(Some(not_changed(&error))),
                    }
                },
            )
        };
        let row = |entry: &Entry| {
            let row = match entry.app.is_empty() {
                true => Row::new(tr!("unidentified-apps")).symbol(Symbol::SquareGrid, GRAY),
                false => app_row(&named(&entry.app)),
            };
            let changed = entry.clone();
            match permission.kept {
                Kept::PerApp { .. } => {
                    row.control(rect().key(*attempts.read()).child(LiveSwitch {
                        label: permission.title().into(),
                        size: ControlSize::Mini,
                        on: entry.allowed,
                        toggle: Callback::new(move |(on, _): (bool, State<bool>)| {
                            store(changed.clone(), on)
                        }),
                    }))
                }
                Kept::PerGrant => row.control(
                    Button::new(tr!("remove")).on_press(move |_| store(changed.clone(), false)),
                ),
            }
        };
        let section = match entries.is_empty() {
            true => Section::new().row(Row::new(tr!("no-apps-asked"))),
            false => entries
                .iter()
                .fold(Section::new(), |section, entry| section.row(row(entry))),
        };
        let footer = failure
            .read()
            .clone()
            .unwrap_or_else(|| permission.description().to_owned());
        embedded(Form::new().section(section.footer(footer))).into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_allowed_only_by_a_stored_yes_or_a_location_level() {
        let stored = |value: &[&str]| -> AppPermissions {
            [(
                "org.lab.App".to_owned(),
                value.iter().map(|part| (*part).to_owned()).collect(),
            )]
            .into()
        };
        let allowed = |value: &[&str], off: &[&str]| entries(stored(value), off)[0].allowed;
        assert!(allowed(&["yes"], NO));
        assert!(!allowed(&["no"], NO));
        assert!(!allowed(&["ask"], NO));
        assert!(!allowed(&[], NO));
        assert!(allowed(&["CITY", "0"], &["NONE", "0"]));
        assert!(!allowed(&["NONE", "0"], &["NONE", "0"]));
    }
}
