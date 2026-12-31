mod actions;
mod apps_view;
mod calc;
pub mod hits;
pub mod place;
pub mod rank;
mod scope;
mod tools;
pub mod views;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use bk::animation::use_reduced_motion;
use bk::buttons::MenuButton;
use bk::extension::connection;
use bk::menu::{CheckState, MenuItem};
use bk::modifiers::ViewModifiers;
use bk::platform::RunError;
use bk::prelude::{
    Animation, Palette, ScrollPosition, ScrollView, SearchField, SearchFieldStyle, ShapeStyle,
    StateValue, use_animated, use_animated_opacity,
};
use bk::style::continuous_corner;
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use bk::theme::{color, resolved};
use config::AppsLayout;
use ctdesign::{LARGE_TITLE, Rgba};
use design::{
    HAIBARA_APPS_CLOSE_MS, HAIBARA_APPS_HEIGHT, HAIBARA_APPS_OPEN_MS, HAIBARA_APPS_WIDTH,
    HAIBARA_APPS_ZOOM, HAIBARA_BAR_HEIGHT as BAR, HAIBARA_BUTTON as BUTTON,
    HAIBARA_BUTTON_PITCH as PITCH, HAIBARA_CLICK_CLOSE_MS, HAIBARA_CLIPBOARD_HEIGHT,
    HAIBARA_CLOSE_CURVE, HAIBARA_CLOSE_MS, HAIBARA_COLLAPSE_CURVE, HAIBARA_COLLAPSE_MS,
    HAIBARA_DIVIDER_INSET, HAIBARA_FILES_COLUMNS, HAIBARA_FILES_HEIGHT, HAIBARA_GLYPH as GLYPH,
    HAIBARA_GLYPH_INSET as GLYPH_INSET, HAIBARA_GROW_CURVE, HAIBARA_GROW_MS, HAIBARA_IDLE_MS,
    HAIBARA_LIST_PADDING, HAIBARA_OPEN_CURVE, HAIBARA_OPEN_MS, HAIBARA_OPEN_STRETCH,
    HAIBARA_OPEN_STRETCH_CURVE, HAIBARA_OPEN_STRETCH_MS, HAIBARA_QUICK_LOOK_HEIGHT,
    HAIBARA_QUICK_LOOK_WIDTH, HAIBARA_RADIUS, HAIBARA_RESULTS_HEIGHT, HAIBARA_ROW_HEIGHT as ROW,
    HAIBARA_TEXT_INSET as TEXT_INSET, HAIBARA_WIDTH as WIDTH,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use services::bus::run_in_background;
use torin::prelude::{Alignment, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::{App as DesktopApp, FUSHI};
use crate::layer::{self, FOLDED, Strip, StripHandle, covered_screen};
use crate::localize::tr;
use crate::toplevels::app_windows;
use apps_view::AppsView;
use hits::{Highlight, Hit, Row, Target};
use rank::History;
use scope::{FileKind, Scope};

const NAME: &str = "org.malaysia.Haibara";
const PATH: &str = "/org/malaysia/Haibara";
const DRAG_EDGE: f32 = 8.0;
const BROWSED: [View; 4] = [View::Apps, View::Files, View::Actions, View::Clipboard];
const ACTIONS: &[u8] = include_bytes!("symbols/actions.svg");
const VIEW_KEYS: [&str; 4] = ["1", "2", "3", "4"];
const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";

fn bezier([x1, y1, x2, y2]: [f32; 4], progress: f32) -> f32 {
    ctdesign::cubic_bezier(x1, y1, x2, y2, progress)
}

fn open_curve(progress: f32) -> f32 {
    bezier(HAIBARA_OPEN_CURVE, progress)
}

fn stretch_curve(progress: f32) -> f32 {
    bezier(HAIBARA_OPEN_STRETCH_CURVE, progress)
}

fn grow_curve(progress: f32) -> f32 {
    bezier(HAIBARA_GROW_CURVE, progress)
}

fn collapse_curve(progress: f32) -> f32 {
    bezier(HAIBARA_COLLAPSE_CURVE, progress)
}

fn close_curve(progress: f32) -> f32 {
    bezier(HAIBARA_CLOSE_CURVE, progress)
}

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "haibara",
        layer: Layer::Overlay,
        anchor: Anchor::Top | Anchor::Left,
        size: FOLDED,
        exclusive_zone: -1,
        keyboard: KeyboardInteractivity::None,
        plate: Some((HAIBARA_RADIUS as u32, 0)),
        glass: false,
    };
    layer::run(strip, |_, strip| {
        strip.show(false);
        AppComponent::new(Haibara { strip })
    })
}

struct Window(UnboundedSender<bool>);

#[zbus::interface(name = "org.malaysia.Haibara")]
impl Window {
    fn toggle(&self) {
        let _ = self.0.unbounded_send(false);
    }

    fn show_apps(&self) {
        let _ = self.0.unbounded_send(true);
    }
}

pub fn call(member: &str) -> zbus::Result<()> {
    async_io::block_on(async {
        connection()
            .await?
            .call_method(Some(NAME), PATH, Some(NAME), member, &())
            .await
            .map(drop)
    })
}

async fn serve(
    toggles: UnboundedSender<bool>,
    performs: UnboundedSender<actions::Action>,
) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Window(toggles)).await?;
    connection
        .object_server()
        .at(PATH, tools::provider(performs))
        .await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hidden,
    Shown,
    Closing(u64),
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Search,
    Apps,
    Files,
    Actions,
    Clipboard,
}

#[derive(Clone, Copy)]
struct Session {
    phase: State<Phase>,
    query: State<String>,
    view: State<View>,
    selected: State<usize>,
    chosen: State<bool>,
    recalled: State<usize>,
    opened: State<u32>,
    command_held: State<bool>,
    tokens: State<Vec<String>>,
    scope: State<Scope>,
    looking: State<bool>,
    idle: State<bool>,
    touched: State<u32>,
}

