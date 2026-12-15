use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bk::views::search::{fold, word_start};

const KEPT_USES: usize = 64;
const KEPT_QUERIES: usize = 16;
const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    Prefix,
    WordStart,
    Contains,
    Content,
}

pub fn fit(name: &str, query: &str) -> Fit {
    let (name, query) = (fold(name), fold(query.trim()));
    if name.starts_with(&query) {
        Fit::Prefix
    } else if word_start(&name, &query) {
        Fit::WordStart
    } else if name.contains(&query) {
        Fit::Contains
    } else {
        Fit::Content
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Use {
    key: String,
    count: u32,
    last: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    uses: Vec<Use>,
    queries: Vec<String>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn file() -> Option<PathBuf> {
    Some(ctappearance::xdg::data_home()?.join("malaysia/haibara-history"))
}

impl History {
    pub fn load() -> Self {
        let text = file()
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        let mut history = Self::default();
        for line in text.lines() {
            let mut fields = line.splitn(4, '\t');
            match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some("use"), Some(count), Some(last), Some(key)) => {
                    if let (Ok(count), Ok(last)) = (count.parse(), last.parse()) {
                        history.uses.push(Use {
                            key: key.to_owned(),
                            count,
                            last,
                        });
                    }
                }
                (Some("query"), Some(query), None, None) => history.queries.push(query.to_owned()),
                _ => {}
            }
        }
        history.uses.truncate(KEPT_USES);
        history.queries.truncate(KEPT_QUERIES);
        history
    }

    pub fn save(&self) {
        let Some(file) = file() else { return };
        let uses = self
            .uses
            .iter()
            .map(|used| format!("use\t{}\t{}\t{}\n", used.count, used.last, used.key));
        let queries = self.queries.iter().map(|query| format!("query\t{query}\n"));
        let text: String = uses.chain(queries).collect();
        if let Err(error) = ctappearance::replace_file(&file, text.as_bytes(), 0o600) {
            eprintln!("the search history was not saved: {error}");
        }
    }

    pub fn remember(&mut self, key: &str, query: &str, at: u64) {
        let key = key.replace(['\t', '\n'], " ");
        let count = match self.uses.iter().position(|used| used.key == key) {
            Some(index) => self.uses.remove(index).count + 1,
            None => 1,
        };
        self.uses.insert(
            0,
            Use {
                key,
                count,
                last: at,
            },
        );
        self.uses.truncate(KEPT_USES);
        let query = query.trim().replace(['\t', '\n'], " ");
        if !query.is_empty() {
            self.queries.retain(|kept| *kept != query);
            self.queries.insert(0, query);
            self.queries.truncate(KEPT_QUERIES);
        }
    }

    pub fn boost(&self, key: &str, at: u64) -> u32 {
        self.uses
            .iter()
            .find(|used| used.key == key)
            .map_or(0, |used| {
                let age = at.saturating_sub(used.last);
                let fresh = match age {
                    age if age < DAY => 4,
                    age if age < 7 * DAY => 2,
                    _ => 0,
                };
                used.count.min(20) + fresh
            })
    }

    pub fn recent(&self) -> impl Iterator<Item = &str> {
        self.uses.iter().map(|used| used.key.as_str())
    }

    pub fn query(&self, back: usize) -> Option<&str> {
        self.queries.get(back).map(String::as_str)
    }
}

pub fn order<T>(hits: &mut [T], rank: impl Fn(&T) -> (Fit, u32, &str)) {
    hits.sort_by_cached_key(|hit| {
        let (fit, boost, title) = rank(hit);
        (
            fit,
            std::cmp::Reverse(boost),
            title.chars().count(),
            fold(title),
        )
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_beats_word_start_beats_inside_beats_content_and_use_reorders_within_a_fit() {
        let mut history = History::default();
        history.uses.push(Use {
            key: "Notas de Voz".into(),
            count: 3,
            last: 0,
        });
        let mut titles = [
            "Informe.pdf",
            "Mis notas",
            "Anotaciones",
            "Notas",
            "Notas de Voz",
        ];
        let at = DAY / 2;
        order(&mut titles, |title| {
            (fit(title, "notas"), history.boost(title, at), title)
        });
        assert_eq!(
            titles,
            [
                "Notas de Voz",
                "Notas",
                "Mis notas",
                "Anotaciones",
                "Informe.pdf"
            ]
        );
        assert_eq!(fit("Ñandú Árbol", "arbol"), Fit::WordStart);
    }

    #[test]
    fn history_keeps_the_latest_uses_and_queries_within_its_bounds() {
        let mut history = History::default();
        for index in 0..KEPT_USES + 10 {
            history.remember(&format!("app {index}"), &format!("q {index}"), index as u64);
        }
        history.remember("app 20", "q 20", 100);
        assert_eq!(history.uses.len(), KEPT_USES);
        assert_eq!(history.queries.len(), KEPT_QUERIES);
        assert_eq!(history.recent().next(), Some("app 20"));
        assert_eq!(history.boost("app 20", 100), 2 + 4);
        assert!(history.recent().all(|key| key != "app 9"));
        assert_eq!(history.query(0), Some("q 20"));
        assert_eq!(history.query(1), Some("q 73"));
        assert_eq!(history.query(KEPT_QUERIES), None);
    }
}
