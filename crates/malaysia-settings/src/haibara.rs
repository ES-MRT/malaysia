use std::io;
use std::path::PathBuf;
use std::time::Duration;

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use cursetools::poll::use_polled;
use malaysia_config::{Haibara, domain_path};

use crate::controls::{
    BLUE, GRAY, StoredSwitch, done_sheet, embedded, keep, saved, symbol, trailing, use_synced,
};
use crate::localize::tr;

const DOMAIN: &str = "haibara";
const SERVICE: &str = "org.malaysia.Haibara1";
const SERVICE_PATH: &str = "/org/malaysia/Haibara1";
const LOOK_AGAIN: Duration = Duration::from_secs(2);

pub fn pane() -> Pane {
    let settings = use_watched(|| vec![domain_path(DOMAIN)], Haibara::load);
    let settings = settings.read().clone();
    let results = [
        ("actions", tr!("haibara-actions"), settings.actions),
        ("apps", tr!("haibara-apps"), settings.apps),
        ("files", tr!("haibara-files"), settings.files),
        ("calculator", tr!("haibara-calculator"), settings.calculator),
        ("folders", tr!("haibara-folders"), settings.folders),
        (
            "system-settings",
            tr!("system-settings"),
            settings.system_settings,
        ),
    ];
    let form =
        Form::new()
            .section(
                Section::new().row(
                    Row::new(tr!("haibara"))
                        .symbol(Symbol::MagnifyingGlass, BLUE)
                        .detail(tr!("haibara-description")),
                ),
            )
            .section(Section::new().row(Row::new(tr!("haibara-history")).control(ClearHistory)))
            .section(results.into_iter().fold(
                Section::new().row(
                    Row::new(tr!("haibara-results")).detail(tr!("haibara-results-description")),
                ),
                |section, (key, label, on)| {
                    section.row(Row::new(label).control(StoredSwitch {
                        domain: DOMAIN,
                        key,
                        label,
                        on,
                    }))
                },
            ))
            .section(Section::new().header(Indexing {
                on: !settings.paused,
            }))
            .section(Section::new().header(SearchPrivacy {
                excluded: settings.excluded,
            }));
    Pane::new(
        "haibara",
        tr!("haibara"),
        Symbol::MagnifyingGlass,
        GRAY,
        form,
    )
    .topic(tr!("haibara-indexing"))
    .topic(tr!("search-privacy"))
}

fn clear_history() -> io::Result<()> {
    let Some(history) = Haibara::history_path() else {
        return Ok(());
    };
    match std::fs::remove_file(history) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[derive(PartialEq)]
struct ClearHistory;

impl Component for ClearHistory {
    fn render(&self) -> impl IntoElement {
        let mut confirming = use_state(|| false);
        rect()
            .child(
                Button::new(tr!("clear-haibara-history")).on_press(move |_| confirming.set(true)),
            )
            .alert(confirming, || {
                Alert::new(
                    tr!("clear-haibara-history-question"),
                    tr!("clear-haibara-history-detail"),
                )
                .confirm(tr!("clear-haibara-history-confirm"), |_| {
                    let _ = saved("the search history", clear_history());
                })
                .destructive()
            })
    }
}

#[derive(Clone, PartialEq)]
struct Index {
    state: String,
    items: u64,
}

fn index(bus: &zbus::blocking::Connection) -> zbus::Result<Index> {
    let service = zbus::blocking::proxy::Builder::<zbus::blocking::Proxy>::new(bus)
        .destination(SERVICE)?
        .path(SERVICE_PATH)?
        .interface(SERVICE)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()?;
    Ok(Index {
        state: service.get_property("State")?,
        items: service.get_property("Indexed")?,
    })
}

#[derive(PartialEq)]
struct Indexing {
    on: bool,
}

impl Component for Indexing {
    fn render(&self) -> impl IntoElement {
        let mut bus = None;
        let index = use_polled(
            LOOK_AGAIN,
            || None,
            move || {
                if bus.is_none() {
                    bus = zbus::blocking::Connection::session().ok();
                }
                index(bus.as_ref()?).ok()
            },
        );
        let on = use_synced(self.on, |on| keep(DOMAIN, "paused", !on));
        let detail = match &*index.read() {
            None => tr!("haibara-index-unavailable").to_owned(),
            Some(index) => match index.state.as_str() {
                "crawling" => tr!("haibara-index-working", count = index.items),
                "paused" => tr!("haibara-index-paused", count = index.items),
                _ => tr!("haibara-index-ready", count = index.items),
            },
        };
        embedded(
            Form::new().section(
                Section::new().row(
                    Row::new(tr!("haibara-indexing"))
                        .detail(detail)
                        .control(Switch::new(tr!("haibara-indexing"), on).size(ControlSize::Mini)),
                ),
            ),
        )
    }
}

#[derive(PartialEq)]
struct SearchPrivacy {
    excluded: Vec<PathBuf>,
}

impl Component for SearchPrivacy {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        rect()
            .width(Size::fill())
            .child(
                HStack::new()
                    .child(Spacer::new())
                    .child(Button::new(tr!("search-privacy")).on_press(move |_| open.set(true))),
            )
            .sheet(open, move || PrivacySheet { open }.into_element())
    }
}

fn exclude(folders: &[PathBuf]) {
    let folders: Vec<&str> = folders
        .iter()
        .filter_map(|folder| folder.to_str())
        .collect();
    let _ = keep(DOMAIN, "excluded", folders);
}

#[derive(PartialEq)]
struct PrivacySheet {
    open: State<bool>,
}

impl Component for PrivacySheet {
    fn render(&self) -> impl IntoElement {
        let excluded = use_watched(|| vec![domain_path(DOMAIN)], || Haibara::load().excluded);
        let excluded = excluded.read().clone();
        let mut choosing = use_state(|| false);
        let section = Section::new()
            .row(Row::new(tr!("search-privacy-title")).detail(tr!("search-privacy-description")));
        let section = excluded.iter().fold(section, |section, folder| {
            let left: Vec<PathBuf> = excluded
                .iter()
                .filter(|kept| *kept != folder)
                .cloned()
                .collect();
            let name = folder.file_name().unwrap_or(folder.as_os_str());
            section.row(
                Row::new(name.to_string_lossy().into_owned())
                    .icon(symbol(Symbol::Folder))
                    .detail(folder.display().to_string())
                    .control(
                        IconButton::new(Symbol::Minus, tr!("remove"))
                            .on_press(move |_| exclude(&left)),
                    ),
            )
        });
        let section = section.row(Row::new("").control(trailing(vec![
            Button::system_image(tr!("collection-add-folder"), Symbol::Folder)
                .on_press(move |_| choosing.set(true))
                .into_element(),
        ])));
        rect()
            .child(done_sheet(Form::new().section(section), self.open))
            .file_importer(
                choosing,
                vec![ContentType::Folder],
                true,
                move |chosen: Vec<PathBuf>| {
                    let mut folders = excluded.clone();
                    for folder in chosen {
                        if !folders.contains(&folder) {
                            folders.push(folder);
                        }
                    }
                    exclude(&folders);
                },
            )
    }
}
