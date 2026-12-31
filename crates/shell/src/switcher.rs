use std::cell::Cell;
use std::cmp::Reverse;
use std::rc::Rc;
use std::time::Duration;

use bk::canvas::Canvas;
use bk::extension::connection;
use bk::platform::RunError;
use bk::prelude::Palette;
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{HEADLINE, Rgba};
use design::{
    SWITCHER_CELL_PADDING, SWITCHER_DELAY_MS, SWITCHER_ICON, SWITCHER_MARGIN, SWITCHER_NAME_HEIGHT,
    SWITCHER_PADDING, SWITCHER_RADIUS, SWITCHER_SELECTION_RADIUS,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use torin::prelude::{Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::shared::base::apps::{App as DesktopApp, FUSHI, generic_icon};
use crate::shared::base::layer::{self, FOLDED, Strip, StripHandle, covered_screen};
use crate::shared::base::toplevels::{Toplevel, app_windows, hide_app};
use crate::shared::look::veil::{edge, veil};

const NAME: &str = "org.malaysia.Switcher";
const PATH: &str = "/org/malaysia/Switcher";

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "switcher",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Left,
        size: FOLDED,
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: Some((SWITCHER_RADIUS as u32, 0)),
        glass: false,
    };
    layer::run(strip, |_, strip| {
        strip.input(&[]);
        AppComponent::new(Switcher { strip })
    })
}

#[derive(Clone, Copy)]
enum Call {
    Next,
    Previous,
    Activate,
    Cancel,
    Quit,
    Hide,
}

struct Calls(UnboundedSender<Call>);

#[zbus::interface(name = "org.malaysia.Switcher", spawn = false)]
impl Calls {
    fn next(&self) {
        let _ = self.0.unbounded_send(Call::Next);
    }

    fn previous(&self) {
        let _ = self.0.unbounded_send(Call::Previous);
    }

    fn activate(&self) {
        let _ = self.0.unbounded_send(Call::Activate);
    }

    fn cancel(&self) {
        let _ = self.0.unbounded_send(Call::Cancel);
    }

    fn quit(&self) {
        let _ = self.0.unbounded_send(Call::Quit);
    }

    fn hide(&self) {
        let _ = self.0.unbounded_send(Call::Hide);
    }
}

async fn serve(calls: UnboundedSender<Call>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Calls(calls)).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

#[derive(Clone, PartialEq, Debug)]
struct Choice {
    apps: Vec<String>,
    selected: usize,
    hidden: bool,
    shown: bool,
}

impl Choice {
    fn select(&mut self, index: usize) {
        self.selected = index;
        self.hidden = false;
    }

    fn step(&mut self, backwards: bool) {
        let count = self.apps.len();
        if count > 0 {
            self.select(match backwards {
                true => (self.selected + count - 1) % count,
                false => (self.selected + 1) % count,
            });
        }
    }

    fn keep_running(&mut self, running: &[String]) {
        let (apps, selected) = (&self.apps, self.selected);
        let closed = |app: &&String| !running.contains(app);
        self.selected -= apps[..selected].iter().filter(closed).count();
        self.apps.retain(|app| running.contains(app));
        self.selected = self.selected.min(self.apps.len().saturating_sub(1));
    }

    fn app(&self) -> Option<&String> {
        self.apps.get(self.selected)
    }
}

fn recent_first(windows: &[(&str, bool, u32)]) -> Vec<String> {
    let without_windows = (FUSHI, false, 0);
    let mut latest = windows.to_vec();
    latest.sort_by_key(|(_, active, last_active)| Reverse((*active, *last_active)));
    if !latest.first().is_some_and(|(_, active, _)| *active) {
        latest.insert(0, without_windows);
    }
    latest.push(without_windows);
    let mut apps: Vec<String> = Vec::new();
    for (id, ..) in latest {
        if !id.is_empty() && !apps.iter().any(|app| app == id) {
            apps.push(id.to_owned());
        }
    }
    apps
}

fn running_apps(toplevels: &[Toplevel]) -> Vec<String> {
    let windows: Vec<(&str, bool, u32)> = toplevels
        .iter()
        .map(|toplevel| {
            (
                toplevel.app_id.as_str(),
                toplevel.active,
                toplevel.last_active,
            )
        })
        .collect();
    let mut apps = recent_first(&windows);
    if DesktopApp::find(FUSHI).is_none() {
        apps.retain(|id| id != FUSHI);
    }
    apps
}

fn activate(id: &str, strip: &StripHandle) {
    let toplevels = strip.toplevels.peek();
    let latest = app_windows(&toplevels, id)
        .max_by_key(|toplevel| (!toplevel.minimized, toplevel.last_active));
    match latest {
        Some(toplevel) => toplevel.activate(&strip.seat),
        None => {
            if let Some(app) = DesktopApp::find(id) {
                app.open(&[]);
            }
        }
    }
}

struct Switcher {
    strip: StripHandle,
}

