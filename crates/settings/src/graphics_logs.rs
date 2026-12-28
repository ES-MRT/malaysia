use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bk::app::use_watched;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{Logs, domain_path, store};
use ctappearance::xdg;
use people::sheet_footer;
use services::bus::run_while_shown;
use services::gpu::Card;
use services::gpu::logs::{self, Period, Request};
use services::groups::refused;

use crate::controls::{embedded, secondary, use_synced};
use crate::general::started_label;
use crate::localize::tr;

#[derive(PartialEq)]
pub struct LogsSection {
    pub cards: Vec<Card>,
}

impl Component for LogsSection {
    fn render(&self) -> impl IntoElement {
        let stored = use_watched(|| vec![domain_path(Logs::DOMAIN)], Logs::load);
        let Logs { keep, since } = *stored.read();
        let mut open = use_state(|| false);
        let cards = self.cards.clone();
        let kept = use_synced(keep, |keep| {
            if keep {
                let since = SystemTime::now().duration_since(UNIX_EPOCH);
                let since = since.map_or(0, |since| since.as_secs().cast_signed());
                store(Logs::DOMAIN, "since", since)?;
            }
            store(Logs::DOMAIN, "keep", keep)
        });
        let (keep_note, export_note) = match keep {
            true => (tr!("logs-keep-on"), tr!("logs-export-on")),
            false => (tr!("logs-keep-off"), tr!("logs-export-off")),
        };
        let export = HStack::new()
            .child(Button::new(tr!("logs-export-ellipsis")).on_press(move |_| open.set(true)))
            .sheet(open, move || {
                ExportSheet {
                    cards: cards.clone(),
                    keeps_logs: keep,
                    open,
                }
                .into_element()
            });
        let section = Section::titled(tr!("logs")).row(
            Row::new(tr!("logs-keep"))
                .detail(keep_note)
                .control(Switch::new(tr!("logs-keep"), kept).size(ControlSize::Mini)),
        );
        let section = match keep && since > 0 {
            true => section.row(Row::value(tr!("logs-since"), started_label(since))),
            false => section,
        };
        embedded(
            Form::new().section(
                section
                    .row(
                        Row::new(tr!("graphics-export"))
                            .detail(export_note)
                            .control(export),
                    )
                    .footer(tr!("logs-note")),
            ),
        )
    }
}

fn own_folders() -> Vec<(String, PathBuf)> {
    let folders = xdg::user_dirs();
    [
        ("DOWNLOAD", tr!("downloads")),
        ("DESKTOP", tr!("graphics-desktop")),
    ]
    .into_iter()
    .filter_map(|(key, title)| {
        let (_, path) = folders.iter().find(|(name, _)| name == key)?;
        path.is_dir().then(|| (title.to_owned(), path.clone()))
    })
    .collect()
}

#[derive(PartialEq)]
struct ExportSheet {
    cards: Vec<Card>,
    keeps_logs: bool,
    open: State<bool>,
}

