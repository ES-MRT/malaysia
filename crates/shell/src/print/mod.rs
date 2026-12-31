mod controls;
pub mod document;
mod form;
mod job;
pub mod portal;
mod presets;
mod preview;

use std::path::{Path, PathBuf};
use std::time::Duration;

use bk::app::Shortcut;
use bk::buttons::ComboButton;
use bk::menu::MenuItem;
use bk::platform::{PanelBehavior, WindowControls};
use bk::prelude::*;
use bk::styles::ButtonStyle;
use bk::theme::color;
use bk::titlebar::use_window_drag;
use bk::views::feedback::Alert;
use config::{PrintSettings, Printing};
use design::{
    PRINT_BAR_PADDING_X, PRINT_BAR_PADDING_Y, PRINT_FORM_MARGIN, PRINT_HEIGHT, PRINT_PINNED_HEIGHT,
    PRINT_SIDEBAR_INSET, PRINT_SIDEBAR_RADIUS, PRINT_SIDEBAR_WIDTH, PRINT_WIDTH,
};
use services::bus::{Feed, run_in_background};
use services::cups;
use services::ipp::Attributes;
use services::poll::use_polled;
use torin::prelude::{Content, Gaps};

use crate::localize::tr;
use controls::Choice;
use document::{Document, use_document};
use form::{Parts, use_groups};
use job::{Pages, Print, options, paper_like, paper_points, sheet};
use presets::{Preset, PresetSheets};
use preview::Preview;

pub use document::{PAGE_SIZES, page_sizes};

const APP_ID: &str = "org.malaysia.Print";
const LOOK_AGAIN: Duration = Duration::from_secs(3);
const DONE: i32 = 0;
const CANCELLED: i32 = 1;
const SAVE: &str = "save";
const OPEN: &str = "open";
const MAIL: &str = "mail";
const PANEL: PanelBehavior = PanelBehavior {
    hides_on_deactivate: false,
    floating: false,
    key_only_if_needed: false,
    utility_bar: false,
    toolbar: false,
};

#[derive(Clone, PartialEq)]
struct Request {
    file: PathBuf,
    title: String,
}

pub fn run(file: &str, title: &str) -> Result<(), RunError> {
    std::thread::spawn(|| {
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(CANCELLED);
    });
    let request = Request {
        file: file.into(),
        title: title.to_owned(),
    };
    let size = (PRINT_WIDTH, PRINT_HEIGHT);
    Application::new(APP_ID)
        .name(tr!("print"))
        .window(tr!("print"), move || Dialog {
            request: request.clone(),
        })
        .options(move |window| {
            window
                .window_style(WindowStyle::Plain)
                .size(size)
                .min_size(Some(size))
                .panel(PANEL)
        })
        .run()?;
    std::process::exit(CANCELLED);
}

fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|letter| match letter {
            '/' | '\0' => '-',
            letter => letter,
        })
        .collect();
    let name = name.trim_start_matches('.').trim();
    match (name.is_empty(), name.to_lowercase().ends_with(".pdf")) {
        (true, _) => format!("{}.pdf", tr!("print-untitled")),
        (_, true) => name.to_owned(),
        _ => format!("{name}.pdf"),
    }
}

fn save_as_pdf(file: PathBuf, title: String, mut failed: State<Option<String>>) {
    spawn(async move {
        let dialog = FileDialog::save(file_name(&title)).title(tr!("print-save-pdf"));
        let chosen = dialog.present(&WindowControls::get()).await;
        let Some(target) = chosen.into_iter().next() else {
            return;
        };
        run_in_background(
            move || std::fs::copy(file, target),
            move |copied| match copied {
                Ok(_) => std::process::exit(DONE),
                Err(error) => failed.set(Some(error.to_string())),
            },
        );
    });
}

