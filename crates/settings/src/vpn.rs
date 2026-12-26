use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use bk::menu::MenuItem;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use ctappearance::desktop_entry::DesktopEntry;
use services::apps::{app_id, entry};
use services::bus::{Feed, Live, report, run, run_authorized, run_in_background};
use services::nm::{self, Joined, Link, Nm, Vpn, WIREGUARD};
use services::nm_profile::Settings;
use services::poll::use_polled;
use services::vpn::{self, SERVICE_PREFIX};
use simple::launch::launch;
use zbus::zvariant::OwnedObjectPath;

use crate::controls::{
    BLUE, LiveSwitch, action_menu, done_row, embedded, more, pane_form, reason, unavailable,
};
use crate::localize::tr;
use crate::network::status;
use crate::service_details::{self, ServiceSheet};
use crate::vpn_forms::{KINDS, PluginForm, Target, WireguardForm, kind_of};

const TICK: Duration = Duration::from_secs(1);
const IMPORT: &str = "import";

pub fn pane(nm: Live<Nm>) -> Pane {
    Pane::new("vpn", tr!("vpn"), Symbol::Vpn, BLUE, pane_form(Vpns { nm }))
        .topic(tr!("add-vpn"))
        .topic("WireGuard")
        .topic("OpenVPN")
}

fn kind_name(kind: &str) -> String {
    match kind_of(kind) {
        _ if kind == WIREGUARD => "WireGuard".to_owned(),
        Some(known) => known.name.to_owned(),
        None => kind.trim_start_matches(SERVICE_PREFIX).to_owned(),
    }
}

fn open(app: &DesktopEntry, token: impl Future<Output = Option<String>>) -> io::Result<()> {
    let token = zbus::block_on(token);
    for mut process in launch(app, None, &[], token.as_deref())? {
        std::thread::spawn(move || process.wait());
    }
    Ok(())
}

#[derive(Clone, PartialEq)]
struct Editing {
    kind: String,
    profile: Option<OwnedObjectPath>,
    settings: Rc<Settings>,
}

#[derive(PartialEq)]
struct Vpns {
    nm: Live<Nm>,
}