impl Component for ExportSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let cards = self.cards.clone();
        let keeps_logs = self.keeps_logs;
        let period = use_state(|| 0usize);
        let (kernel, malaysia, dump) =
            (use_state(|| true), use_state(|| true), use_state(|| false));
        let mut folders = use_state(own_folders);
        let mut folder = use_state(|| 0usize);
        let mut choosing = use_state(|| false);
        let mut available = use_state(|| None::<logs::Available>);
        let mut busy = use_state(|| false);
        let mut failed = use_state(|| None::<String>);
        use_hook(|| {
            let cards = cards.clone();
            run_while_shown(
                move || logs::available(&cards),
                move |found| available.set(Some(found)),
            );
        });
        let listed = folders.read().clone();
        let count = listed.len();
        let place = use_synced(*folder.read(), move |index| {
            let (mut folder, mut choosing) = (folder, choosing);
            if index < count {
                folder.set(index);
                return Ok(());
            }
            choosing.set(true);
            Err(std::io::ErrorKind::NotFound.into())
        });
        let periods = Period::ALL.iter().fold(
            PopUpButton::new(tr!("graphics-period"), period),
            |popup, period| {
                popup.item(match period {
                    Period::Start => tr!("graphics-period-start"),
                    Period::Hour => tr!("graphics-period-hour"),
                    Period::Day => tr!("graphics-period-day"),
                })
            },
        );
        let places = listed.iter().fold(
            PopUpButton::new(tr!("graphics-save-in"), place),
            |popup, (title, _)| popup.item(title.clone()),
        );
        let found = *available.read();
        let reads_kernel = found.is_none_or(|found| found.kernel);
        let has_dump = found.is_some_and(|found| found.crash_dump);
        let toggle = |title: &'static str, note: &'static str, on: State<bool>| {
            Row::new(title)
                .detail(note)
                .control(Switch::new(title, on).size(ControlSize::Mini))
        };
        let include = Section::titled(tr!("graphics-include"))
            .row(
                Row::new(tr!("graphics-include-card"))
                    .detail(tr!("graphics-include-card-note"))
                    .control(secondary(tr!("graphics-always"))),
            )
            .row(match reads_kernel {
                true => toggle(
                    tr!("graphics-include-kernel"),
                    tr!("graphics-include-kernel-note"),
                    kernel,
                ),
                false => Row::new(tr!("graphics-include-kernel"))
                    .detail(tr!("graphics-include-kernel-denied"))
                    .control(secondary(tr!("graphics-unavailable"))),
            })
            .row(match keeps_logs {
                true => toggle(
                    tr!("graphics-include-malaysia"),
                    tr!("graphics-include-malaysia-note"),
                    malaysia,
                ),
                false => Row::new(tr!("graphics-include-malaysia"))
                    .detail(tr!("graphics-include-malaysia-off"))
                    .control(secondary(tr!("logs-off"))),
            });
        let include = match has_dump {
            true => include.row(toggle(
                tr!("graphics-include-dump"),
                tr!("graphics-include-dump-note"),
                dump,
            )),
            false => include,
        };
        let form = embedded(
            Form::new()
                .section(
                    Section::new()
                        .row(Row::new(tr!("graphics-period")).control(periods))
                        .row(
                            Row::new(tr!("graphics-save-in"))
                                .control(places.item(tr!("graphics-other-folder"))),
                        ),
                )
                .section(include.footer(tr!("graphics-export-note"))),
        );
        let export = move |()| {
            let Some((_, wanted)) = folders.peek().get(*folder.peek()).cloned() else {
                return choosing.set(true);
            };
            let request = Request {
                folder: wanted.clone(),
                period: Period::ALL[*period.peek()],
                kernel: reads_kernel && *kernel.peek(),
                malaysia: keeps_logs && *malaysia.peek(),
                crash_dump: has_dump && *dump.peek(),
            };
            let cards = cards.clone();
            failed.set(None);
            busy.set(true);
            run_while_shown(
                move || logs::export(&cards, &request),
                move |exported| {
                    busy.set(false);
                    match exported {
                        Ok(_) => {
                            spawn_in_window(bk::portal::open_file(wanted, false));
                            open.set(false);
                        }
                        Err(error) if refused(&error) => {}
                        Err(error) => {
                            failed.set(Some(tr!(
                                "graphics-export-failed",
                                error = error.to_string()
                            )));
                        }
                    }
                },
            );
        };
        let working = *busy.read();
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("graphics-export")).font(HEADLINE))
            .child(form)
            .maybe_child(sheet_footer(working, failed.read().clone()))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |()| open.set(false),
                    tr!("graphics-export-button"),
                    export,
                )
                .disabled(working),
            )
            .file_importer(
                choosing,
                vec![ContentType::Folder],
                false,
                move |chosen: Vec<PathBuf>| {
                    let Some(path) = chosen.into_iter().next() else {
                        return;
                    };
                    let title = path.file_name().unwrap_or(path.as_os_str());
                    let title = title.to_string_lossy().into_owned();
                    folders.write().push((title, path));
                    folder.set(folders.peek().len() - 1);
                },
            )
    }
}
