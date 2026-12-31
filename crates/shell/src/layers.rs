use std::fs;
use std::path::Path;

const SHARED: [&[&str]; 7] = [
    &["base"],
    &["orders"],
    &["look", "feeds"],
    &["status"],
    &["player"],
    &["cards"],
    &["edit"],
];

fn rank(module: &str) -> Option<usize> {
    let name = module.strip_prefix("shared::")?;
    SHARED.iter().position(|layer| layer.contains(&name))
}

fn may_use(own: &str, used: &str) -> bool {
    match (rank(own), rank(used)) {
        _ if own == used || used == "localize" => true,
        (Some(own), Some(used)) => used < own,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => (own, used) == ("menubar", "control_center"),
    }
}

fn branches(path: &str) -> Vec<&str> {
    let Some(group) = path.strip_prefix('{') else {
        return vec![path];
    };
    let (mut depth, mut start, mut found) = (0, 0, Vec::new());
    for (at, character) in group.char_indices() {
        match character {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            ',' | '}' if depth == 0 => {
                found.push(group[start..at].trim());
                start = at + 1;
                if character == '}' {
                    break;
                }
            }
            _ => {}
        }
    }
    found
}

fn first_name(path: &str) -> &str {
    let end = path.find(|character: char| !character.is_alphanumeric() && character != '_');
    &path[..end.unwrap_or(path.len())]
}

fn modules_used(code: &str) -> Vec<String> {
    code.split("crate::")
        .skip(1)
        .flat_map(branches)
        .flat_map(|branch| match branch.strip_prefix("shared::") {
            Some(inside) => branches(inside)
                .into_iter()
                .map(|inside| format!("shared::{}", first_name(inside)))
                .collect(),
            None => vec![first_name(branch).to_owned()],
        })
        .filter(|module| !module.is_empty() && module != "shared::")
        .collect()
}

fn module_of(file: &Path) -> String {
    let file = file.with_extension("");
    let mut names = file.iter().map(|name| name.to_string_lossy());
    match (names.next(), names.next()) {
        (Some(part), Some(layer)) if part == "shared" => format!("shared::{layer}"),
        (part, _) => part.unwrap_or_default().into_owned(),
    }
}

fn wrong_links(folder: &Path, root: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap().flatten();
    entries
        .flat_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                return wrong_links(&path, root);
            }
            let file = path.strip_prefix(root).unwrap();
            let own = module_of(file);
            if path.extension().is_none_or(|kind| kind != "rs")
                || ["main", "layers", "shared::mod"].contains(&own.as_str())
            {
                return Vec::new();
            }
            modules_used(&fs::read_to_string(&path).unwrap())
                .into_iter()
                .filter(|used| !may_use(&own, used))
                .map(|used| format!("{} uses {used}", file.display()))
                .collect()
        })
        .collect()
}

#[test]
fn a_part_uses_only_what_is_shared_and_a_shared_layer_only_those_below_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    assert_eq!(wrong_links(&root, &root), Vec::<String>::new());
}

#[test]
fn an_import_with_groups_names_every_module_it_uses() {
    let code =
        "use crate::{localize::tr, shared::{base::{bus, pam}, orders}};\ncrate::dock::run();";
    assert_eq!(
        modules_used(code),
        ["localize", "shared::base", "shared::orders", "dock"]
    );
}

#[test]
fn only_the_menu_bar_opens_control_center_and_nothing_shared_looks_up() {
    assert!(may_use("menubar", "control_center"));
    assert!(!may_use("widgets", "control_center"));
    assert!(!may_use("dock", "menubar"));
    assert!(may_use("shared::edit", "shared::cards"));
    assert!(!may_use("shared::cards", "shared::edit"));
    assert!(!may_use("shared::look", "shared::feeds"));
    assert!(!may_use("shared::status", "menubar"));
    assert!(!may_use("dock", "shared::unknown"));
}
