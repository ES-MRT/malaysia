use std::io;
use std::rc::Rc;
use std::time::Duration;

use bk::app::{
    Action, CommandGroup, CommandGroupPlacement, Commands, Instance, Launch, Shortcut,
    use_menu_action, use_watched,
};
use bk::main_menu::{Menu, use_menu_checked, use_menu_enabled, use_menu_label};
use bk::menu::{CheckState, MenuItem};
use bk::platform::WindowControls;
use bk::prelude::*;
use bk::sidebar::{SidebarSection, is_emphasized};
use bk::views::feedback::Alert;
use bk::views::split::{SidebarLayout, TOGGLE_SIDEBAR};
use bk::views::table::Table;
use config::{JobRows, Printing, domain_path};
use design::{
    PRINT_CENTER_BAR_HEIGHT, PRINT_CENTER_DOT, PRINT_CENTER_HEIGHT, PRINT_CENTER_ICON,
    PRINT_CENTER_INFO_PICTURE, PRINT_CENTER_INFO_WIDTH, PRINT_CENTER_MIN_HEIGHT,
    PRINT_CENTER_MIN_WIDTH, PRINT_CENTER_PRINTER_HEIGHT, PRINT_CENTER_ROW_BUTTON,
    PRINT_CENTER_ROW_HEIGHT, PRINT_CENTER_SIDEBAR_WIDTH, PRINT_CENTER_WIDTH,
};
use services::bus::{Feed, run_in_background};
use services::cups::{self, Job, JobState, Jobs, Printer, PrinterState};
use services::poll::use_polled;
use services::printer_pictures::picture;
use torin::prelude::{Content, Gaps, Position};

use crate::localize::tr;
use crate::menubar::settings_pane;
use crate::printers::{info, job_state, printer_state};

const APP_ID: &str = "org.malaysia.PrintCenter";
pub const COMMAND: &str = "print-center";
const LOOK_AGAIN: Duration = Duration::from_secs(1);

const UNSEEN: Font = Font { size: 0, ..BODY };

const SHOW_PRINTER_ICONS: Action =
    Action::new("show-printer-icons", || tr!("print-show-printer-icons"));
const SHOW_EVERYONES_JOBS: Action =
    Action::new("show-everyones-jobs", || tr!("print-show-everyones-jobs"));
const PRINTER_INFO: Action = Action::new("printer-info", || tr!("print-printer-info"));
const PAUSE_PRINTER: Action = Action::new("pause-printer", || tr!("print-pause-printer"));
const MAKE_DEFAULT: Action = Action::new("make-default", || tr!("print-make-default"));
const PRINTERS_SETTINGS: Action =
    Action::new("printers-settings", || tr!("print-printers-settings"));
const PAUSE_JOB: Action = Action::new("pause-job", || tr!("print-pause-selected"));
const REMOVE_JOB: Action = Action::new("remove-job", || tr!("print-remove-selected"));

#[derive(Clone, Default, PartialEq)]
struct Queues {
    printers: Vec<Printer>,
    default: Option<String>,
    waiting: Vec<Job>,
    finished: Vec<Job>,
}

#[derive(Clone, Debug, PartialEq)]
enum Place {
    AllJobs,
    CompletedJobs,
    Printer(String),
}

pub fn run(queue: Option<String>) -> Result<(), RunError> {
    let instance = match bk::app::launch(APP_ID) {
        Ok(Launch::Forwarded) => return Ok(()),
        Ok(Launch::Primary(instance)) => Some(instance),
        Err(_) => None,
    };
    Application::new(APP_ID)
        .name(tr!("print-center"))
        .commands(commands())
        .window(tr!("print-center"), move || {
            center(instance.clone(), queue.clone())
        })
        .options(|window| {
            window
                .size((PRINT_CENTER_WIDTH, PRINT_CENTER_HEIGHT))
                .min_size(Some((PRINT_CENTER_MIN_WIDTH, PRINT_CENTER_MIN_HEIGHT)))
                .window_style(WindowStyle::HiddenTitleBar)
        })
        .run()
}