impl Session {
    fn open(mut self, strip: &StripHandle) {
        strip.cover_screen(true);
        strip.show(true);
        self.phase.set(Phase::Shown);
        *self.opened.write() += 1;
        self.touch();
    }

    fn touch(mut self) {
        if *self.idle.peek() {
            self.idle.set(false);
        }
        *self.touched.write() += 1;
        let touched = *self.touched.peek();
        spawn(async move {
            async_io::Timer::after(Duration::from_millis(HAIBARA_IDLE_MS)).await;
            if *self.touched.peek() == touched && *self.phase.peek() == Phase::Shown {
                self.idle.set(true);
            }
        });
    }

    fn close(mut self, strip: &StripHandle, millis: u64) {
        if *self.phase.peek() != Phase::Shown {
            return;
        }
        let millis = match *self.view.peek() {
            View::Apps => HAIBARA_APPS_CLOSE_MS,
            _ => millis,
        };
        self.phase.set(Phase::Closing(millis));
        let strip = strip.clone();
        spawn(async move {
            async_io::Timer::after(Duration::from_millis(millis)).await;
            if *self.phase.peek() == Phase::Closing(millis) {
                strip.cover_screen(false);
                strip.show(false);
                self.phase.set(Phase::Hidden);
                self.clear();
                self.view.set(View::Search);
                self.command_held.set(false);
            }
        });
    }

    fn clear(mut self) {
        self.query.set(String::new());
        self.selected.set(0);
        self.chosen.set(false);
        self.recalled.set(0);
        self.tokens.set(Vec::new());
        self.scope.set(Scope::Everything);
        self.looking.set(false);
    }

    fn browse(mut self, view: View) {
        self.view.set(view);
        self.clear();
    }

    fn refocus(mut self) {
        spawn(async move {
            async_io::Timer::after(Duration::from_millis(HAIBARA_CLOSE_MS)).await;
            *self.opened.write() += 1;
        });
    }

    fn escape(mut self, strip: &StripHandle) {
        if *self.looking.peek() {
            self.looking.set(false);
        } else if escape_returns_to_search(*self.view.peek()) {
            self.browse(View::Search);
            self.refocus();
        } else if !self.query.peek().is_empty() || !self.tokens.peek().is_empty() {
            self.clear();
            self.refocus();
        } else {
            self.close(strip, HAIBARA_CLOSE_MS);
        }
    }
}

fn escape_returns_to_search(view: View) -> bool {
    !matches!(view, View::Search | View::Apps)
}

fn launch(strip: &StripHandle, hit: &Hit, history: &mut State<History>, typed: &str) {
    if let Some(key) = hit.key() {
        let mut history = history.write();
        history.remember(&key, typed, rank::now());
        history.save();
    }
    match &hit.target {
        Target::App(app) => {
            let toplevels = strip.toplevels.peek();
            match app_windows(&toplevels, &app.id).max_by_key(|toplevel| toplevel.last_active) {
                Some(toplevel) => toplevel.activate(&strip.seat),
                None => app.open(&[]),
            }
        }
        Target::File { path, folder: true } => {
            if let Some(fushi) = DesktopApp::find(FUSHI) {
                fushi.open(std::slice::from_ref(path));
            }
        }
        Target::File { path, .. } => {
            spawn(bk::portal::open_file(path.clone(), false));
        }
        Target::Answer(answer) => {
            copy(answer);
        }
        Target::Fushi(text) => search_in_fushi(text),
        Target::Action(action) => actions::perform(action),
    }
}

fn copy(answer: &str) -> bool {
    bk::pasteboard::Pasteboard::general().copy(&answer.to_owned())
}

pub fn edge(view: Rect, dark: bool) -> Rect {
    let rim = match dark {
        true => design::HAIBARA_RIM_DARK,
        false => design::HAIBARA_RIM_LIGHT,
    };
    outline(view, dark).border(hairline(BorderAlignment::Inner, rim))
}

fn hairline(alignment: BorderAlignment, ink: Rgba) -> Border {
    Border::new()
        .width(ctdesign::HAIRLINE)
        .alignment(alignment)
        .fill(color(ink))
}

pub fn outline(view: Rect, dark: bool) -> Rect {
    let pick = |light, dark_one| if dark { dark_one } else { light };
    view.border(hairline(
        BorderAlignment::Outer,
        pick(design::HAIBARA_OUTLINE_LIGHT, design::HAIBARA_OUTLINE_DARK),
    ))
    .shadow(
        Shadow::new()
            .y(design::HAIBARA_SHADOW_Y)
            .blur(match dark {
                true => design::HAIBARA_SHADOW_BLUR_DARK,
                false => design::HAIBARA_SHADOW_BLUR_LIGHT,
            })
            .color(color(pick(
                design::HAIBARA_SHADOW_LIGHT,
                design::HAIBARA_SHADOW_DARK,
            ))),
    )
}

fn title(view: View) -> &'static str {
    match view {
        View::Search => tr!("placeholder"),
        View::Apps => tr!("apps"),
        View::Files => tr!("files"),
        View::Actions => tr!("actions"),
        View::Clipboard => tr!("clipboard"),
    }
}

fn glyph(view: View) -> Image {
    match view {
        View::Search => Image::system(Symbol::MagnifyingGlass),
        View::Apps => Image::system(Symbol::AppStore),
        View::Files => Image::system(Symbol::Folder),
        View::Actions => Image::data(ACTIONS).rendering_mode(TemplateRenderingMode::Template),
        View::Clipboard => Image::system(Symbol::DocOnDoc),
    }
    .size(GLYPH)
}

#[derive(PartialEq)]
struct LabelCaret(SearchField);

impl Component for LabelCaret {
    fn render(&self) -> impl IntoElement {
        let system = Palette::system();
        let inked = Palette {
            accent: system.label,
            ..system
        };
        let mut palette = use_provide_context(|| State::create(inked));
        palette.set_if_modified(inked);
        self.0.render()
    }

    fn render_key(&self) -> DiffKey {
        self.0.render_key()
    }
}

