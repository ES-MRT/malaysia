use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::Alert;
use config::{OtherDesktops, domain_path};
use ctappearance::xdg;
use services::accounts::set_aside;

use crate::controls::{BLUE, keep, use_synced};
use crate::localize::tr;

pub const PAGE: &str = "accessibility-freedesktop";
const DOMAIN: &str = OtherDesktops::DOMAIN;
const GTK3_BUILT_IN: [&str; 3] = ["Adwaita", "HighContrast", "HighContrastInverse"];
const QT_BUILT_IN: [&str; 2] = ["Fusion", "Windows"];
const QT_PALETTES: &str = "malaysia/qt-palettes";

pub fn page() -> Pane {
    let stored = use_watched(|| vec![domain_path(DOMAIN)], OtherDesktops::load);
    let config = stored.read().clone();
    let own = config.own_themes;
    let unified = use_synced(!config.icon_pack.is_empty(), |on: bool| {
        keep(DOMAIN, "icon-pack", if on { "Adwaita" } else { "" })
    });
    let choice = |key, title, current: &str, disabled| ThemeChoice {
        key,
        title,
        current: current.to_owned(),
        disabled,
    };
    let firefox = use_synced(config.firefox_traffic_lights, |on: bool| {
        keep(DOMAIN, "firefox-traffic-lights", on)
    });
    let firefox_menu = use_synced(config.firefox_global_menu, |on: bool| {
        keep(DOMAIN, "firefox-global-menu", on)
    });

    let mut icons = Section::titled(tr!("icons")).row(
        Row::new(tr!("unify-icons"))
            .detail(tr!("unify-icons-detail"))
            .control(Switch::new(tr!("unify-icons"), unified).size(ControlSize::Mini)),
    );
    if *unified.read() {
        icons = icons.row(Row::new(tr!("icon-pack")).control(choice(
            "icon-pack",
            tr!("icon-pack"),
            or(&config.icon_pack, "Adwaita"),
            false,
        )));
    }
    let has_gtk4_css = gtk4_css().is_file();
    let gtk = Section::titled(tr!("gtk-section"))
        .row(Row::new(tr!("gtk3-theme")).control(choice(
            "gtk3-theme",
            tr!("gtk3-theme"),
            or(&config.gtk3_theme, "Adwaita"),
            !own,
        )))
        .row(
            Row::new(tr!("gtk4-css")).control(
                HStack::new()
                    .spacing(ctdesign::SPACE_2)
                    .maybe_child(has_gtk4_css.then(|| {
                        Button::new(tr!("remove"))
                            .disabled(!own)
                            .on_press(|_| report(take_away(&gtk4_css())))
                    }))
                    .child(
                        Button::new(tr!("import"))
                            .disabled(!own)
                            .on_press(|_| pick(tr!("gtk4-css"), import_gtk4_css)),
                    ),
            ),
        )
        .row(
            Row::new(tr!("themes-folder"))
                .control(Button::new(tr!("open")).on_press(|_| open_themes_folder())),
        );
    let mut qt = Section::titled(tr!("qt-section"))
        .row(Row::new(tr!("qt-style")).control(choice(
            "qt-style",
            tr!("qt-style"),
            or(&config.qt_style, "Fusion"),
            !own,
        )))
        .row(
            Row::new(tr!("qt-palette")).control(
                HStack::new()
                    .spacing(ctdesign::SPACE_2)
                    .child(choice(
                        "qt-palette",
                        tr!("qt-palette"),
                        &config.qt_palette,
                        !own,
                    ))
                    .child(
                        Button::new(tr!("import"))
                            .disabled(!own)
                            .on_press(|_| pick(tr!("qt-palette"), import_palette)),
                    ),
            ),
        );
    if !*unified.read() {
        qt = qt.row(Row::new(tr!("icons")).control(choice(
            "qt-icons",
            tr!("icons"),
            &config.qt_icons,
            !own,
        )));
    }
    let mut form = Form::new()
        .section(Section::new().row(Row::new(tr!("own-themes")).control(OwnThemes { on: own })))
        .section(icons)
        .section(gtk)
        .section(qt)
        .section(
            Section::titled(tr!("firefox"))
                .row(
                    Row::toggle(tr!("firefox-traffic-lights"), firefox)
                        .detail(tr!("firefox-traffic-lights-detail")),
                )
                .row(
                    Row::toggle(tr!("firefox-global-menu"), firefox_menu)
                        .detail(tr!("firefox-global-menu-detail")),
                ),
        );
    if own {
        form = form.section(
            Section::new().row(Row::destructive(tr!("back-to-malaysia"), |_| {
                report(back_to_malaysia())
            })),
        );
    }
    Pane::new(PAGE, tr!("freedesktop"), Symbol::Accessibility, BLUE, form)
}

#[derive(PartialEq)]
struct OwnThemes {
    on: bool,
}