fn commands() -> Commands {
    let unchecked = CheckState::Checkbox(false);
    Commands::new()
        .group(CommandGroup::replacing(
            CommandGroupPlacement::NewItem,
            Vec::new(),
        ))
        .group(CommandGroup::replacing(
            CommandGroupPlacement::Toolbar,
            vec![
                TOGGLE_SIDEBAR.item(true),
                MenuItem::Separator,
                SHOW_PRINTER_ICONS.item_with(true, unchecked),
                SHOW_EVERYONES_JOBS.item_with(true, unchecked),
            ],
        ))
        .menu(Menu::new(
            tr!("print-printer"),
            vec![
                PRINTER_INFO.item(false),
                PAUSE_PRINTER.item(false),
                MAKE_DEFAULT.item(false),
                MenuItem::Separator,
                PRINTERS_SETTINGS.item(true),
            ],
        ))
        .menu(Menu::new(
            tr!("print-job"),
            vec![PAUSE_JOB.item(false), REMOVE_JOB.item(false)],
        ))
}

fn center(instance: Option<Instance>, queue: Option<String>) -> impl IntoElement {
    use_hook(|| instance.as_ref().map(Instance::listen));
    Center { queue }
}

fn read() -> io::Result<Queues> {
    let printers = cups::printers()?;
    Ok(Queues {
        default: cups::default_printer(&printers),
        printers,
        waiting: cups::jobs(None, Jobs::Waiting)?,
        finished: cups::jobs(None, Jobs::Finished)?,
    })
}

fn queue_in(url: OpenedUrl) -> Option<String> {
    let queue = match url {
        OpenedUrl::File(path) => path.file_name()?.to_str()?.to_owned(),
        OpenedUrl::Other(queue) => queue,
    };
    (queue != COMMAND).then_some(queue)
}

fn place_to_show(
    chosen: Option<Place>,
    asked: Option<&str>,
    printers: &[Printer],
    completed: bool,
) -> Place {
    let installed = |queue: &str| printers.iter().any(|printer| printer.queue == queue);
    match (asked.filter(|queue| installed(queue)), chosen, printers) {
        (Some(queue), ..) => Place::Printer(queue.to_owned()),
        (_, Some(Place::Printer(queue)), _) if installed(&queue) => Place::Printer(queue),
        (_, Some(Place::CompletedJobs), _) if completed => Place::CompletedJobs,
        (_, Some(Place::AllJobs), _) => Place::AllJobs,
        (_, _, [only]) => Place::Printer(only.queue.clone()),
        _ => Place::AllJobs,
    }
}

fn pauses(job: &Job) -> bool {
    matches!(job.state, JobState::Waiting | JobState::Held)
}

fn removes(job: &Job) -> bool {
    pauses(job) || matches!(job.state, JobState::Printing | JobState::Stopped)
}