impl Switcher {
    fn receive(&self, call: Call, mut choice: State<Option<Choice>>, mut opened: State<u32>) {
        let toplevels = self.strip.toplevels;
        match call {
            Call::Next | Call::Previous => {
                let opening = choice.peek().is_none();
                choice
                    .write()
                    .get_or_insert_with(|| Choice {
                        apps: running_apps(&toplevels.peek()),
                        selected: 0,
                        hidden: false,
                        shown: false,
                    })
                    .step(matches!(call, Call::Previous));
                if opening {
                    *opened.write() += 1;
                    let opening = *opened.peek();
                    spawn(async move {
                        async_io::Timer::after(Duration::from_millis(SWITCHER_DELAY_MS)).await;
                        if *opened.peek() == opening
                            && let Some(choice) = choice.write().as_mut()
                        {
                            choice.shown = true;
                        }
                    });
                }
            }
            Call::Activate => {
                let chosen = choice.write().take().filter(|choice| !choice.hidden);
                if let Some(id) = chosen.as_ref().and_then(Choice::app) {
                    activate(id, &self.strip);
                }
            }
            Call::Cancel => choice.set(None),
            Call::Quit => {
                if let Some(id) = choice.peek().as_ref().and_then(Choice::app)
                    && id != FUSHI
                {
                    app_windows(&toplevels.peek(), id).for_each(Toplevel::close);
                }
            }
            Call::Hide => {
                if let Some(choice) = choice.write().as_mut()
                    && let Some(id) = choice.app()
                {
                    hide_app(&toplevels.peek(), self.strip.expansion.as_ref(), id);
                    choice.hidden = true;
                }
            }
        }
    }
}

impl App for Switcher {
    fn render(&self) -> impl IntoElement {
        let mut choice = use_state(|| None::<Choice>);
        let opened = use_state(|| 0);
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let toplevels = self.strip.toplevels;
        let pointer = use_hook(|| Rc::new(Cell::new(None)));
        use_hook(|| {
            let (calls, mut called) = unbounded();
            std::thread::spawn(move || {
                if let Err(error) = async_io::block_on(serve(calls)) {
                    eprintln!("⌘Tab does not reach the app switcher: {error}");
                }
            });
            let switcher = Switcher {
                strip: self.strip.clone(),
            };
            spawn(async move {
                while let Some(call) = called.next().await {
                    switcher.receive(call, choice, opened);
                }
            });
        });
        use_side_effect(move || {
            let toplevels = toplevels.read();
            if choice.peek().is_some()
                && let Some(choice) = choice.write().as_mut()
            {
                choice.keep_running(&running_apps(&toplevels));
            }
        });
        let open = choice
            .read()
            .clone()
            .filter(|choice| !choice.apps.is_empty());
        let (screen_width, screen_height) = *screen.read();
        let panel = open.as_ref().map(|choice| {
            let count = choice.apps.len() as f32;
            let room = screen_width - 2.0 * (SWITCHER_MARGIN + SWITCHER_PADDING);
            let icon = (room / count - 2.0 * SWITCHER_CELL_PADDING).min(SWITCHER_ICON);
            let cell = icon + 2.0 * SWITCHER_CELL_PADDING;
            let width = count * cell + 2.0 * SWITCHER_PADDING;
            let height = cell + SWITCHER_NAME_HEIGHT + 2.0 * SWITCHER_PADDING;
            let left = ((screen_width - width) / 2.0).round();
            let top = ((screen_height - height) / 2.0).round();
            (icon, [left, top, width, height])
        });
        let shown = open.as_ref().is_some_and(|choice| choice.shown);
        let plate = panel
            .filter(|_| shown)
            .map(|(_, area)| area.map(|edge| edge.round() as i32));
        use_side_effect_with_deps(&(plate, open.is_some()), {
            let (strip, pointer) = (self.strip.clone(), pointer.clone());
            move |(plate, open)| {
                if plate.is_none() {
                    pointer.set(None);
                }
                strip.cover_screen(*open);
                strip.input(plate.as_slice());
            }
        });
        let revision = plate.map_or(0, |[left, _, width, _]| (width as u64) << 32 | left as u64);
        let glass = Canvas::new(revision, {
            let strip = self.strip.clone();
            move |_| strip.plate(SWITCHER_RADIUS as u32, plate.as_slice(), 1.0)
        });
        let panel = open.zip(panel).map(|(chosen, (icon, area))| {
            let [left, top, width, height] = area;
            let last = chosen.apps.len() - 1;
            let cells = chosen.apps.into_iter().enumerate().map(|(index, id)| {
                let (pointer, strip, app) = (pointer.clone(), self.strip.clone(), id.clone());
                AppCell {
                    id,
                    icon,
                    cells_to_edge: index.min(last - index),
                    selected: index == chosen.selected,
                    on_point: Callback::new(move |at| {
                        let moved = pointer.replace(Some(at)).is_some_and(|last| last != at);
                        if moved
                            && index != chosen.selected
                            && let Some(open) = choice.write().as_mut()
                        {
                            open.select(index);
                        }
                    }),
                    on_open: Callback::new(move |_| {
                        choice.set(None);
                        activate(&app, &strip);
                    }),
                }
                .into_element()
            });
            edge(rect(), resolved().scheme.is_dark())
                .opacity(if shown { 1.0 } else { 0.0 })
                .position(Position::new_absolute().left(left).top(top))
                .width(Size::px(width))
                .height(Size::px(height))
                .corner_radius(continuous_corner(SWITCHER_RADIUS))
                .background(color(veil()))
                .padding(Gaps::new_all(SWITCHER_PADDING))
                .direction(Direction::Horizontal)
                .children(cells)
        });
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| {
                if let Some(size) = covered_screen(event.area) {
                    screen.set_if_modified(size);
                }
            })
            .child(glass)
            .maybe_child(panel)
    }
}