fn show_in_fushi(member: &'static str, hit: &Hit) {
    if let Some(path) = hit.path() {
        ask_fushi(member, path);
    }
}

pub fn ask_fushi(member: &'static str, path: &Path) {
    let uris = vec![ctappearance::file_uri(path)];
    std::thread::spawn(move || {
        let shown = async_io::block_on(async {
            connection()
                .await?
                .call_method(
                    Some(FILE_MANAGER),
                    FILE_MANAGER_PATH,
                    Some(FILE_MANAGER),
                    member,
                    &(uris, ""),
                )
                .await
                .map(drop)
        });
        if let Err(error) = shown {
            eprintln!("Fushi does not show the item: {error}");
        }
    });
}

fn search_in_fushi(text: &str) {
    let (Some(fushi), Some(home), Some(runtime)) = (
        DesktopApp::find(FUSHI),
        std::env::var_os("HOME"),
        std::env::var_os("XDG_RUNTIME_DIR"),
    ) else {
        return;
    };
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let file = std::path::Path::new(&runtime)
        .join(format!("haibara/{}.savedSearch", text.replace('/', " ")));
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n\t<key>FushiQuery</key>\n\t<string>{}</string>\n\t<key>FushiScope</key>\n\t<string>{}</string>\n</dict>\n</plist>\n",
        escape(text),
        escape(&home.to_string_lossy()),
    );
    match ctappearance::replace_file(&file, plist.as_bytes(), 0o600) {
        Ok(()) => fushi.open(&[file]),
        Err(error) => eprintln!("the search did not reach Fushi: {error}"),
    }
}

fn file_hit(path: &std::path::Path) -> Hit {
    Hit {
        title: hits::name(path),
        subtitle: String::new(),
        target: Target::File {
            path: path.to_path_buf(),
            folder: path.is_dir(),
        },
    }
}

fn app_hit(app: DesktopApp) -> Hit {
    Hit {
        title: app.name.clone(),
        subtitle: String::new(),
        target: Target::App(Box::new(app)),
    }
}

fn results_height(rows: usize, chip_row: f32) -> f32 {
    match rows {
        0 => BAR,
        rows => {
            (BAR + HAIBARA_LIST_PADDING + chip_row + rows as f32 * ROW).min(HAIBARA_RESULTS_HEIGHT)
        }
    }
}

fn of_kind(hit: &Hit, kind: FileKind) -> bool {
    match (&hit.target, kind) {
        (Target::File { folder, .. }, FileKind::Folder) => *folder,
        (
            Target::File {
                path,
                folder: false,
            },
            kind,
        ) => path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                kind.extensions()
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            }),
        _ => false,
    }
}

struct Haibara {
    strip: StripHandle,
}

type Installed = (Vec<DesktopApp>, Vec<bool>, Vec<Hit>);

fn installed_apps() -> Installed {
    let apps = DesktopApp::installed();
    let present = apps_view::present(&apps);
    let all_actions = actions::all(&apps);
    (apps, present, all_actions)
}

fn reread_apps(mut installed: State<Rc<Installed>>) {
    run_in_background(installed_apps, move |apps| {
        installed.set_if_modified(Rc::new(apps));
    });
}