fn keep(option: &str, shown: bool) {
    if let Err(error) = config::store(Printing::DOMAIN, option, shown) {
        eprintln!("{option} was not saved: {error}");
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Failure {
    reason: State<String>,
    shown: State<bool>,
}

impl Failure {
    fn watch(mut self, order: impl FnOnce() -> io::Result<()> + Send + 'static) {
        run_in_background(order, move |done| {
            if let Err(error) = done {
                self.reason.set(error.to_string());
                self.shown.set(true);
            }
        });
    }

    fn hold(self, jobs: Vec<i32>, held: bool) {
        let order = match held {
            true => cups::release,
            false => cups::hold,
        };
        self.watch(move || jobs.into_iter().try_for_each(order));
    }

    fn cancel(self, jobs: Vec<i32>) {
        self.watch(move || jobs.into_iter().try_for_each(cups::cancel));
    }
}

fn tool(
    symbol: Symbol,
    label: &'static str,
    enabled: bool,
    act: impl Fn() + 'static,
) -> ToolbarItem {
    let button = IconButton::new(symbol, label)
        .disabled(!enabled)
        .on_press(move |_| act());
    ToolbarItem::new(ToolbarItemPlacement::PrimaryAction, button).help(label)
}

fn row_button(symbol: Symbol, label: String, act: impl Fn() + 'static) -> IconButton {
    IconButton::new(symbol, label)
        .style(|style| IconButtonStyle {
            size: (PRINT_CENTER_ROW_BUTTON, PRINT_CENTER_ROW_BUTTON),
            ..style
        })
        .on_press(move |_| act())
}

fn line(content: String, font: Font) -> Text {
    Text::new(content)
        .font(font)
        .line_limit(1)
        .text_overflow(TextOverflow::Ellipsis)
}

fn secondary(content: String) -> Text {
    line(content, SUBHEADLINE).foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

fn job_row(job: &Job, rows: JobRows, printer: Option<&str>, failure: Failure) -> Element {
    let id = job.id;
    let held = job.state == JobState::Held;
    let sent = match printer {
        Some(printer) => tr!(
            "print-sent-to",
            user = job.user.clone(),
            printer = printer.to_owned(),
            size = job.kilobytes
        ),
        None => tr!(
            "print-sent-by",
            user = job.user.clone(),
            size = job.kilobytes
        ),
    };
    let facts = match rows {
        JobRows::Large => VStack::new()
            .width(Size::flex(1.0))
            .cross_align(Alignment::Start)
            .spacing(0.0)
            .child(line(job.name.clone(), HEADLINE))
            .child(secondary(job_state(job)))
            .child(secondary(sent))
            .into_element(),
        JobRows::Compact => line(job.name.clone(), BODY)
            .width(Size::flex(1.0))
            .into_element(),
    };
    let (symbol, label) = match held {
        true => (
            Symbol::PlayCircle,
            tr!("print-resume-job", name = job.name.clone()),
        ),
        false => (
            Symbol::PauseCircle,
            tr!("print-pause-job", name = job.name.clone()),
        ),
    };
    let pause =
        pauses(job).then(|| row_button(symbol, label, move || failure.hold(vec![id], held)));
    let remove = removes(job).then(|| {
        row_button(
            Symbol::XMarkCircle,
            tr!("print-remove-job", name = job.name.clone()),
            move || failure.cancel(vec![id]),
        )
    });
    HStack::new()
        .width(Size::fill())
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(SPACE_2)
        .child(facts)
        .maybe_child((rows == JobRows::Compact).then(|| secondary(job_state(job))))
        .child(
            HStack::new()
                .spacing(SPACE_1)
                .on_press(|event: Event<PressEventData>| event.stop_propagation())
                .maybe_child(pause)
                .maybe_child(remove),
        )
        .into_element()
}

#[derive(PartialEq)]
struct PrinterItem {
    printer: Printer,
    is_default: bool,
    pictured: bool,
    chosen: State<Option<Place>>,
}

impl Component for PrinterItem {
    fn render(&self) -> impl IntoElement {
        let printer = &self.printer;
        let place = Some(Place::Printer(printer.queue.clone()));
        let marked = *self.chosen.read() == place && is_emphasized();
        let ink = |role: Role| {
            ShapeStyle::Role(match marked {
                true => Role::OnSelectedContent,
                false => role,
            })
        };
        let state = match self.is_default {
            true => tr!("print-default-printer", state = printer_state(printer)),
            false => printer_state(printer).to_owned(),
        };
        let light = match printer.state == PrinterState::Paused || printer.trouble.is_some() {
            true => SystemColor::Yellow,
            false => SystemColor::Green,
        };
        let dot = rect()
            .width(Size::px(PRINT_CENTER_DOT))
            .height(Size::px(PRINT_CENTER_DOT))
            .corner_radius(PRINT_CENTER_DOT / 2.0)
            .background_style(ShapeStyle::System(light));
        let facts = VStack::new()
            .width(Size::flex(1.0))
            .cross_align(Alignment::Start)
            .spacing(0.0)
            .child(line(printer.name.clone(), BODY).foreground_style(ink(Role::Label)))
            .maybe_child((!printer.location.is_empty()).then(|| {
                line(printer.location.clone(), SUBHEADLINE)
                    .foreground_style(ink(Role::SecondaryLabel))
            }))
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::Start)
                    .spacing(SPACE_1)
                    .cross_align(Alignment::Center)
                    .child(dot)
                    .child(line(state.clone(), SUBHEADLINE).foreground_style(ink(Role::Label))),
            );
        let drawing = self
            .pictured
            .then(|| Image::data(picture(printer)).frame(PRINT_CENTER_ICON, PRINT_CENTER_ICON));
        rect()
            .width(Size::fill())
            .child(
                SidebarItem::new(format!("{}, {state}", printer.name))
                    .tag(self.chosen, place)
                    .style(|style| SidebarItemStyle {
                        height: PRINT_CENTER_PRINTER_HEIGHT,
                        font: UNSEEN,
                        selected_font: UNSEEN,
                        ..style
                    }),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.0).left(0.0))
                    .width(Size::fill())
                    .height(Size::px(PRINT_CENTER_PRINTER_HEIGHT))
                    .padding(Gaps::new_symmetric(0.0, SPACE_2))
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(SPACE_2)
                    .interactive(false)
                    .maybe_child(drawing)
                    .child(facts),
            )
    }
}

