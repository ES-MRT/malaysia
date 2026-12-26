use std::path::PathBuf;

use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use ctappearance::xdg;
use services::bus::run_while_shown;
use services::gpu::Card;
use services::gpu::logs::{self, Period, Request};
use services::groups::refused;

use crate::controls::{embedded, secondary, use_synced};
use crate::localize::tr;
use crate::password::sheet_footer;

#[derive(PartialEq)]
pub struct ExportLogs {
    pub cards: Vec<Card>,
}

impl Component for ExportLogs {
    fn render(&self) -> impl IntoElement {
        let mut open = use_state(|| false);
        let cards = self.cards.clone();
        HStack::new()
            .width(Size::fill())
            .child(Spacer::new())
            .child(Button::new(tr!("graphics-export-ellipsis")).on_press(move |_| open.set(true)))
            .sheet(open, move || {
                ExportSheet {
                    cards: cards.clone(),
                    open,
                }
                .into_element()
            })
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
    open: State<bool>,
}

impl Component for ExportSheet {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let cards = self.cards.clone();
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
            .row(toggle(
                tr!("graphics-include-malaysia"),
                tr!("graphics-include-malaysia-note"),
                malaysia,
            ));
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
                malaysia: *malaysia.peek(),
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
