use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use ctappearance::{config_dir, replace_file};
use toml::{Table, Value};

const EXTENSION: &str = ".domain";

#[derive(Default)]
pub struct Domains(BTreeMap<String, Table>);

pub fn valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && !domain.starts_with('.')
        && domain
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "._-".contains(character))
}

pub fn key_path(key: &str) -> Option<Vec<String>> {
    let mut table: Table = format!("{key} = 0").parse().ok()?;
    let mut path = Vec::new();
    loop {
        let (name, value) = table.into_iter().next()?;
        path.push(name);
        match value {
            Value::Table(inner) => table = inner,
            _ => return Some(path),
        }
    }
}

pub fn parse_value(literal: &str) -> Option<Value> {
    let mut table: Table = format!("value = {literal}").parse().ok()?;
    table.remove("value")
}

fn path_of(domain: &str) -> PathBuf {
    config_dir().join(format!("{domain}{EXTENSION}"))
}

fn read_file(domain: &str) -> io::Result<Table> {
    match std::fs::read_to_string(path_of(domain)) {
        Ok(text) => text.parse().map_err(io::Error::other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Table::new()),
        Err(error) => Err(error),
    }
}

pub fn changed_keys(old: &Table, new: &Table) -> Vec<String> {
    old.keys()
        .chain(new.keys())
        .filter(|key| old.get(*key) != new.get(*key))
        .fold(Vec::new(), |mut keys, key| {
            if !keys.contains(key) {
                keys.push(key.clone());
            }
            keys
        })
}

fn set(table: &mut Table, path: &[String], value: Option<Value>) {
    let Some((key, parents)) = path.split_last() else {
        return;
    };
    let mut table = table;
    for parent in parents {
        let entry = table
            .entry(parent.as_str())
            .or_insert_with(|| Table::new().into());
        if !entry.is_table() {
            *entry = Table::new().into();
        }
        let Some(child) = entry.as_table_mut() else {
            return;
        };
        table = child;
    }
    match value {
        Some(value) => table.insert(key.clone(), value),
        None => table.remove(key),
    };
}

impl Domains {
    pub fn load() -> Self {
        let Ok(entries) = std::fs::read_dir(config_dir()) else {
            return Self::default();
        };
        let mut domains = Self::default();
        for entry in entries.flatten() {
            if let Some(domain) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(EXTENSION))
                && valid_domain(domain)
            {
                domains.reload(domain);
            }
        }
        domains
    }

    pub fn names(&self) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    pub fn text(&self, domain: &str) -> String {
        self.0.get(domain).map(Table::to_string).unwrap_or_default()
    }

    pub fn reload_all(&mut self) -> Vec<(String, Vec<String>)> {
        let mut names = self.names();
        names.extend(Self::load().names());
        names.sort();
        names.dedup();
        names
            .into_iter()
            .map(|domain| {
                let keys = self.reload(&domain);
                (domain, keys)
            })
            .filter(|(_, keys)| !keys.is_empty())
            .collect()
    }

    pub fn reload(&mut self, domain: &str) -> Vec<String> {
        let table = match read_file(domain) {
            Ok(table) => table,
            Err(error) => {
                tracing::warn!(domain, %error, "the hand edit is not read; the last values stay");
                return Vec::new();
            }
        };
        let keys = changed_keys(self.0.get(domain).unwrap_or(&Table::new()), &table);
        self.keep(domain, table);
        keys
    }

    pub fn change(
        &mut self,
        domain: &str,
        path: &[String],
        value: Option<Value>,
    ) -> io::Result<Vec<String>> {
        let mut table = read_file(domain)?;
        let on_disk = table.clone();
        set(&mut table, path, value);
        if table != on_disk {
            replace_file(&path_of(domain), table.to_string().as_bytes(), 0o644)?;
        }
        let keys = changed_keys(self.0.get(domain).unwrap_or(&Table::new()), &table);
        self.keep(domain, table);
        Ok(keys)
    }

    fn keep(&mut self, domain: &str, table: Table) {
        if table.is_empty() && !path_of(domain).exists() {
            self.0.remove(domain);
        } else {
            self.0.insert(domain.to_owned(), table);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dotted_or_quoted_key_names_a_path_into_nested_tables() {
        assert_eq!(key_path("previews"), Some(vec!["previews".into()]));
        assert_eq!(
            key_path(r#"apps."org.malaysia.Fushi".sound"#),
            Some(vec![
                "apps".into(),
                "org.malaysia.Fushi".into(),
                "sound".into()
            ])
        );
        assert_eq!(key_path("a = b"), None);
    }

    #[test]
    fn a_domain_name_never_leaves_the_folder() {
        assert!(valid_domain("org.malaysia.Fushi"));
        assert!(valid_domain("appearance"));
        for bad in ["", "../x", ".hidden", "a/b", "a b"] {
            assert!(!valid_domain(bad), "{bad}");
        }
    }

    #[test]
    fn only_the_top_level_keys_whose_values_differ_are_reported() {
        let old: Table = "a = 1\nb = 2\n[t]\nx = 1".parse().unwrap();
        let new: Table = "a = 1\nc = 3\n[t]\nx = 2".parse().unwrap();
        assert_eq!(changed_keys(&old, &new), ["b", "t", "c"]);
        assert!(changed_keys(&old, &old).is_empty());
    }

    #[test]
    fn setting_a_nested_path_keeps_its_siblings() {
        let mut table: Table = "[t]\nx = 1".parse().unwrap();
        set(&mut table, &["t".into(), "y".into()], Some(2.into()));
        assert_eq!(table.to_string(), "[t]\nx = 1\ny = 2\n");
        set(&mut table, &["t".into(), "x".into()], None);
        assert_eq!(table.to_string(), "[t]\ny = 2\n");
    }
}