#[derive(PartialEq)]
struct PrinterInfo {
    printer: Option<Printer>,
    open: State<bool>,
}

impl Component for PrinterInfo {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let facts = self.printer.iter().flat_map(|printer| {
            let state = Some(printer_state(printer));
            info(printer, state)
        });
        VStack::new()
            .spacing(SPACE_3)
            .width(Size::px(PRINT_CENTER_INFO_WIDTH))
            .cross_align(Alignment::Center)
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                if event.key == Key::Named(NamedKey::Escape) {
                    open.set(false);
                }
            })
            .maybe_child(self.printer.as_ref().map(|printer| {
                Image::data(picture(printer))
                    .frame(PRINT_CENTER_INFO_PICTURE, PRINT_CENTER_INFO_PICTURE)
            }))
            .child(Form::new().section(facts.fold(Section::new(), Section::row)))
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::End)
                    .child(
                        Button::new(tr!("print-done"))
                            .style(|style| style.bordered_prominent())
                            .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                            .on_press(move |_| open.set(false)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct Center {
    queue: Option<String>,
}

impl Component for Center {
    fn render(&self) -> impl IntoElement {
        let told = use_polled(
            LOOK_AGAIN,
            || Feed::Loading,
            || read().map_or(Feed::Missing, Feed::Ready),
        );
        let options = use_watched(|| vec![domain_path(Printing::DOMAIN)], Printing::load)
            .read()
            .clone();
        let me = use_hook(cups::user);
        let failure = Failure {
            reason: use_state(String::new),
            shown: use_state(|| false),
        };
        let informing = use_state(|| false);
        let inform = move || {
            let mut informing = informing;
            informing.set(true);
        };
        let mut asked = use_state(|| self.queue.clone());
        let mut chosen = use_state(|| None::<Place>);
        let mut selected = use_state(Vec::<usize>::new);
        let mut kept = use_state(Vec::<i32>::new);

        let missing = matches!(&*told.read(), Feed::Missing);
        let Queues {
            printers,
            default,
            waiting,
            finished,
        } = match &*told.read() {
            Feed::Ready(told) => told.clone(),
            _ => Queues::default(),
        };
        let wanted = asked.read().clone();
        if !printers.is_empty() {
            let place = place_to_show(
                chosen.read().clone(),
                wanted.as_deref(),
                &printers,
                options.show_completed_jobs,
            );
            if chosen.peek().as_ref() != Some(&place) {
                chosen.set(Some(place));
            }
            asked.set_if_modified(None);
        }
        let place = chosen.read().clone().unwrap_or(Place::AllJobs);
        let printer = match &place {
            Place::Printer(queue) => printers.iter().find(|printer| printer.queue == *queue),
            _ => None,
        }
        .cloned();

        let listed = match place {
            Place::CompletedJobs => finished,
            _ => waiting,
        };
        let jobs: Rc<Vec<Job>> = Rc::new(
            listed
                .into_iter()
                .filter(|job| options.show_everyones_jobs || job.user == me)
                .filter(|job| {
                    printer
                        .as_ref()
                        .is_none_or(|printer| printer.queue == job.queue)
                })
                .collect(),
        );
        let ids: Vec<i32> = jobs.iter().map(|job| job.id).collect();
        let mut drawn = use_state(Vec::<i32>::new);
        if *drawn.peek() != ids {
            let rows = (0..ids.len()).filter(|row| kept.peek().contains(&ids[*row]));
            selected.set_if_modified(rows.collect());
            drawn.set(ids);
        }
        use_side_effect(move || {
            let rows = selected.read();
            let ids = rows
                .iter()
                .filter_map(|row| drawn.peek().get(*row).copied());
            kept.set_if_modified(ids.collect());
        });
        let picked: Vec<&Job> = jobs
            .iter()
            .filter(|job| kept.read().contains(&job.id))
            .collect();
        let ids_where = |fits: fn(&Job) -> bool| -> Vec<i32> {
            let fitting = picked.iter().filter(|job| fits(job));
            fitting.map(|job| job.id).collect()
        };
        let (pausable, removable) = (ids_where(pauses), ids_where(removes));
        let all_held = picked
            .iter()
            .filter(|job| pauses(job))
            .all(|job| job.state == JobState::Held)
            && !pausable.is_empty();

        let paused = printer
            .as_ref()
            .is_some_and(|printer| printer.state == PrinterState::Paused);
        let queue = printer.as_ref().map(|printer| printer.queue.clone());
        let is_default = queue.is_some() && queue == default;
        let pause_label = match paused {
            true => tr!("print-resume-printer"),
            false => tr!("print-pause-printer"),
        };
        let pause_printer = {
            let queue = queue.clone();
            move || {
                if let Some(queue) = queue.clone() {
                    failure.watch(move || cups::pause(&queue, !paused));
                }
            }
        };

        use_menu_checked(SHOW_PRINTER_ICONS.id, options.show_printer_icons);
        use_menu_checked(SHOW_EVERYONES_JOBS.id, options.show_everyones_jobs);
        use_menu_enabled(PRINTER_INFO.id, printer.is_some());
        use_menu_enabled(PAUSE_PRINTER.id, printer.is_some());
        use_menu_label(PAUSE_PRINTER.id, pause_label);
        use_menu_enabled(MAKE_DEFAULT.id, printer.is_some() && !is_default);
        use_menu_enabled(PAUSE_JOB.id, !pausable.is_empty());
        use_menu_label(
            PAUSE_JOB.id,
            match all_held {
                true => tr!("print-resume-selected"),
                false => tr!("print-pause-selected"),
            },
        );
        use_menu_enabled(REMOVE_JOB.id, !removable.is_empty());
        use_menu_action({
            let (pause_printer, removable) = (pause_printer.clone(), removable.clone());
            let (icons, everyone) = (options.show_printer_icons, options.show_everyones_jobs);
            move |id| match id {
                id if id == SHOW_PRINTER_ICONS.id => keep(Printing::SHOW_PRINTER_ICONS, !icons),
                id if id == SHOW_EVERYONES_JOBS.id => {
                    keep(Printing::SHOW_EVERYONES_JOBS, !everyone)
                }
                id if id == PRINTER_INFO.id => inform(),
                id if id == PAUSE_PRINTER.id => pause_printer(),
                id if id == MAKE_DEFAULT.id => {
                    if let Some(queue) = queue.clone() {
                        failure.watch(move || cups::choose_default(&queue));
                    }
                }
                id if id == PRINTERS_SETTINGS.id => settings_pane("printers"),
                id if id == PAUSE_JOB.id => failure.hold(pausable.clone(), all_held),
                id if id == REMOVE_JOB.id => failure.cancel(removable.clone()),
                _ => {}
            }
        });

        let title = match (&printer, &place) {
            (Some(printer), _) => printer.name.clone(),
            _ if printers.is_empty() => tr!("print-center").to_owned(),
            (_, Place::CompletedJobs) => tr!("print-completed-jobs").to_owned(),
            _ => tr!("print-all-jobs").to_owned(),
        };
        let state = match (&printer, &place) {
            _ if missing => tr!("print-unavailable").to_owned(),
            _ if matches!(&*told.read(), Feed::Loading) => String::new(),
            _ if printers.is_empty() => tr!("print-no-printers").to_owned(),
            (Some(printer), _) if paused => printer_state(printer).to_owned(),
            (_, Place::CompletedJobs) => tr!("print-jobs-completed", jobs = jobs.len()),
            _ => tr!("print-jobs-pending", jobs = jobs.len()),
        };
        let bar = Titlebar::new()
            .with_sidebar(true)
            .title(title)
            .subtitle(state)
            .toolbar(tool(
                Symbol::InfoCircleFill,
                tr!("print-printer-info"),
                printer.is_some(),
                inform,
            ))
            .toolbar(tool(
                match paused {
                    true => Symbol::Play,
                    false => Symbol::Pause,
                },
                pause_label,
                printer.is_some(),
                pause_printer,
            ));

        let rows = options.job_rows;
        let names: Vec<(String, String)> = printers
            .iter()
            .map(|printer| (printer.queue.clone(), printer.name.clone()))
            .collect();
        let several = printer.is_none();
        let table = Table::new(tr!("print-jobs"), [""])
            .rows(
                jobs.iter()
                    .map(|job| vec![format!("{}, {}", job.name, job_state(job))])
                    .collect(),
            )
            .icons(|_| Image::system(Symbol::Document))
            .cell(0, move |row| {
                let job = &jobs[row];
                let named = names.iter().find(|(queue, _)| *queue == job.queue);
                let printer = named.map_or(&job.queue, |(_, name)| name);
                job_row(job, rows, several.then_some(printer), failure)
            })
            .selection(selected)
            .style(move |_| {
                let style = TableStyle::inset_list().striped();
                match rows {
                    JobRows::Large => TableStyle {
                        row_height: PRINT_CENTER_ROW_HEIGHT,
                        icon_size: PRINT_CENTER_ICON,
                        ..style
                    },
                    JobRows::Compact => style,
                }
            });

        let place_item =
            |label: String, value: Place| SidebarItem::new(label).tag(chosen, Some(value));
        let places = Sidebar::new()
            .traffic_lights(true)
            .child(
                place_item(tr!("print-all-jobs").to_owned(), Place::AllJobs)
                    .symbol(Symbol::ListBullet),
            )
            .maybe_child(options.show_completed_jobs.then(|| {
                place_item(tr!("print-completed-jobs").to_owned(), Place::CompletedJobs)
                    .symbol(Symbol::CheckmarkCircle)
            }))
            .maybe_child((!printers.is_empty()).then(|| {
                SidebarSection::new(tr!("print-local-printers")).children(printers.iter().map(
                    |printer| {
                        PrinterItem {
                            printer: printer.clone(),
                            is_default: default.as_ref() == Some(&printer.queue),
                            pictured: options.show_printer_icons,
                            chosen,
                        }
                        .into_element()
                    },
                ))
            }));
        let sidebar = rect()
            .expanded()
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(places),
            )
            .child(Divider::new())
            .child(
                HStack::new()
                    .width(Size::fill())
                    .height(Size::px(PRINT_CENTER_BAR_HEIGHT))
                    .main_align(Alignment::Start)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new_symmetric(0.0, SPACE_1))
                    .child(
                        IconButton::new(Symbol::Plus, tr!("print-add-printer"))
                            .on_press(|_| settings_pane("printers")),
                    ),
            );
        let detail = rect()
            .expanded()
            .child(table)
            .safe_area_bar(VerticalEdge::Top, bar);
        let shown = options.show_sidebar;
        rect()
            .expanded()
            .on_global_key_down(move |event: Event<KeyboardEventData>| {
                let command = event.modifiers.intersects(Modifiers::META);
                match &event.key {
                    Key::Named(NamedKey::Backspace | NamedKey::Delete) if !removable.is_empty() => {
                        failure.cancel(removable.clone())
                    }
                    Key::Character(letter) if command && letter.eq_ignore_ascii_case("w") => {
                        WindowControls::get().close()
                    }
                    _ => {}
                }
            })
            .on_open_url(move |url| {
                if let Some(queue) = queue_in(url) {
                    asked.set(Some(queue));
                }
            })
            .child(
                SplitView::new(sidebar, detail)
                    .sidebar_width(PRINT_CENTER_SIDEBAR_WIDTH)
                    .sidebar_visible(shown)
                    .on_layout(move |sidebar: SidebarLayout| {
                        if sidebar.visible != Printing::load().show_sidebar {
                            keep(Printing::SHOW_SIDEBAR, sidebar.visible);
                        }
                    }),
            )
            .sheet(informing, move || {
                PrinterInfo {
                    printer: printer.clone(),
                    open: informing,
                }
                .into_element()
            })
            .alert(failure.shown, move || {
                Alert::new(tr!("print-center-failed"), failure.reason.read().clone())
                    .single_button()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(queue: &str) -> Printer {
        Printer {
            queue: queue.into(),
            ..Printer::default()
        }
    }

    #[test]
    fn the_window_opens_on_the_only_printer_or_on_all_the_jobs() {
        let (one, two) = ([printer("a")], [printer("a"), printer("b")]);
        assert_eq!(
            place_to_show(None, None, &one, true),
            Place::Printer("a".into())
        );
        assert_eq!(place_to_show(None, None, &two, true), Place::AllJobs);
    }

    #[test]
    fn a_printer_asked_for_wins_and_a_place_that_is_gone_does_not_stay() {
        let two = [printer("a"), printer("b")];
        let on =
            |chosen: Place, asked, completed| place_to_show(Some(chosen), asked, &two, completed);
        assert_eq!(
            on(Place::CompletedJobs, Some("b"), true),
            Place::Printer("b".into())
        );
        assert_eq!(on(Place::AllJobs, Some("gone"), true), Place::AllJobs);
        assert_eq!(
            on(Place::Printer("gone".into()), None, true),
            Place::AllJobs
        );
        assert_eq!(on(Place::CompletedJobs, None, false), Place::AllJobs);
    }
}
