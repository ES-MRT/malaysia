use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use bk::drag::{DragPayload, use_drag_source};
use bk::search::{Kind, MetadataItem, Query, escape};
use bk::style::{Palette, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{BODY, TITLE_2};
use freya_core::prelude::*;
use malaysia_config::Haibara;
use malaysia_design::{
    HAIBARA_APP_ICON as APP_ICON, HAIBARA_FILE_ICON as FILE_ICON, HAIBARA_ROW_HEIGHT as ROW,
    HAIBARA_ROW_INSET as ROW_INSET, HAIBARA_ROW_RADIUS as ROW_RADIUS, HAIBARA_SELECTION,
    HAIBARA_TITLE_INSET as TITLE_INSET, HAIBARA_TOP_HIT_DARK, HAIBARA_TOP_HIT_LIGHT,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use super::actions::{self, Action};
use super::calc;
use super::rank::{self, Fit, History};
use super::scope::FileKind;
use crate::apps::{App as DesktopApp, FUSHI, themed_icon};
use crate::localize::tr;

const SHOWN: usize = 40;

#[derive(Clone, PartialEq)]
pub enum Target {
    App(Box<DesktopApp>),
    File { path: PathBuf, folder: bool },
    Answer(String),
    Fushi(String),
    Action(Action),
}

impl Target {
    pub fn wanted(&self, settings: &Haibara) -> bool {
        match self {
            Target::App(_) => settings.apps,
            Target::File { folder: true, .. } => settings.folders,
            Target::File { .. } | Target::Fushi(_) => settings.files,
            Target::Answer(_) => settings.calculator,
            Target::Action(Action::Pane(_)) => settings.system_settings,
            Target::Action(_) => settings.actions,
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct Hit {
    pub title: String,
    pub subtitle: String,
    pub target: Target,
}

impl Hit {
    pub fn key(&self) -> Option<String> {
        match &self.target {
            Target::App(app) => Some(format!("app:{}", app.id)),
            Target::File { path, .. } => Some(format!("file:{}", path.display())),
            _ => None,
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.target {
            Target::File { path, .. } => Some(path),
            _ => None,
        }
    }
}

pub fn file_query(text: &str, kinds: &[FileKind], folder: Option<PathBuf>) -> Option<Query> {
    let mut clauses = word_clauses(text);
    let extensions: Vec<String> = kinds
        .iter()
        .flat_map(|kind| kind.extensions())
        .map(|extension| format!(r#"kMDItemFSName == "*.{extension}"c"#))
        .collect();
    if !extensions.is_empty() {
        clauses.push(format!("({})", extensions.join(" || ")));
    }
    let folders_only = kinds == [FileKind::Folder];
    if clauses.is_empty() && folder.is_none() && !folders_only {
        return None;
    }
    if clauses.is_empty() {
        clauses.push(r#"kMDItemFSName == "*""#.to_owned());
    }
    let mut query = Query::parse(&clauses.join(" && ")).ok()?;
    query.scope = folder;
    if folders_only {
        query.kinds = vec![Kind::Folder];
    }
    Some(query)
}

fn word_clauses(text: &str) -> Vec<String> {
    text.replace('"', "")
        .split_whitespace()
        .map(|word| {
            let word = escape(word);
            format!(r#"(kMDItemFSName == "*{word}*"cd || kMDItemTextContent == "{word}*"cdw)"#)
        })
        .collect()
}

pub fn gather(
    apps: &[DesktopApp],
    all_actions: &[Hit],
    files: &[MetadataItem],
    text: &str,
    apps_wanted: bool,
    history: &History,
    settings: &Haibara,
) -> Vec<Hit> {
    let text = text.trim();
    let at = rank::now();
    let shown_apps = apps
        .iter()
        .filter(|_| apps_wanted && !text.is_empty())
        .filter(|app| rank::fit(&app.name, text) != Fit::Content)
        .map(|app| Hit {
            title: app.name.clone(),
            subtitle: String::new(),
            target: Target::App(Box::new(app.clone())),
        });
    let found = files.iter().map(|item| {
        let hit = Hit {
            title: name(&item.path),
            subtitle: String::new(),
            target: Target::File {
                path: item.path.clone(),
                folder: item.kind == Kind::Folder,
            },
        };
        (hit, Some(item))
    });
    let shown_actions = all_actions.iter().filter(|hit| {
        apps_wanted && !text.is_empty() && rank::fit(&hit.title, text) != Fit::Content
    });
    let mut ranked: Vec<(Hit, Option<&MetadataItem>)> = shown_apps
        .chain(shown_actions.cloned())
        .map(|hit| (hit, None))
        .chain(found)
        .filter(|(hit, _)| hit.target.wanted(settings))
        .collect();
    rank::order(&mut ranked, |(hit, _)| {
        let boost = hit.key().map_or(0, |key| history.boost(&key, at));
        (rank::fit(&hit.title, text), boost, &hit.title)
    });
    ranked.truncate(SHOWN);
    let ranked = ranked.into_iter().map(|(hit, file)| match file {
        Some(file) => Hit {
            subtitle: subtitle(file),
            ..hit
        },
        None => hit,
    });
    let answer = calc::answer(text)
        .filter(|_| settings.calculator)
        .map(|answer| Hit {
            title: answer.clone(),
            subtitle: text.to_owned(),
            target: Target::Answer(answer),
        });
    let fushi = Hit {
        title: tr!("search-in-fushi").to_owned(),
        subtitle: String::new(),
        target: Target::Fushi(text.to_owned()),
    };
    answer
        .into_iter()
        .chain(ranked)
        .chain((!text.is_empty() || !files.is_empty()).then_some(fushi))
        .collect()
}

pub fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn subtitle(item: &MetadataItem) -> String {
    let folder = item.path.parent().map(name).unwrap_or_default();
    match item
        .modified
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
    {
        Some(age) => format!("{} · {folder}", ago(age.as_secs())),
        None => folder,
    }
}

pub fn ago(seconds: u64) -> String {
    let days = seconds / (24 * 60 * 60);
    match days {
        0 => tr!("today").to_owned(),
        1 => tr!("yesterday").to_owned(),
        days => tr!("days-ago", days = days),
    }
}

pub fn breadcrumb(path: &Path) -> String {
    path.parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|part| match part {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ▸ ")
}

const FILE_ICONS: &[(&[&str], &str)] = &[
    (&["pdf"], "application-pdf"),
    (
        &[
            "png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "bmp", "tiff",
        ],
        "image-x-generic",
    ),
    (
        &["mp3", "flac", "ogg", "opus", "wav", "m4a"],
        "audio-x-generic",
    ),
    (&["mp4", "mkv", "webm", "mov", "avi"], "video-x-generic"),
    (
        &["zip", "tar", "gz", "xz", "zst", "7z"],
        "package-x-generic",
    ),
    (&["odt", "doc", "docx", "rtf"], "x-office-document"),
    (&["ods", "xls", "xlsx", "csv"], "x-office-spreadsheet"),
    (&["odp", "ppt", "pptx"], "x-office-presentation"),
    (&["html", "htm"], "text-html"),
];

pub fn file_icon(path: &Path, folder: bool) -> Option<PathBuf> {
    if folder {
        return themed_icon("folder");
    }
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let name = FILE_ICONS
        .iter()
        .find(|(extensions, _)| extensions.contains(&extension.as_str()))
        .map_or("text-x-generic", |(_, name)| name);
    themed_icon(name)
}

pub fn icon_path(target: &Target) -> Option<PathBuf> {
    match target {
        Target::App(app) => app.picture(),
        Target::File { path, folder } => file_icon(path, *folder),
        Target::Answer(_) => themed_icon("accessories-calculator"),
        Target::Fushi(_) => DesktopApp::find(FUSHI).and_then(|app| app.icon()),
        Target::Action(Action::Desktop(app, _)) => app.icon(),
        Target::Action(Action::Pane(_)) => {
            DesktopApp::find(crate::apps::SETTINGS).and_then(|app| app.icon())
        }
        Target::Action(_) => None,
    }
}

pub fn icon(target: &Target, path: Option<&PathBuf>, size: f32) -> Element {
    match (target, path) {
        (Target::App(_), Some(path)) => Image::contents_of_file(path).size(size).app_icon().into(),
        (_, Some(path)) => Image::contents_of_file(path).size(size).into(),
        (Target::Action(action), None) => match actions::symbol(action) {
            Some(symbol) => shortcut_tile(symbol, size),
            None => Image::system(Symbol::Bolt).size(size / 2.0).into(),
        },
        (_, None) => Image::system(Symbol::Document).size(size / 2.0).into(),
    }
}

fn shortcut_tile(symbol: Symbol, size: f32) -> Element {
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(size / 4.0)
        .background(color(ctdesign::SETTINGS.tile_blue))
        .center()
        .child(
            Image::system(symbol)
                .size(size * 0.6)
                .color(Palette::current().on_accent),
        )
        .into()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Highlight {
    None,
    TopHit,
    Chosen,
}

#[derive(PartialEq)]
pub struct Row {
    pub hit: Hit,
    pub highlight: Highlight,
    pub command_held: bool,
    pub on_press: Callback<(), ()>,
}

impl Component for Row {
    fn render(&self) -> impl IntoElement {
        let target = self.hit.target.clone();
        let found = use_hook(|| Rc::new(icon_path(&target)));
        let drag = use_drag_source();
        let palette = Palette::current();
        let chosen = self.highlight == Highlight::Chosen;
        let (title_ink, subtitle_ink) = match chosen {
            true => (palette.on_accent, palette.on_accent),
            false => (palette.label, palette.secondary_label),
        };
        let fill = match self.highlight {
            Highlight::None => ctdesign::Rgba::TRANSPARENT,
            Highlight::TopHit if resolved().scheme.is_dark() => HAIBARA_TOP_HIT_DARK,
            Highlight::TopHit => HAIBARA_TOP_HIT_LIGHT,
            Highlight::Chosen if palette.accent == ctdesign::ACCENTS[0].light.control => {
                HAIBARA_SELECTION
            }
            Highlight::Chosen => palette.accent,
        };
        let revealing = self.command_held && self.highlight != Highlight::None;
        let (subtitle, icon_target, found) = match (revealing, self.hit.path()) {
            (true, Some(path)) => {
                let fushi = Target::Fushi(String::new());
                let found = Rc::new(icon_path(&fushi));
                (breadcrumb(path), fushi, found)
            }
            _ => (self.hit.subtitle.clone(), target, found),
        };
        let size = match icon_target {
            Target::App(_) => APP_ICON,
            _ => FILE_ICON,
        };
        let on_press = self.on_press.clone();
        let mut lines =
            rect()
                .width(Size::flex(1.0))
                .child(text(self.hit.title.clone(), TITLE_2, title_ink));
        if !subtitle.is_empty() {
            lines = lines.child(text(subtitle.clone(), BODY, subtitle_ink));
        }
        let action = (self.highlight != Highlight::None)
            .then(|| action(&self.hit.target))
            .flatten()
            .map(|(label, key)| {
                rect()
                    .direction(Direction::Horizontal)
                    .cross_align(Alignment::Center)
                    .spacing(6.0)
                    .child(text(label, BODY, subtitle_ink))
                    .child(
                        rect()
                            .padding(Gaps::new_symmetric(1.0, 5.0))
                            .corner_radius(4.0)
                            .background(color(palette.system_fill))
                            .child(text(key, BODY, subtitle_ink)),
                    )
            });
        let row = rect()
            .a11y_role(AccessibilityRole::ListItem)
            .a11y_alt(format!("{} {}", self.hit.title, subtitle))
            .width(Size::fill())
            .height(Size::px(ROW))
            .padding(Gaps::new_symmetric(0.0, ROW_INSET))
            .on_press(move |_| on_press.call(()))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .corner_radius(ROW_RADIUS)
                    .background(color(fill))
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new(0.0, ROW_INSET + 6.0, 0.0, 0.0))
                    .child(
                        rect()
                            .width(Size::px(TITLE_INSET - ROW_INSET))
                            .center()
                            .child(icon(&icon_target, (*found).as_ref(), size)),
                    )
                    .child(lines)
                    .maybe_child(action),
            );
        match self.hit.path().map(Path::to_path_buf) {
            Some(path) => drag.attach(row, move || DragPayload::Files(vec![path.clone()])),
            None => row,
        }
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.hit.key().unwrap_or_else(|| self.hit.title.clone()))
    }
}

fn action(target: &Target) -> Option<(String, String)> {
    match target {
        Target::App(app) => Some((tr!("search-in", name = app.name.as_str()), "⇥".into())),
        Target::File { path, folder: true } => {
            Some((tr!("search-in", name = name(path)), "⇥".into()))
        }
        Target::File { .. } => Some((
            tr!("show-in-fushi").to_owned(),
            bk::menu::format_shortcut("Super+R"),
        )),
        _ => None,
    }
}

pub fn completion(hit: &Hit, typed: &str) -> String {
    let verb = match &hit.target {
        Target::Answer(answer) => return format!("= {answer}"),
        Target::Fushi(_) => return format!("— {}", hit.title),
        Target::Action(_) => tr!("run"),
        _ => tr!("open"),
    };
    let typed_chars = typed.chars().count();
    let starts = bk::views::search::fold(&hit.title).starts_with(&bk::views::search::fold(typed));
    match starts {
        true => {
            let rest: String = hit.title.chars().skip(typed_chars).collect();
            format!("{rest} — {verb}")
        }
        false => format!("— {} — {verb}", hit.title),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_word_of_a_search_matches_a_name_or_the_content_on_its_own() {
        assert_eq!(
            word_clauses(r#" annual  "report" "#),
            [
                r#"(kMDItemFSName == "*annual*"cd || kMDItemTextContent == "annual*"cdw)"#,
                r#"(kMDItemFSName == "*report*"cd || kMDItemTextContent == "report*"cdw)"#,
            ]
        );
        assert!(word_clauses("   ").is_empty());
    }

    #[test]
    fn the_forty_best_come_in_rank_order_and_each_file_says_its_age_and_folder() {
        let aged = SystemTime::now().checked_sub(std::time::Duration::from_secs(49 * 60 * 60));
        let file = |path: &str, modified| MetadataItem {
            path: PathBuf::from(path),
            kind: Kind::File,
            size: 0,
            modified,
        };
        let mut files: Vec<MetadataItem> = (10..55)
            .rev()
            .map(|number| file(&format!("/home/ana/Viejas/nota {number}.txt"), aged))
            .collect();
        files.push(file("/home/ana/Mis notas.md", None));
        files.push(file("/home/ana/Docs/Nota.txt", None));
        let (history, settings) = (History::default(), Haibara::default());
        let action = Hit {
            title: "Nota".to_owned(),
            subtitle: "Atajos".to_owned(),
            target: Target::Action(Action::Wifi),
        };
        let hits = gather(&[], &[action], &files, "nota", true, &history, &settings);
        let kept = (10..48).map(|number| format!("nota {number}.txt"));
        let days_ago = format!("{} · Viejas", ago(2 * 24 * 60 * 60));
        assert_eq!((&*hits[0].title, &*hits[0].subtitle), ("Nota", "Atajos"));
        assert_eq!((&*hits[1].title, &*hits[1].subtitle), ("Nota.txt", "Docs"));
        for (hit, title) in hits[2..SHOWN].iter().zip(kept) {
            assert_eq!((&hit.title, &hit.subtitle), (&title, &days_ago));
        }
        assert!(matches!(hits[SHOWN].target, Target::Fushi(_)));
        assert_eq!(hits.len(), SHOWN + 1);
    }
}