impl Component for OwnThemes {
    fn render(&self) -> impl IntoElement {
        let confirming = use_state(|| false);
        let shown = use_synced(self.on, move |on: bool| match on {
            true => {
                let mut confirming = confirming;
                confirming.set(true);
                Ok(())
            }
            false => keep(DOMAIN, "own-themes", false),
        });
        rect()
            .child(Switch::new(tr!("own-themes"), shown).size(ControlSize::Mini))
            .alert(confirming, || {
                Alert::new(tr!("own-themes-confirm-title"), tr!("own-themes-confirm"))
                    .confirm(tr!("own-themes-confirm-ok"), |_| {
                        report(keep(DOMAIN, "own-themes", true))
                    })
            })
    }
}

fn offered(key: &str) -> Vec<(String, String)> {
    let first = |name: &str| std::iter::once((name.to_owned(), String::new()));
    match key {
        "icon-pack" => named(&icon_themes()),
        "gtk3-theme" => named(&gtk3_themes()),
        "qt-style" => named(&qt_styles()),
        "qt-palette" => first(tr!("qt-palette-style"))
            .chain(qt_palettes().into_iter().map(|path| {
                let path = path.display().to_string();
                (stem(&path), path)
            }))
            .collect(),
        _ => first(tr!("qt-icons-default"))
            .chain(named(&icon_themes()))
            .collect(),
    }
}

#[derive(PartialEq)]
struct ThemeChoice {
    key: &'static str,
    title: &'static str,
    current: String,
    disabled: bool,
}

impl Component for ThemeChoice {
    fn render(&self) -> impl IntoElement {
        let (key, current) = (self.key, &self.current);
        let mut items = use_hook(|| offered(key));
        let known = |(_, value): &(String, String)| value.eq_ignore_ascii_case(current);
        let selected = items.iter().position(known).unwrap_or_else(|| {
            items.push((stem(current), current.clone()));
            items.len() - 1
        });
        let labels: Vec<String> = items.iter().map(|(label, _)| label.clone()).collect();
        let selection = use_synced(selected, move |index: usize| {
            keep(DOMAIN, key, items[index].1.clone())
        });
        labels
            .into_iter()
            .fold(PopUpButton::new(self.title, selection), PopUpButton::item)
            .disabled(self.disabled)
    }
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if value.is_empty() { default } else { value }
}

fn named(names: &[String]) -> Vec<(String, String)> {
    names
        .iter()
        .map(|name| (name.clone(), name.clone()))
        .collect()
}

fn stem(path: &str) -> String {
    Path::new(path).file_stem().map_or_else(
        || path.to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

fn report(result: io::Result<()>) {
    if let Err(error) = result {
        eprintln!("freedesktop options: {error}");
    }
}

fn pick(title: &'static str, import: fn(PathBuf) -> io::Result<()>) {
    spawn(async move {
        if let Some(file) = bk::portal::open_files(title, false, false)
            .await
            .and_then(|files| files.into_iter().next())
        {
            report(import(file));
        }
    });
}

fn data_folders(sub: &str, legacy: &str) -> Vec<PathBuf> {
    xdg::data_home()
        .map(|dir| dir.join(sub))
        .into_iter()
        .chain(xdg::home().map(|home| home.join(legacy)))
        .chain(xdg::data_dirs().into_iter().map(|dir| dir.join(sub)))
        .collect()
}

fn entries(dirs: &[PathBuf], keep: impl Fn(&Path) -> bool) -> Vec<String> {
    let mut names: Vec<String> = dirs
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| keep(path))
        .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
        .collect();
    sort_unique(&mut names);
    names
}

fn sort_unique(names: &mut Vec<String>) {
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
}

fn gtk3_themes() -> Vec<String> {
    let mut names = entries(&data_folders("themes", ".themes"), |path| {
        path.join("gtk-3.0/gtk.css").is_file()
            && !path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("Malaysia"))
    });
    names.extend(GTK3_BUILT_IN.map(str::to_string));
    sort_unique(&mut names);
    names
}

fn icon_themes() -> Vec<String> {
    entries(&data_folders("icons", ".icons"), |path| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name != "hicolor"
            && name != "default"
            && !name.starts_with("Malaysia")
            && fs::read_to_string(path.join("index.theme")).is_ok_and(|index| {
                index.lines().any(|line| line.starts_with("Directories="))
                    && !index.lines().any(|line| line.trim() == "Hidden=true")
            })
    })
}

fn qt_styles() -> Vec<String> {
    let plugins = std::env::var_os("QT_PLUGIN_PATH")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .chain([PathBuf::from("/run/current-system/sw/lib/qt-6/plugins")])
        .map(|dir| dir.join("styles"))
        .collect::<Vec<_>>();
    let mut names: Vec<String> = entries(&plugins, |path| {
        path.extension().is_some_and(|extension| extension == "so")
    })
    .into_iter()
    .filter_map(|file| {
        let key = file.strip_prefix("lib")?.strip_suffix(".so")?;
        let key = key.trim_end_matches(char::is_numeric);
        let mut letters = key.chars();
        Some(letters.next()?.to_uppercase().chain(letters).collect())
    })
    .collect();
    names.extend(QT_BUILT_IN.map(str::to_string));
    sort_unique(&mut names);
    names
}

