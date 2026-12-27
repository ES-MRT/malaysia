use std::path::PathBuf;

use bk::views::search::fold;
use config::Keyboard;

const RULES: &str = "rules/evdev.lst";
const XKB_FOLDERS: [&str; 3] = [
    "/usr/share/X11/xkb",
    "/run/current-system/sw/share/X11/xkb",
    "/etc/X11/xkb",
];
const CUSTOM_LAYOUT: &str = "custom";

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
}

pub fn known() -> Vec<Source> {
    let rules = std::env::var_os("XKB_CONFIG_ROOT")
        .map(PathBuf::from)
        .into_iter()
        .chain(XKB_FOLDERS.iter().map(PathBuf::from))
        .find_map(|folder| std::fs::read_to_string(folder.join(RULES)).ok())
        .unwrap_or_default();
    let mut sources = listed(&rules);
    sources.sort_by_cached_key(|source| fold(&source.name));
    sources
}

fn listed(rules: &str) -> Vec<Source> {
    let mut section = "";
    rules
        .lines()
        .filter_map(|line| {
            if let Some(title) = line.strip_prefix("! ") {
                section = title.trim();
                return None;
            }
            let (id, name) = line.trim().split_once(char::is_whitespace)?;
            let name = name.trim();
            match section {
                "layout" if id != CUSTOM_LAYOUT => Some(Source {
                    id: id.to_owned(),
                    name: name.to_owned(),
                }),
                "variant" => {
                    let (layout, name) = name.split_once(": ")?;
                    Some(Source {
                        id: format!("{layout}({id})"),
                        name: name.to_owned(),
                    })
                }
                _ => None,
            }
        })
        .collect()
}

pub fn in_use(settings: &Keyboard) -> Vec<String> {
    if !settings.input_sources.is_empty() {
        return settings.input_sources.clone();
    }
    let layout = std::env::var("XKB_DEFAULT_LAYOUT").unwrap_or_default();
    let variant = std::env::var("XKB_DEFAULT_VARIANT").unwrap_or_default();
    let mut variants = variant.split(',');
    match layout.is_empty() {
        true => vec!["us".to_owned()],
        false => layout
            .split(',')
            .map(|layout| match variants.next() {
                Some(variant) if !variant.is_empty() => format!("{layout}({variant})"),
                _ => layout.to_owned(),
            })
            .collect(),
    }
}

pub fn name_of(id: &str, sources: &[Source]) -> String {
    sources
        .iter()
        .find(|source| source.id == id)
        .map_or_else(|| id.to_owned(), |source| source.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_and_their_variants_are_listed_by_the_name_the_keymap_takes() {
        let rules = "! model\n  pc105           Generic 105-key PC\n\n! layout\n  custom          A user-defined custom Layout\n  us              English (US)\n\n! variant\n  intl            us: English (US, intl., with dead keys)\n\n! option\n  caps:none            Caps Lock is disabled\n";
        let of = |id: &str, name: &str| Source {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        assert_eq!(
            listed(rules),
            [
                of("us", "English (US)"),
                of("us(intl)", "English (US, intl., with dead keys)"),
            ]
        );
    }
}