impl Component for Vpns {
    fn render(&self) -> impl IntoElement {
        let live = self.nm;
        use_hook(move || live.start(nm::watch));
        let now = use_polled(TICK, SystemTime::now, SystemTime::now);
        let plugins = use_hook(vpn::plugins);
        let apps = use_hook(|| {
            let apps = nm::OTHER_APPS.iter().filter_map(|(.., app)| entry((*app)?));
            Rc::new(apps.collect::<Vec<_>>())
        });
        let mut removing = use_state(|| None::<(String, OwnedObjectPath)>);
        let mut confirming = use_state(|| false);
        let mut editing = use_state(|| None::<Editing>);
        let mut editing_open = use_state(|| false);
        let mut detailed = use_state(|| None::<service_details::Service>);
        let mut detailed_open = use_state(|| false);
        let mut importing = use_state(|| false);
        let mut about = use_state(|| false);
        let mut failed = use_state(|| None::<(String, String)>);
        let mut failing = use_state(|| false);
        let mut fail = move |title: String, detail: String| {
            failed.set(Some((title, detail)));
            failing.set(true);
        };
        let feed = live.feed.read().clone();
        let nm = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("network-unavailable")).into_element(),
            Feed::Ready(nm) => nm,
        };
        let row = |vpn: &Vpn| {
            let (dot, text) = status(vpn.link);
            let text = match vpn.since {
                Some(since) => format!("{text} · {}", vpn::elapsed(since, *now.read())),
                None => format!("{text} · {}", kind_name(&vpn.kind)),
            };
            let mut items = Vec::new();
            if vpn.kind == WIREGUARD || kind_of(&vpn.kind).is_some() {
                items.push(MenuItem::action("edit", tr!("edit-vpn")));
            }
            items.push(MenuItem::action("details", tr!("details")));
            items.push(MenuItem::Separator);
            items.push(MenuItem::action("remove", tr!("remove-vpn")));
            let toggled = vpn.clone();
            let switch = LiveSwitch {
                size: ControlSize::Mini,
                label: vpn.name.clone().into(),
                on: vpn.link != Link::Disconnected,
                toggle: Callback::new(move |(on, mut shown): (bool, State<bool>)| {
                    let vpn = toggled.clone();
                    let name = vpn.name.clone();
                    run(
                        move |bus| match (on, &vpn.active) {
                            (true, _) => nm::connect(bus, &vpn.profile),
                            (false, Some(active)) => {
                                nm::deactivate(bus, active).map(|()| Joined::Connected)
                            }
                            (false, None) => Ok(Joined::Connected),
                        },
                        move |result| {
                            let detail = match result {
                                Ok(Joined::Connected) => return,
                                Ok(_) => tr!("vpn-failed-detail").to_owned(),
                                Err(error) => reason(&error),
                            };
                            shown.set_if_modified(!on);
                            fail(tr!("vpn-failed", name = name).to_owned(), detail);
                        },
                    )
                }),
            };
            let vpn = vpn.clone();
            let menu = more(items).on_activate(move |id: String| match id.as_str() {
                "edit" => {
                    let (kind, profile) = (vpn.kind.clone(), vpn.profile.clone());
                    let name = vpn.name.clone();
                    let read = profile.clone();
                    run(
                        move |bus| services::nm_profile::read(bus, &read),
                        move |settings| match settings {
                            Ok(settings) => {
                                editing.set(Some(Editing {
                                    kind,
                                    profile: Some(profile),
                                    settings: Rc::new(settings),
                                }));
                                editing_open.set(true);
                            }
                            Err(error) => fail(name, reason(&error)),
                        },
                    );
                }
                "details" => {
                    detailed.set(Some(service_details::Service {
                        title: vpn.name.clone(),
                        renamed: false,
                        kind: service_details::Kind::Vpn,
                        profile: Some(vpn.profile.clone()),
                        device: None,
                        link: vpn.link,
                        now: vpn.details.clone(),
                    }));
                    detailed_open.set(true);
                }
                _ => {
                    removing.set(Some((vpn.name.clone(), vpn.profile.clone())));
                    confirming.set(true);
                }
            });
            (text, dot, switch, menu)
        };
        let mut list = Section::new();
        if nm.vpns.is_empty() {
            list = list.child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::Center)
                    .child(
                        Text::new(tr!("no-vpns"))
                            .foreground_style(ShapeStyle::System(SystemColor::Gray)),
                    ),
            );
        }
        for vpn in &nm.vpns {
            if vpn.of_another_app {
                let (dot, text) = status(vpn.link);
                let row = Row::new(vpn.name.clone())
                    .detail(format!("{text} · {}", tr!("vpn-of-another-app")))
                    .status(dot);
                let app = apps.iter().find(|app| vpn.app == Some(app_id(&app.id)));
                list = list.row(match app.cloned() {
                    Some(app) => row.control(Button::new(tr!("open")).on_press(move |_| {
                        let (name, app) = (app.name.clone(), app.clone());
                        let token = bk::portal::activation_token(app_id(&app.id));
                        run_in_background(
                            move || open(&app, token),
                            move |result| {
                                if let Err(error) = result {
                                    fail(name, error.to_string());
                                }
                            },
                        );
                    })),
                    None => row,
                });
                continue;
            }
            let (text, dot, switch, menu) = row(vpn);
            list = list.row(
                Row::new(vpn.name.clone()).detail(text).status(dot).control(
                    HStack::new()
                        .spacing(SPACE_2)
                        .cross_align(Alignment::Center)
                        .child(switch)
                        .child(menu),
                ),
            );
        }
        let mut items = vec![MenuItem::action(WIREGUARD, "WireGuard…")];
        for kind in &KINDS {
            let service = format!("{SERVICE_PREFIX}{}", kind.id);
            if plugins.iter().any(|plugin| plugin.service == service) {
                items.push(MenuItem::action(service, format!("{}…", kind.name)));
            }
        }
        if items.len() == 1 {
            list = list.footer(tr!("vpn-plugins-footer"));
        }
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(IMPORT, tr!("import-vpn")));
        let add = action_menu(tr!("add-vpn"), Symbol::Plus, items).on_activate(
            move |id: String| match id.as_str() {
                IMPORT => importing.set(true),
                _ => {
                    editing.set(Some(Editing {
                        kind: id,
                        profile: None,
                        settings: Rc::default(),
                    }));
                    editing_open.set(true);
                }
            },
        );
        let form = VStack::new()
            .spacing(SPACE_4)
            .child(embedded(Form::new()).section(list))
            .child(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(Button::new(tr!("about-vpn")).on_press(move |_| about.set(true)))
                    .child(Spacer::new())
                    .child(add),
            );
        rect()
            .width(Size::fill())
            .child(form)
            .file_importer(
                importing,
                ["conf", "ovpn"].map(ContentType::extension).to_vec(),
                false,
                move |files: Vec<PathBuf>| {
                    for file in files {
                        let name = file.file_name().unwrap_or_default().to_string_lossy();
                        let title = tr!("import-failed", file = name.into_owned()).to_owned();
                        run_in_background(
                            move || vpn::import(&file),
                            move |imported| {
                                if let Err(error) = imported {
                                    fail(title, error.to_string());
                                }
                            },
                        );
                    }
                },
            )
            .sheet(editing_open, move || {
                let Some(editing) = editing.peek().clone() else {
                    return rect().into_element();
                };
                let target = Target {
                    profile: editing.profile,
                    settings: editing.settings,
                };
                match editing.kind.as_str() {
                    WIREGUARD => WireguardForm {
                        target,
                        open: editing_open,
                    }
                    .into_element(),
                    _ => PluginForm {
                        service: editing.kind,
                        target,
                        open: editing_open,
                    }
                    .into_element(),
                }
            })
            .sheet(detailed_open, move || match detailed.peek().clone() {
                Some(service) => ServiceSheet {
                    service,
                    open: detailed_open,
                    leading: None,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .sheet(about, move || {
                let paragraphs = [tr!("about-vpn-1"), tr!("about-vpn-2"), tr!("about-vpn-3")];
                VStack::new()
                    .spacing(SPACE_3)
                    .child(Text::new(tr!("about-vpn-title")).font(HEADLINE))
                    .child(
                        VStack::new()
                            .spacing(SPACE_3)
                            .width(Size::fill())
                            .cross_align(Alignment::Start)
                            .children(paragraphs.map(|text| Text::new(text).into_element())),
                    )
                    .child(done_row(about))
                    .into_element()
            })
            .alert(failing, move || {
                let (title, detail) = failed.peek().clone().unwrap_or_default();
                Alert::new(title, detail).single_button()
            })
            .alert(confirming, move || {
                let name = removing.peek().as_ref().map(|(name, _)| name.clone());
                Alert::new(
                    tr!("remove-vpn-question", name = name.unwrap_or_default()),
                    tr!("remove-vpn-detail"),
                )
                .confirm(tr!("remove"), move |_| {
                    if let Some((_, profile)) = removing.peek().clone() {
                        run_authorized(move |bus| nm::forget(bus, &profile), report("VPN remove"));
                    }
                })
                .destructive()
            })
            .into_element()
    }
}