fn qt_palettes() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = xdg::data_home()
        .into_iter()
        .chain(xdg::data_dirs())
        .map(|dir| dir.join(QT_PALETTES))
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "conf")
        })
        .collect();
    found.sort_by_key(|path| path.file_stem().map(|stem| stem.to_ascii_lowercase()));
    found.dedup_by(|a, b| a.file_stem() == b.file_stem());
    found
}

fn config_file(parts: &str) -> PathBuf {
    xdg::config_home().unwrap_or_default().join(parts)
}

fn gtk4_css() -> PathBuf {
    config_file("gtk-4.0/gtk.css")
}

fn not_a_link(file: &Path) -> io::Result<()> {
    match file.is_symlink() {
        true => Err(io::Error::other(format!(
            "{} is a symbolic link; Settings leaves it alone",
            file.display()
        ))),
        false => Ok(()),
    }
}

fn before_imports(sheet: &Path) -> PathBuf {
    sheet.with_added_extension("bak")
}

fn take_away(sheet: &Path) -> io::Result<()> {
    not_a_link(sheet)?;
    let before = before_imports(sheet);
    if !before.exists() {
        fs::write(&before, "")?;
    }
    set_aside(sheet)?;
    match fs::metadata(&before)?.len() {
        0 => fs::remove_file(before),
        _ => fs::rename(before, sheet),
    }
}

fn import_gtk4_css(file: PathBuf) -> io::Result<()> {
    replace_sheet(&gtk4_css(), &fs::read(file)?)
}

fn replace_sheet(css: &Path, sheet: &[u8]) -> io::Result<()> {
    not_a_link(css)?;
    fs::create_dir_all(css.parent().unwrap_or(Path::new("/")))?;
    let before = before_imports(css);
    match (before.exists(), css.exists()) {
        (true, true) => set_aside(css)?,
        (true, false) => {}
        (false, true) => fs::rename(css, before)?,
        (false, false) => fs::write(before, "")?,
    }
    fs::write(css, sheet)
}

fn import_palette(file: PathBuf) -> io::Result<()> {
    let colors = xdg::data_home().unwrap_or_default().join(QT_PALETTES);
    fs::create_dir_all(&colors)?;
    let target = colors.join(file.file_name().unwrap_or_default());
    if file != target {
        fs::copy(&file, &target)?;
    }
    keep(DOMAIN, "qt-palette", target.display().to_string())
}

fn open_themes_folder() {
    let Some(folder) = xdg::data_home().map(|dir| dir.join("themes")) else {
        return;
    };
    report(fs::create_dir_all(&folder));
    spawn(bk::portal::open_file(folder, false));
}

fn back_to_malaysia() -> io::Result<()> {
    for key in [
        "icon-pack",
        "gtk3-theme",
        "qt-style",
        "qt-palette",
        "qt-icons",
    ] {
        keep(DOMAIN, key, "")?;
    }
    keep(DOMAIN, "own-themes", false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REMOVE: &str = "";

    fn left_after(steps: &[&str]) -> Option<String> {
        let folder = std::env::temp_dir().join(format!("malaysia-sheets-{}", std::process::id()));
        let css = folder.join("gtk.css");
        fs::create_dir_all(&folder).unwrap();
        for step in steps {
            match *step {
                REMOVE => take_away(&css),
                "own" | "old" => fs::write(&css, step),
                sheet => replace_sheet(&css, sheet.as_bytes()),
            }
            .unwrap();
        }
        let left = fs::read_to_string(&css).ok();
        let kept: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        fs::remove_dir_all(folder).unwrap();
        assert!(
            steps
                .iter()
                .all(|step| *step == REMOVE || kept.iter().any(|sheet| sheet == step))
        );
        left
    }

    #[test]
    fn removing_gives_back_the_sheet_from_before_the_imports_and_no_order_loses_one() {
        let own = Some("own".to_owned());
        assert_eq!(left_after(&["own", "first", "second", REMOVE]), own);
        assert_eq!(left_after(&["own", "first", REMOVE, "second", REMOVE]), own);
        assert_eq!(left_after(&["old", REMOVE, "own", "first", REMOVE]), own);
        assert_eq!(left_after(&["own", "first", REMOVE, REMOVE]), None);
        assert_eq!(left_after(&["first", REMOVE]), None);
        assert_eq!(left_after(&["first", "second", REMOVE]), None);
        assert_eq!(left_after(&["first", REMOVE, "second", REMOVE]), None);
    }
}