fn hand_over(file: &Path, title: &str) -> std::io::Result<PathBuf> {
    let folder = portal::folder().ok_or(std::io::ErrorKind::NotFound)?;
    let folder = folder.join(format!("sent-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let copy = folder.join(file_name(title));
    std::fs::copy(file, &copy)?;
    Ok(copy)
}

fn send_to(file: PathBuf, title: String, id: String, mut failed: State<Option<String>>) {
    match id.as_str() {
        SAVE => save_as_pdf(file, title, failed),
        id => match hand_over(&file, &title) {
            Ok(copy) => {
                let mail = id == MAIL;
                spawn(async move {
                    match mail {
                        true => bk::portal::compose_email(vec![copy]).await,
                        false => bk::portal::open_file(copy, false).await,
                    }
                    std::process::exit(DONE);
                });
            }
            Err(error) => failed.set(Some(error.to_string())),
        },
    }
}

#[derive(PartialEq)]
struct Dialog {
    request: Request,
}

fn use_offered(queue: Option<String>) -> State<Attributes> {
    let mut offered = use_state(Attributes::default);
    let mut asked = use_state(|| None::<String>);
    if *asked.peek() != queue {
        asked.set(queue.clone());
        if let Some(queue) = queue {
            let wanted = queue.clone();
            run_in_background(
                move || cups::offered(&queue).unwrap_or_default(),
                move |told| {
                    if asked.peek().as_ref() == Some(&wanted) {
                        offered.set(told);
                    }
                },
            );
        }
    }
    offered
}

impl Component for Dialog {
    fn render(&self) -> impl IntoElement {
        let Request { file, title } = self.request.clone();
        let (document, pictures, ask) = use_document(file.clone());
        let kept = use_hook(Printing::load);
        let printers = use_polled(
            LOOK_AGAIN,
            || Feed::Loading,
            || match cups::printers() {
                Ok(installed) => {
                    let default = cups::default_printer(&installed);
                    Feed::Ready((installed, default))
                }
                Err(_) => Feed::Missing,
            },
        );
        let mut picked = use_state(|| None::<String>);
        let settings = use_state(PrintSettings::default);
        let preset = use_state(|| Preset::Default);
        let pages = use_state(|| Pages::All);
        let turned = use_state(|| false);
        let groups = use_groups();
        let mut failed = use_state(|| None::<String>);
        let mut sending = use_state(|| false);
        let alerting = use_state(|| false);
        use_side_effect(move || {
            if failed.read().is_some() {
                let mut alerting = alerting;
                alerting.set(true);
            }
        });

        let (installed, default) = match &*printers.read() {
            Feed::Ready((installed, default)) => (installed.clone(), default.clone()),
            _ => Default::default(),
        };
        let wanted = [picked.read().clone(), default, Some(kept.last_printer)];
        let printer = wanted
            .iter()
            .flatten()
            .find_map(|queue| installed.iter().find(|printer| printer.queue == *queue))
            .or(installed.first())
            .cloned();
        let queue = printer.as_ref().map(|printer| printer.queue.clone());
        let offered = use_offered(queue.clone()).read().clone();
        let chosen = settings.read().clone();
        let sizes = document
            .read()
            .as_ref()
            .map(|document| document.sizes.clone())
            .unwrap_or_default();
        let papers = offered.texts("media-supported");
        let pdf = document.read().as_ref().is_some_and(|read| read.pdf);
        let paper = Some(&chosen.paper)
            .filter(|paper| papers.contains(paper))
            .or_else(|| paper_like(*sizes.first().filter(|_| pdf)?, &papers))
            .cloned()
            .or_else(|| cups::default_paper(queue.as_deref()?))
            .or_else(|| offered.text("media-default").map(str::to_owned))
            .unwrap_or_default();
        let count = sizes.len();
        let lying = sizes.first().is_some_and(|(width, height)| width > height);

        let names: Vec<String> = match installed.is_empty() {
            true => vec![tr!("print-no-printer").to_owned()],
            false => installed
                .iter()
                .map(|printer| printer.name.clone())
                .collect(),
        };
        let queues: Vec<String> = installed
            .iter()
            .map(|printer| printer.queue.clone())
            .collect();
        let at = queues.iter().position(|each| Some(each) == queue.as_ref());
        let printer_row = Row::new(tr!("print-printer")).control(Choice {
            label: tr!("print-printer"),
            icon: Some(Symbol::Printer),
            names,
            actions: vec![tr!("print-printers-settings")],
            chosen: at.unwrap_or(0),
            choose: Callback::new(move |index: usize| match queues.get(index) {
                Some(queue) => picked.set(Some(queue.clone())),
                None if index > 0 => crate::menubar::settings_pane("printers"),
                None => {}
            }),
        });
        let saving = use_state(|| false);
        let editing = use_state(|| false);
        let presets_row = presets::row(preset, settings, saving, editing);
        let parts = Parts {
            settings,
            pages,
            turned,
            count: (pdf && count > 0).then_some(count),
            lying,
            paper: &paper,
            offered: &offered,
            printer: printer.as_ref(),
            groups,
        };
        let options_form = parts
            .groups()
            .into_iter()
            .fold(Form::new().section(parts.main()), Form::section);
        let margins = |form: Form, top: f32, bottom: f32| {
            form.style(move |style| FormStyle {
                padding: [top, PRINT_FORM_MARGIN, bottom, PRINT_FORM_MARGIN],
                ..style
            })
        };
        let pinned = Form::new().section(Section::new().row(printer_row).row(presets_row));

        let chosen_pages = pages.read().chosen(count);
        let ready = queue.is_some()
            && !paper.is_empty()
            && !*sending.read()
            && (!pdf || !chosen_pages.is_empty());
        let sheet_now = {
            let first: Vec<_> = sizes.first().copied().into_iter().collect();
            sheet(
                paper_points(&paper).unwrap_or_default(),
                &first,
                *turned.read(),
                &PrintSettings::default(),
            )
        };
        let landscape = sheet_now.width > sheet_now.height;
        let print = {
            let (file, title, paper) = (file.clone(), title.clone(), paper.clone());
            let (offered, chosen) = (offered.clone(), chosen.clone());
            let is_all = !pdf || *pages.read() == Pages::All;
            let is_turned = *turned.read();
            move |_| {
                let Some(queue) = queue.clone() else {
                    return;
                };
                sending.set(true);
                let asked = options(
                    &Print {
                        settings: &chosen,
                        paper: &paper,
                        pages: (!is_all).then_some(chosen_pages.as_slice()),
                        landscape: is_turned.then_some(landscape),
                    },
                    &offered,
                );
                let (file, title, settings) = (file.clone(), title.clone(), chosen.clone());
                run_in_background(
                    move || {
                        cups::print(&queue, &title, &file, asked)?;
                        if let Err(error) = Printing::store_last(&queue, &settings) {
                            eprintln!("the last used print settings were not kept: {error}");
                        }
                        Ok::<_, std::io::Error>(())
                    },
                    move |sent| match sent {
                        Ok(()) => std::process::exit(DONE),
                        Err(error) => {
                            sending.set(false);
                            failed.set(Some(error.to_string()));
                        }
                    },
                );
            }
        };

        let sidebar = document.read().clone().map(|document: Document| Preview {
            document,
            pictures,
            ask,
            paper: paper_points(&paper).unwrap_or(ANY_PAPER),
            turned: *turned.read(),
            gray: !chosen.color || !offers_color(&offered),
            settings: chosen.clone(),
            pages,
        });
        let palette = Palette::current();
        let pdf_menu = pdf.then(|| {
            let (file, title) = (file.clone(), title.clone());
            let (saved, named) = (file.clone(), title.clone());
            ComboButton::new(
                tr!("print-pdf"),
                vec![
                    MenuItem::action(OPEN, tr!("print-open-pdf")),
                    MenuItem::Separator,
                    MenuItem::action(SAVE, tr!("print-save-pdf")),
                    MenuItem::action(MAIL, tr!("print-mail-pdf")),
                ],
            )
            .on_press(move |_| save_as_pdf(saved.clone(), named.clone(), failed))
            .on_activate(move |id: String| send_to(file.clone(), title.clone(), id, failed))
        });
        let bar = HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(SPACE_2)
            .padding(Gaps::new(
                PRINT_BAR_PADDING_Y,
                PRINT_BAR_PADDING_X,
                PRINT_BAR_PADDING_Y,
                PRINT_BAR_PADDING_X,
            ))
            .maybe_child(pdf_menu)
            .child(rect().width(Size::flex(1.0)))
            .child(
                Button::new(tr!("print-cancel"))
                    .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                    .on_press(|_| std::process::exit(CANCELLED)),
            )
            .child(
                Button::new(tr!("print"))
                    .style(ButtonStyle::bordered_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .disabled(!ready)
                    .on_press(print),
            );
        rect()
            .expanded()
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .background(color(palette.window_background))
            .on_mouse_down(use_window_drag(true))
            .child(
                rect()
                    .height(Size::fill())
                    .padding(PRINT_SIDEBAR_INSET)
                    .child(
                        rect()
                            .width(Size::px(PRINT_SIDEBAR_WIDTH))
                            .height(Size::fill())
                            .corner_radius(PRINT_SIDEBAR_RADIUS)
                            .overflow(Overflow::Clip)
                            .background(color(palette.sunken_background))
                            .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                            .maybe_child(sidebar),
                    ),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::flex())
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .content(Content::flex())
                            .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                            .child(
                                rect()
                                    .width(Size::fill())
                                    .height(Size::px(PRINT_PINNED_HEIGHT))
                                    .child(margins(pinned, PRINT_FORM_MARGIN, SPACE_2)),
                            )
                            .child(Divider::new())
                            .child(rect().width(Size::fill()).height(Size::flex(1.0)).child(
                                ScrollView::new().child(margins(
                                    options_form,
                                    SPACE_2,
                                    PRINT_FORM_MARGIN,
                                )),
                            )),
                    )
                    .child(bar),
            )
            .child(PresetSheets {
                preset,
                settings,
                saving,
                editing,
            })
            .alert(alerting, move || {
                let reason = failed.read().clone().unwrap_or_default();
                Alert::new(tr!("print-failed"), reason).single_button()
            })
    }
}

const ANY_PAPER: (f32, f32) = (595.0, 842.0);

fn offers_color(offered: &Attributes) -> bool {
    let modes = offered.texts("print-color-mode-supported");
    modes.is_empty() || modes.iter().any(|mode| mode == "color")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_becomes_a_pdf_name_that_stays_in_its_folder() {
        assert_eq!(file_name("Report"), "Report.pdf");
        assert_eq!(file_name("a.PDF"), "a.PDF");
        assert_eq!(file_name("../etc/x"), "-etc-x.pdf");
    }
}