#[derive(PartialEq)]
struct AppCell {
    id: String,
    icon: f32,
    cells_to_edge: usize,
    selected: bool,
    on_point: Callback<(f64, f64), ()>,
    on_open: Callback<(), ()>,
}

impl Component for AppCell {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let (name, picture) = use_hook(|| {
            let app = DesktopApp::find(&self.id);
            let picture = app.as_ref().map_or_else(generic_icon, DesktopApp::picture);
            (app.map_or_else(|| self.id.clone(), |app| app.name), picture)
        });
        let cell = self.icon + 2.0 * SWITCHER_CELL_PADDING;
        let name_width = 2.0 * SWITCHER_PADDING + (2 * self.cells_to_edge + 1) as f32 * cell;
        let (on_point, on_open) = (self.on_point.clone(), self.on_open.clone());
        let picture: Element = match picture {
            Some(path) => Image::contents_of_file(path)
                .size(self.icon)
                .app_icon()
                .into(),
            None => Image::system(Symbol::QuestionMark)
                .size(self.icon / 2.0)
                .into(),
        };
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name.clone())
            .width(Size::px(cell))
            .height(Size::fill())
            .on_pointer_move(move |event: Event<PointerEventData>| {
                let at = event.global_location();
                on_point.call((at.x, at.y));
            })
            .on_press(move |_| on_open.call(()))
            .child(
                rect()
                    .width(Size::px(cell))
                    .height(Size::px(cell))
                    .center()
                    .corner_radius(continuous_corner(SWITCHER_SELECTION_RADIUS))
                    .background(color(match self.selected {
                        true => palette.system_fill,
                        false => Rgba::TRANSPARENT,
                    }))
                    .child(picture),
            )
            .maybe_child(self.selected.then(|| {
                rect()
                    .position(
                        Position::new_absolute()
                            .left((cell - name_width) / 2.0)
                            .top(cell),
                    )
                    .width(Size::px(name_width))
                    .height(Size::px(SWITCHER_NAME_HEIGHT))
                    .center()
                    .child(
                        text(name, HEADLINE, palette.label)
                            .text_overflow(TextOverflow::Ellipsis)
                            .max_lines(1),
                    )
            }))
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(apps: &[&str], selected: usize) -> Choice {
        Choice {
            apps: apps.iter().map(|app| (*app).to_owned()).collect(),
            selected,
            hidden: false,
            shown: true,
        }
    }

    #[test]
    fn apps_follow_their_latest_use_once_each_and_fushi_is_there_without_windows() {
        let windows = [
            ("mail", false, 2),
            ("foot", true, 5),
            ("notes", false, 0),
            ("", false, 4),
            ("mail", false, 3),
            ("foot", false, 1),
        ];
        assert_eq!(recent_first(&windows), ["foot", "mail", "notes", FUSHI]);
    }

    #[test]
    fn with_no_active_window_the_desktop_is_in_front_so_the_last_app_is_the_previous_one() {
        let windows = [("mail", false, 2), (FUSHI, false, 1), ("foot", false, 3)];
        assert_eq!(recent_first(&windows), [FUSHI, "foot", "mail"]);
    }

    #[test]
    fn the_selection_wraps_at_both_ends() {
        let mut open = choice(&["foot", "mail", "notes"], 0);
        open.step(true);
        assert_eq!(open.selected, 2);
        open.step(false);
        assert_eq!(open.selected, 0);
        let mut empty = choice(&[], 0);
        empty.step(false);
        assert_eq!(empty.app(), None);
    }

    #[test]
    fn when_an_app_closes_the_selection_stays_on_its_app_or_moves_to_the_next() {
        let running = |apps: &[&str]| apps.iter().map(|app| (*app).to_owned()).collect::<Vec<_>>();
        let mut before = choice(&["foot", "mail", "notes"], 2);
        before.keep_running(&running(&["mail", "notes"]));
        assert_eq!(before, choice(&["mail", "notes"], 1));
        let mut selected = choice(&["foot", "mail", "notes"], 1);
        selected.keep_running(&running(&["notes", "foot"]));
        assert_eq!(selected, choice(&["foot", "notes"], 1));
        let mut last = choice(&["foot", "mail"], 1);
        last.keep_running(&running(&["foot"]));
        assert_eq!(last, choice(&["foot"], 0));
    }
}