impl App for Haibara {
    fn render(&self) -> impl IntoElement {
        let session = Session {
            phase: use_state(|| Phase::Hidden),
            query: use_state(String::new),
            view: use_state(|| View::Search),
            selected: use_state(|| 0),
            chosen: use_state(|| false),
            recalled: use_state(|| 0),
            opened: use_state(|| 0),
            command_held: use_state(|| false),
            tokens: use_state(Vec::new),
            scope: use_state(Scope::default),
            looking: use_state(|| false),
            idle: use_state(|| false),
            touched: use_state(|| 0),
        };
        let file_kind = use_state(|| None::<FileKind>);
        let mut offered = use_state(<(Vec<PathBuf>, Vec<PathBuf>)>::default);
        let mut history = use_state(History::load);
        let mut settings = use_state(config::Haibara::load);
        let installed = use_state(|| Rc::new(installed_apps()));
        let found = installed.read().clone();
        let (apps, present, all_actions) = (&found.0, &found.1, &found.2);
        let mut screen = use_state(|| (0.0f32, 0.0f32));
        let mut spot = use_state(place::load);
        let dock = use_hook(place::dock_edges);
        let mut drag = use_state(|| None::<((f64, f64), (f32, f32))>);
        let mut hovered = use_state(|| false);
        let mut scroll = use_state(ScrollPosition::default);
        let category = use_state(|| None::<usize>);
        let strip = self.strip.clone();
        use_hook({
            let strip = strip.clone();
            move || {
                let (toggles, mut toggled) = unbounded();
                let (performs, mut performed) = unbounded();
                std::thread::spawn(move || {
                    if let Err(error) = async_io::block_on(serve(toggles, performs)) {
                        eprintln!("⌘Space does not reach Haibara: {error}");
                    }
                });
                spawn(async move {
                    while let Some(action) = performed.next().await {
                        actions::perform(&action);
                    }
                });
                spawn(async move {
                    while let Some(apps) = toggled.next().await {
                        let shown = *session.phase.peek() == Phase::Shown;
                        let in_apps = *session.view.peek() == View::Apps;
                        match (shown, apps) {
                            (true, true) if !in_apps => session.browse(View::Apps),
                            (true, _) => session.close(&strip, HAIBARA_CLOSE_MS),
                            (false, _) => {
                                history.set(History::load());
                                settings.set(config::Haibara::load());
                                session.open(&strip);
                                reread_apps(installed);
                                if apps {
                                    session.browse(View::Apps);
                                }
                            }
                        }
                    }
                });
            }
        });
        let last_plate =
            use_hook(|| Rc::new(std::cell::RefCell::new((0u32, Vec::<[i32; 4]>::new(), 1.0))));
        let last_query = use_hook(|| Rc::new(std::cell::RefCell::new(String::new())));
        let mut typed = session.query.read().clone();
        let previewable_at = use_hook(|| Rc::new(std::cell::RefCell::new(None::<String>)));
        let spaced = previewable_at.borrow_mut().take();
        if let Some(before) = spaced
            && typed == format!("{before} ")
        {
            let (mut query, mut looking) = (session.query, session.looking);
            query.set(before.clone());
            let shown = *looking.peek();
            looking.set(!shown);
            typed = before;
        }
        let view = *session.view.read();
        let opened_count = *session.opened.read();
        use_side_effect_with_deps(
            &(view == View::Files).then_some(opened_count),
            move |shown| {
                if shown.is_some() {
                    let history = history.peek().clone();
                    run_in_background(
                        move || {
                            let recents = views::recent_files(None, "");
                            (views::suggested_files(&history), recents)
                        },
                        move |found| offered.set(found),
                    );
                }
            },
        );
        if session.tokens.read().is_empty() && *session.scope.peek() != Scope::Everything {
            let mut scope = session.scope;
            scope.set(Scope::Everything);
        }
        let scope_now = session.scope.read().clone();
        let (slash_kind, searched) = scope::parse(&typed);
        let searched = searched.to_owned();
        let mut kinds: Vec<FileKind> = slash_kind.into_iter().collect();
        let folder = match &scope_now {
            Scope::App(app_kinds) => {
                kinds.extend(app_kinds);
                None
            }
            Scope::Folder(path) => Some(path.clone()),
            Scope::Everything => None,
        };
        let scoped = slash_kind.is_some() || scope_now != Scope::Everything;
        let asked = format!("{}{typed}", view as u8);
        if *last_query.borrow() != asked {
            *last_query.borrow_mut() = asked;
            let (mut selected, mut chosen) = (session.selected, session.chosen);
            selected.set(0);
            chosen.set(false);
            scroll.set(ScrollPosition::default());
        }
        let files = bk::search::use_metadata_query(
            hits::file_query(&searched, &kinds, folder).filter(|_| {
                let settings = settings.read();
                view == View::Search && (settings.files || settings.folders)
            }),
        );
        let found = match view {
            View::Search => hits::gather(
                apps,
                all_actions,
                &files.read(),
                &searched,
                !scoped,
                &history.read(),
                &settings.read(),
            ),
            View::Actions => all_actions
                .iter()
                .filter(|hit| rank::fit(&hit.title, &typed) != rank::Fit::Content)
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let file_grid: Vec<PathBuf> = match view {
            View::Files => {
                let kind = *file_kind.read();
                let (suggested, recents) = &*offered.read();
                suggested
                    .iter()
                    .chain(recents.iter().filter(|path| !suggested.contains(path)))
                    .filter(|path| views::wanted(path, &typed, kind))
                    .cloned()
                    .collect()
            }
            _ => Vec::new(),
        };
        let in_list = settings.read().apps_view == AppsLayout::List;
        let (grid, sections) = match view {
            View::Apps => apps_view::arranged(
                apps,
                &typed,
                *category.read(),
                &history.read(),
                apps_view::columns(in_list),
            ),
            _ => (Vec::new(), [0; 3]),
        };
        let phase = *session.phase.read();
        let selected = (*session.selected.read()).min(
            found
                .len()
                .max(grid.len())
                .max(file_grid.len())
                .saturating_sub(1),
        );
        let chosen = *session.chosen.read();
        let command_held = *session.command_held.read();
        let showing_hits = view == View::Search && !found.is_empty();
        let browsing =
            view == View::Search && typed.is_empty() && (*hovered.read() || *session.idle.read());
        let mut chip_kinds: Vec<_> = views::FILTERS
            .iter()
            .filter(|_| showing_hits && session.tokens.read().is_empty())
            .filter(|(kind, _)| found.iter().any(|hit| of_kind(hit, *kind)))
            .copied()
            .collect();
        if chip_kinds.len() < 2 {
            chip_kinds.clear();
        }
        let chip_row = match chip_kinds.is_empty() {
            true => 0.0,
            false => design::HAIBARA_CHIP_HEIGHT + HAIBARA_DIVIDER_INSET,
        };
        let (width, height) = match view {
            View::Search if browsing => (design::HAIBARA_HOVER_FIELD, BAR),
            View::Search => (WIDTH, results_height(found.len(), chip_row)),
            View::Apps if !in_list => (HAIBARA_APPS_WIDTH, HAIBARA_APPS_HEIGHT),
            View::Apps | View::Files | View::Actions => (WIDTH, HAIBARA_FILES_HEIGHT),
            View::Clipboard => (WIDTH, HAIBARA_CLIPBOARD_HEIGHT),
        };
        let last_height = use_hook(|| Rc::new(std::cell::Cell::new(BAR)));
        let last_phase = use_hook(|| Rc::new(std::cell::Cell::new(Phase::Hidden)));
        let unseen = last_phase.replace(phase) == Phase::Hidden || phase == Phase::Hidden;
        let resize = match (unseen, height >= last_height.get()) {
            (true, _) => Animation::None,
            (false, true) => Animation::Custom {
                duration_ms: HAIBARA_GROW_MS,
                curve: grow_curve,
            },
            (false, false) => Animation::Custom {
                duration_ms: HAIBARA_COLLAPSE_MS,
                curve: collapse_curve,
            },
        };
        last_height.set(height);
        let shown_height = use_animated(height, resize);
        let shown_width = use_animated(width, resize);
        let fade = match (phase, view) {
            (Phase::Shown, View::Apps) => Animation::Ease {
                duration_ms: HAIBARA_APPS_OPEN_MS,
            },
            (Phase::Shown, _) => Animation::Custom {
                duration_ms: HAIBARA_OPEN_MS,
                curve: open_curve,
            },
            (Phase::Closing(millis), View::Apps) => Animation::Ease {
                duration_ms: millis,
            },
            (Phase::Closing(millis), _) => Animation::Custom {
                duration_ms: millis,
                curve: close_curve,
            },
            (Phase::Hidden, _) => Animation::None,
        };
        let opacity = use_animated_opacity(f32::from(u8::from(phase == Phase::Shown)), fade);
        let stretch = use_animated(
            match phase {
                Phase::Hidden => HAIBARA_OPEN_STRETCH,
                _ => 1.0,
            },
            match phase {
                Phase::Hidden => Animation::None,
                _ => Animation::Custom {
                    duration_ms: HAIBARA_OPEN_STRETCH_MS,
                    curve: stretch_curve,
                },
            },
        );
        let stretch = match view {
            View::Search => stretch,
            _ => 1.0,
        };
        let (zoom_target, zoom_ms) = match phase {
            Phase::Shown => (1.0, HAIBARA_APPS_OPEN_MS),
            _ => (HAIBARA_APPS_ZOOM, HAIBARA_APPS_CLOSE_MS),
        };
        let zoom = use_animated(
            zoom_target,
            Animation::Ease {
                duration_ms: zoom_ms,
            },
        );
        let zoom = match (view, *use_reduced_motion().read()) {
            (View::Apps, false) => zoom,
            _ => 1.0,
        };
        let rows_opacity = f32::from(u8::from(shown_height > height - 0.5));
        let last_found = use_hook(|| Rc::new(std::cell::RefCell::new(Vec::<Hit>::new())));
        if !found.is_empty() && *last_found.borrow() != found {
            *last_found.borrow_mut() = found.clone();
        }
        let collapsing = shown_height > height + 0.5 && view == View::Search;
        let cached = last_found.borrow();
        let listed: &[Hit] = match found.is_empty() && collapsing {
            true => &cached,
            false => &found,
        };
        let revealed = ((WIDTH - shown_width) / (4.0 * PITCH)).clamp(0.0, 1.0);
        let corner = match height <= BAR {
            true => BAR / 2.0,
            false => HAIBARA_RADIUS,
        };
        let screen_size = *screen.read();
        let wide = view != View::Search;
        let group_width = WIDTH.max(width);
        let spot_now = spot
            .read()
            .filter(|(_, on)| *on == screen_size)
            .map_or_else(|| place::default_spot(screen_size, WIDTH), |(at, _)| at);
        let (x, y) = place::clamp(
            (spot_now.0 - (group_width - WIDTH) / 2.0, spot_now.1),
            (group_width, height),
            screen_size,
            dock,
        );
        let palette = Palette::current();
        let dark = resolved().scheme.is_dark();
        let floating = match resolved().reduce_transparency {
            true => palette.content_background,
            false => Rgba::TRANSPARENT,
        };
        let top_hit = found.get(selected).cloned();
        let previewable = matches!(
            top_hit.as_ref().map(|hit| &hit.target),
            Some(Target::File { .. })
        );
        if view == View::Search && (*session.looking.peek() || (chosen && previewable)) {
            *previewable_at.borrow_mut() = Some(typed.clone());
        }

        let on_key_down = {
            let strip = strip.clone();
            let found = found.clone();
            move |event: Event<KeyboardEventData>| {
                if *session.phase.peek() != Phase::Shown {
                    return;
                }
                session.touch();
                let command = event.modifiers.contains(Modifiers::META);
                match &event.key {
                    Key::Named(NamedKey::Escape) => session.escape(&strip),
                    Key::Named(NamedKey::Meta) => {
                        let mut held = session.command_held;
                        held.set(true);
                    }
                    Key::Character(c) if command && c.eq_ignore_ascii_case("r") => {
                        if let Some(hit) = found.get(selected) {
                            show_in_fushi("ShowItems", hit);
                            session.close(&strip, HAIBARA_CLOSE_MS);
                        }
                    }
                    Key::Character(c) if command && c.eq_ignore_ascii_case("i") => {
                        if let Some(hit) = found.get(selected).filter(|hit| hit.path().is_some()) {
                            show_in_fushi("ShowItemProperties", hit);
                            session.close(&strip, HAIBARA_CLOSE_MS);
                        }
                    }
                    Key::Character(c) if command && VIEW_KEYS.contains(&c.as_str()) => {
                        let index = VIEW_KEYS.iter().position(|key| key == c).unwrap_or(0);
                        session.browse(BROWSED[index]);
                    }
                    Key::Character(c) if command && c.eq_ignore_ascii_case("c") => {
                        match found.get(selected).map(|hit| &hit.target) {
                            Some(Target::Answer(answer)) => {
                                copy(answer);
                            }
                            Some(Target::File { path, .. }) => {
                                bk::pasteboard::Pasteboard::general().copy(&vec![path.clone()]);
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        };
        let on_key_up = move |event: Event<KeyboardEventData>| {
            if event.key == Key::Named(NamedKey::Meta) {
                let mut held = session.command_held;
                held.set(false);
            }
        };
        let on_navigate = {
            let strip = strip.clone();
            let found = found.clone();
            let grid = grid.clone();
            let file_grid = file_grid.clone();
            let typed = typed.clone();
            move |key: NamedKey| {
                let (mut selected_state, mut chosen_state) = (session.selected, session.chosen);
                let count = found.len();
                let recalled = *session.recalled.peek();
                let recalled_shown = !chosen
                    && recalled > 0
                    && history.peek().query(recalled - 1) == Some(typed.as_str());
                if view == View::Files {
                    let last = file_grid.len().saturating_sub(1);
                    let next = match (key, chosen) {
                        (NamedKey::Enter, _) => {
                            if let Some(path) = file_grid.get(if chosen { selected } else { 0 }) {
                                launch(&strip, &file_hit(path), &mut history, "");
                                session.close(&strip, HAIBARA_CLOSE_MS);
                            }
                            return;
                        }
                        (_, false) => 0,
                        (NamedKey::ArrowDown, true) => (selected + HAIBARA_FILES_COLUMNS).min(last),
                        (NamedKey::ArrowUp, true) => selected.saturating_sub(HAIBARA_FILES_COLUMNS),
                        (NamedKey::Tab, true) => (selected + 1).min(last),
                        _ => selected,
                    };
                    selected_state.set(next);
                    chosen_state.set(true);
                    return;
                }
                if view == View::Files || view == View::Clipboard {
                    return;
                }
                if view == View::Apps {
                    let next = match (key, chosen) {
                        (NamedKey::Enter, _) => {
                            if let Some(app) = grid.get(if chosen { selected } else { 0 }) {
                                launch(&strip, &app_hit(app.clone()), &mut history, "");
                                session.close(&strip, HAIBARA_CLOSE_MS);
                            }
                            return;
                        }
                        (_, false) => 0,
                        (_, true) => apps_view::stepped(selected, key, &sections, in_list),
                    };
                    selected_state.set(next);
                    chosen_state.set(true);
                    return;
                }
                match key {
                    NamedKey::ArrowUp
                        if view == View::Search && (typed.is_empty() || recalled_shown) =>
                    {
                        let back = *session.recalled.peek();
                        if let Some(query) = history.peek().query(back).map(str::to_owned) {
                            let mut recalled = session.recalled;
                            let mut query_state = session.query;
                            query_state.set(query);
                            recalled.set(back + 1);
                        }
                    }
                    NamedKey::ArrowDown | NamedKey::ArrowUp if count > 0 => {
                        let next = match (key, chosen) {
                            (NamedKey::ArrowDown, false) => selected,
                            (NamedKey::ArrowDown, true) => (selected + 1).min(count - 1),
                            _ => selected.saturating_sub(1),
                        };
                        selected_state.set(next);
                        chosen_state.set(true);
                        let (visible, headings) = match view {
                            View::Actions => (
                                HAIBARA_FILES_HEIGHT - BAR,
                                views::headings_through(&found, next) as f32 * views::HEADING,
                            ),
                            _ => (
                                HAIBARA_RESULTS_HEIGHT - BAR - HAIBARA_LIST_PADDING - chip_row,
                                0.0,
                            ),
                        };
                        let bottom = (next + 1) as f32 * ROW + headings;
                        scroll.set(ScrollPosition::at(0.0, (bottom - visible).max(0.0)));
                    }
                    NamedKey::Tab => {
                        let narrowed = match found.get(selected).map(|hit| &hit.target) {
                            Some(Target::App(app)) => Some((
                                app.name.clone(),
                                Scope::App(scope::app_kinds(&app.entry.mime_types)),
                            )),
                            Some(Target::File { path, folder: true }) => {
                                Some((hits::name(path), Scope::Folder(path.clone())))
                            }
                            _ => None,
                        };
                        if let Some((token, narrowed)) = narrowed {
                            let (mut tokens, mut scope_state, mut query_state) =
                                (session.tokens, session.scope, session.query);
                            tokens.set(vec![token]);
                            scope_state.set(narrowed);
                            query_state.set(String::new());
                        }
                    }
                    NamedKey::Enter => {
                        if let (Some(kind), "") = scope::parse(&typed) {
                            let (mut tokens, mut scope_state, mut query_state) =
                                (session.tokens, session.scope, session.query);
                            tokens.set(vec![typed[1..].to_owned()]);
                            scope_state.set(Scope::App(vec![kind]));
                            query_state.set(String::new());
                        } else if let Some(hit) = found.get(selected) {
                            match *session.command_held.peek() && hit.path().is_some() {
                                true => show_in_fushi("ShowItems", hit),
                                false => launch(&strip, hit, &mut history, &typed),
                            }
                            session.close(&strip, HAIBARA_CLOSE_MS);
                        }
                    }
                    _ => {}
                }
            }
        };

        let field_style = move |style: SearchFieldStyle| SearchFieldStyle {
            height: BAR,
            padding_x: GLYPH_INSET,
            icon_size: GLYPH,
            icon_gap: TEXT_INSET - GLYPH_INSET - GLYPH,
            glyph: (0.0, 0.0),
            background: StateValue::new(ShapeStyle::Clear),
            border: StateValue::new(ShapeStyle::Clear),
            clear_size: (0.0, 0.0, 0.0),
            font: LARGE_TITLE,
            ..style
        };
        let field_id = use_hook(AccessibilityId::new_unique);
        let field = SearchField::new(session.query, title(view))
            .style(field_style)
            .auto_focus(true)
            .a11y_id(field_id)
            .on_focus_change(move |focused: bool| {
                if !focused {
                    field_id.request_focus();
                }
            })
            .tokens(session.tokens)
            .on_navigate(on_navigate)
            .tab_navigates(true)
            .key(*session.opened.read() * 8 + view as u32);
        let completion = top_hit
            .as_ref()
            .filter(|_| showing_hits && !typed.is_empty() && session.tokens.read().is_empty())
            .map(|hit| {
                rect()
                    .position(Position::new_absolute().left(TEXT_INSET).top(0.0))
                    .width(Size::px(
                        WIDTH - TEXT_INSET - 2.0 * GLYPH_INSET - design::HAIBARA_FIELD_ICON,
                    ))
                    .height(Size::px(BAR))
                    .overflow(Overflow::Clip)
                    .direction(Direction::Horizontal)
                    .cross_align(Alignment::Center)
                    .child(bk::style::text(
                        typed.clone(),
                        LARGE_TITLE,
                        ctdesign::Rgba::TRANSPARENT,
                    ))
                    .child(
                        rect()
                            .corner_radius(design::HAIBARA_ROW_RADIUS / 2.0)
                            .background(color(palette.system_fill))
                            .child(bk::style::text(
                                hits::completion(hit, &typed),
                                LARGE_TITLE,
                                palette.secondary_label,
                            )),
                    )
            });
        let field_icon = top_hit.as_ref().filter(|_| showing_hits).map(|hit| {
            let path = hits::icon_path(&hit.target);
            rect()
                .position(
                    Position::new_absolute()
                        .right(GLYPH_INSET)
                        .top((BAR - design::HAIBARA_FIELD_ICON) / 2.0),
                )
                .child(hits::icon(
                    &hit.target,
                    path.as_ref(),
                    design::HAIBARA_FIELD_ICON,
                ))
        });
        let grab_from = (x + (group_width - WIDTH) / 2.0, y);
        let grab = move |event: Event<MouseEventData>| {
            let at = event.global_location;
            let (left, top) = (at.x as f32 - x, at.y as f32 - y);
            let on_grip = left < TEXT_INSET && top < BAR;
            let on_edge = left < DRAG_EDGE
                || left > shown_width - DRAG_EDGE
                || top < DRAG_EDGE
                || top > shown_height - DRAG_EDGE;
            if on_grip || on_edge {
                let mut dragging = drag;
                dragging.set(Some(((at.x, at.y), grab_from)));
            }
        };
        let press = {
            let strip = strip.clone();
            move |event: Event<PointerEventData>| {
                let at = event.global_location();
                let (left, top) = (at.x as f32 - x, at.y as f32 - y);
                let inside =
                    (0.0..group_width).contains(&left) && (0.0..shown_height).contains(&top);
                if !inside {
                    session.close(&strip, HAIBARA_CLICK_CLOSE_MS);
                }
            }
        };
        let layout_menu = (view == View::Apps).then(|| {
            let choice = |layout, id, label| {
                MenuItem::action(id, label).with_check(CheckState::Checkbox(
                    (layout == AppsLayout::List) == in_list,
                ))
            };
            let items = vec![
                MenuItem::header(tr!("view-content-as")),
                choice(AppsLayout::Grid, AppsLayout::GRID, tr!("view-grid")),
                choice(AppsLayout::List, AppsLayout::LIST, tr!("view-list")),
            ];
            rect()
                .position(Position::new_absolute().right(GLYPH_INSET).top(0.0))
                .height(Size::px(BAR))
                .main_align(Alignment::Center)
                .child(
                    MenuButton::system_image(tr!("view-content-as"), Symbol::Ellipsis, items)
                        .on_activate(move |id: String| {
                            let layout = match id == AppsLayout::LIST {
                                true => AppsLayout::List,
                                false => AppsLayout::Grid,
                            };
                            settings.write().apps_view = layout;
                            let mut chosen = session.chosen;
                            chosen.set(false);
                            if let Err(error) = config::store("haibara", "apps-view", id) {
                                eprintln!("the view of the apps is not kept: {error}");
                            }
                        }),
                )
        });
        let menu_room = match layout_menu {
            Some(_) => TEXT_INSET,
            None => 0.0,
        };
        let header = rect()
            .width(Size::fill())
            .height(Size::px(BAR))
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(0.0, menu_room, 0.0, 0.0))
                    .child(LabelCaret(field)),
            )
            .child(
                rect()
                    .position(
                        Position::new_absolute()
                            .left(GLYPH_INSET)
                            .top((BAR - GLYPH) / 2.0),
                    )
                    .child(glyph(view).color(palette.secondary_label)),
            )
            .maybe_child(completion)
            .maybe_child(field_icon)
            .maybe_child(layout_menu);
        let divider = rect()
            .width(Size::fill())
            .padding(Gaps::new_symmetric(0.0, HAIBARA_DIVIDER_INSET))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(1.0))
                    .background(color(palette.separator)),
            );
        let row = |index: usize, hit: &Hit| {
            let highlight = match (index == selected, chosen) {
                (false, _) => Highlight::None,
                (true, false) => Highlight::TopHit,
                (true, true) => Highlight::Chosen,
            };
            let (hit_now, typed, strip) = (hit.clone(), typed.clone(), strip.clone());
            Row {
                index,
                hit: hit.clone(),
                highlight,
                command_held,
                on_press: Callback::new(move |_| {
                    launch(&strip, &hit_now, &mut history, &typed);
                    session.close(&strip, HAIBARA_CLOSE_MS);
                }),
            }
            .into_element()
        };
        let body: Element = match view {
            View::Apps => AppsView {
                apps: grid.clone(),
                sections,
                selected: chosen.then_some(selected),
                category,
                present: present.to_vec(),
                list: in_list,
                on_open: Callback::new({
                    let strip = strip.clone();
                    move |app: DesktopApp| {
                        launch(&strip, &app_hit(app), &mut history, "");
                        session.close(&strip, HAIBARA_CLOSE_MS);
                    }
                }),
            }
            .into(),
            View::Files => {
                let (suggested, _) = offered.read().clone();
                let suggested: Vec<PathBuf> = suggested
                    .into_iter()
                    .filter(|path| file_grid.contains(path))
                    .collect();
                views::FilesView {
                    recents: file_grid[suggested.len()..].to_vec(),
                    suggested,
                    selected: chosen.then_some(selected),
                    kind: file_kind,
                    on_open: Callback::new({
                        let strip = strip.clone();
                        move |path: PathBuf| {
                            launch(&strip, &file_hit(&path), &mut history, "");
                            session.close(&strip, HAIBARA_CLOSE_MS);
                        }
                    }),
                }
                .into()
            }
            View::Actions => views::actions(&found, row, scroll).into(),
            View::Clipboard => views::clipboard(move |_| session.browse(View::Search)).into(),
            View::Search => {
                let rows = listed
                    .iter()
                    .enumerate()
                    .map(|(index, hit)| row(index, hit));
                rect()
                    .a11y_role(AccessibilityRole::List)
                    .width(Size::fill())
                    .height(Size::fill())
                    .padding(Gaps::new(HAIBARA_LIST_PADDING / 2.0, 0.0, 0.0, 0.0))
                    .opacity(rows_opacity)
                    .maybe_child((!chip_kinds.is_empty()).then(|| {
                        rect()
                            .direction(Direction::Horizontal)
                            .spacing(HAIBARA_DIVIDER_INSET / 2.0)
                            .padding(Gaps::new(
                                0.0,
                                HAIBARA_DIVIDER_INSET,
                                HAIBARA_DIVIDER_INSET,
                                HAIBARA_DIVIDER_INSET,
                            ))
                            .children(chip_kinds.iter().map(|&(kind, label)| {
                                let (mut tokens, mut scope_state) = (session.tokens, session.scope);
                                views::chip(label(), false, move |_| {
                                    tokens.set(vec![label().to_owned()]);
                                    scope_state.set(Scope::App(vec![kind]));
                                })
                                .into_element()
                            }))
                    }))
                    .child(ScrollView::new().scroll_position(scroll).children(rows))
                    .into()
            }
        };
        let glass = edge(rect(), dark)
            .a11y_role(AccessibilityRole::Dialog)
            .a11y_alt(tr!("haibara"))
            .width(Size::px(shown_width))
            .height(Size::px(shown_height))
            .corner_radius(continuous_corner(corner))
            .background(color(floating))
            .overflow(Overflow::Clip)
            .on_mouse_down(grab)
            .child(header)
            .maybe_child((!listed.is_empty() || wide).then_some(divider))
            .child(body);
        let buttons = BROWSED
            .into_iter()
            .map(|target| {
                let name = title(target);
                edge(rect(), dark)
                    .opacity(revealed)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(name)
                    .margin(Gaps::new(0.0, 0.0, 0.0, PITCH - BUTTON))
                    .width(Size::px(BUTTON))
                    .height(Size::px(BUTTON))
                    .corner_radius(BUTTON / 2.0)
                    .background(color(floating))
                    .center()
                    .on_press(move |_| session.browse(target))
                    .child(glyph(target).color(palette.secondary_label))
                    .help(name)
                    .into_element()
            })
            .collect::<Vec<_>>();
        let group = rect()
            .position(Position::new_absolute().left(x).top(y))
            .scale((zoom * stretch, zoom))
            .width(Size::px(group_width))
            .direction(Direction::Horizontal)
            .on_pointer_over(move |_| hovered.set(true))
            .on_pointer_out(move |_| hovered.set(false))
            .child(glass)
            .children(buttons.into_iter().filter(|_| revealed > 0.0));
        let looked = found
            .get(selected)
            .and_then(Hit::path)
            .filter(|_| view == View::Search && *session.looking.read());
        let grown = |length: f32, factor: f32| length * (factor - 1.0) / 2.0;
        let mut plates = vec![[
            (x - grown(shown_width, zoom * stretch)) as i32,
            (y - grown(shown_height, zoom)) as i32,
            (shown_width * zoom * stretch) as i32,
            (shown_height * zoom) as i32,
        ]];
        plates.extend((0..BROWSED.len()).filter(|_| revealed > 0.0).map(|index| {
            let left = x + shown_width + index as f32 * PITCH + PITCH - BUTTON;
            [left as i32, y as i32, BUTTON as i32, BUTTON as i32]
        }));
        let quick_look = looked.map(|path| {
            let top = (y + BAR + HAIBARA_LIST_PADDING + ROW)
                .min(screen_size.1 - HAIBARA_QUICK_LOOK_HEIGHT)
                .max(0.0);
            let left = (x + (group_width - HAIBARA_QUICK_LOOK_WIDTH) / 2.0)
                .clamp(0.0, (screen_size.0 - HAIBARA_QUICK_LOOK_WIDTH).max(0.0));
            plates.push([
                left as i32,
                top as i32,
                HAIBARA_QUICK_LOOK_WIDTH as i32,
                HAIBARA_QUICK_LOOK_HEIGHT as i32,
            ]);
            let mut looking = session.looking;
            rect()
                .position(Position::new_absolute().left(left).top(top))
                .layer(bk::prelude::Layer::Overlay)
                .child(views::quick_look(path, floating, move |_| {
                    looking.set(false)
                }))
        });
        if phase == Phase::Hidden || screen_size == (0.0, 0.0) {
            plates.clear();
        }
        let plate = ((corner * zoom) as u32, plates, opacity);
        if *last_plate.borrow() != plate {
            strip.plate(plate.0, &plate.1, plate.2);
            *last_plate.borrow_mut() = plate;
        }
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .opacity(opacity)
            .on_sized(move |event: Event<SizedEventData>| {
                if let Some(size) = covered_screen(event.area) {
                    screen.set_if_modified(size);
                }
            })
            .on_global_key_down(on_key_down)
            .on_global_key_up(on_key_up)
            .on_global_pointer_down(press)
            .on_global_pointer_move(move |event: Event<PointerEventData>| {
                if let Some((start, from)) = *drag.peek() {
                    let at = event.global_location();
                    let moved = (
                        from.0 + (at.x - start.0) as f32,
                        from.1 + (at.y - start.1) as f32,
                    );
                    spot.set(Some((
                        place::clamp(moved, (WIDTH, BAR), screen_size, dock),
                        screen_size,
                    )));
                }
            })
            .on_global_file_hover({
                let strip = strip.clone();
                move |event: Event<FileEventData>| {
                    let (left, top) = (event.cursor.x as f32 - x, event.cursor.y as f32 - y);
                    let inside =
                        (0.0..shown_width).contains(&left) && (0.0..shown_height).contains(&top);
                    if !inside {
                        session.close(&strip, HAIBARA_CLOSE_MS);
                    }
                }
            })
            .on_global_pointer_up(move |_| {
                let dragged = *drag.peek();
                if let Some((_, from)) = dragged {
                    drag.set(None);
                    if let Some(moved) = *spot.peek()
                        && moved.1 == screen_size
                        && moved.0 != from
                    {
                        place::save(moved);
                    }
                }
            })
            .maybe_child((phase != Phase::Hidden).then_some(group))
            .maybe_child(quick_look.filter(|_| phase != Phase::Hidden))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_returns_to_the_search_field_from_a_browsed_view_and_closes_apps() {
        assert!(escape_returns_to_search(View::Files));
        assert!(escape_returns_to_search(View::Actions));
        assert!(escape_returns_to_search(View::Clipboard));
        assert!(!escape_returns_to_search(View::Search));
        assert!(!escape_returns_to_search(View::Apps));
    }
}
