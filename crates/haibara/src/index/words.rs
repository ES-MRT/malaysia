use std::collections::{HashMap, HashSet};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::fold::fold;
use super::format::{Reader, put, unzigzag, zigzag};
use super::volume::Volume;

const MAGIC: &[u8; 8] = b"MALAYTXT";
const VERSION: u32 = 2;
const HEADER: usize = 8 + 4 + 4;
pub const MAX_WORDS_PER_FILE: usize = 20_000;
pub const MAX_PAIRS: usize = 8_000_000;
const MAX_DICTIONARY: usize = 4_000_000;
const MAX_WORD: usize = 48;
const STRIKES_TO_QUARANTINE: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub stamp: i64,
    pub size: u64,
}

#[derive(Debug)]
struct File {
    seen: Seen,
    words: Box<[u32]>,
}

#[derive(Debug, Default)]
pub struct Words {
    ids: HashMap<Box<str>, u32>,
    files: HashMap<u32, File>,
    strikes: HashMap<u32, (Seen, u8)>,
    pairs: usize,
}

pub fn tokens(text: &str) -> Vec<String> {
    let folded = fold(text);
    let mut seen = HashSet::new();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| {
            word.len() <= MAX_WORD && (word.chars().nth(1).is_some() || !word.is_ascii())
        })
        .filter(|word| seen.insert(*word))
        .take(MAX_WORDS_PER_FILE)
        .map(str::to_owned)
        .collect()
}

impl Words {
    pub fn files(&self) -> usize {
        self.files.len()
    }

    pub fn quarantined(&self) -> usize {
        self.strikes
            .values()
            .filter(|(_, count)| *count >= STRIKES_TO_QUARANTINE)
            .count()
    }

    pub fn bytes(&self) -> usize {
        self.pairs * 4
            + self.files.len() * 48
            + self.ids.keys().map(|word| word.len() + 40).sum::<usize>()
    }

    pub fn needs(&self, id: u32, seen: Seen) -> bool {
        self.files.get(&id).is_none_or(|file| file.seen != seen)
            && self
                .strikes
                .get(&id)
                .is_none_or(|(struck, count)| *struck != seen || *count < STRIKES_TO_QUARANTINE)
    }

    pub fn set(&mut self, id: u32, seen: Seen, words: &[String]) -> bool {
        self.remove(id);
        if self.ids.len() + words.len() > MAX_DICTIONARY {
            self.compact();
        }
        if self.pairs + words.len() > MAX_PAIRS || self.ids.len() + words.len() > MAX_DICTIONARY {
            return false;
        }
        let mut ids: Vec<u32> = words
            .iter()
            .map(|word| {
                let next = self.ids.len() as u32;
                *self.ids.entry(word.as_str().into()).or_insert(next)
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        self.pairs += ids.len();
        self.files.insert(
            id,
            File {
                seen,
                words: ids.into(),
            },
        );
        true
    }

    fn compact(&mut self) {
        let mut renumbered: HashMap<u32, u32> = HashMap::new();
        for file in self.files.values_mut() {
            for word in &mut file.words {
                let next = renumbered.len() as u32;
                *word = *renumbered.entry(*word).or_insert(next);
            }
            file.words.sort_unstable();
        }
        self.ids = std::mem::take(&mut self.ids)
            .into_iter()
            .filter_map(|(word, id)| Some((word, *renumbered.get(&id)?)))
            .collect();
    }

    pub fn strike(&mut self, id: u32, seen: Seen) {
        let strike = self.strikes.entry(id).or_insert((seen, 0));
        if strike.0 != seen {
            *strike = (seen, 0);
        }
        strike.1 = strike.1.saturating_add(1);
    }

    pub fn retain(&mut self, alive: impl Fn(u32) -> bool) {
        self.strikes.retain(|&id, _| alive(id));
        let dead: Vec<u32> = self
            .files
            .keys()
            .copied()
            .filter(|&id| !alive(id))
            .collect();
        for id in dead {
            self.remove(id);
        }
    }

    fn remove(&mut self, id: u32) {
        if let Some(file) = self.files.remove(&id) {
            self.pairs -= file.words.len();
        }
        self.strikes.remove(&id);
    }

    pub fn files_with(&self, wanted: impl Fn(&str) -> bool) -> HashSet<u32> {
        let mut matching = vec![false; self.ids.len()];
        let mut any = false;
        for (word, &id) in &self.ids {
            if wanted(word) {
                matching[id as usize] = true;
                any = true;
            }
        }
        if !any {
            return HashSet::new();
        }
        self.files
            .iter()
            .filter(|(_, file)| file.words.iter().any(|&word| matching[word as usize]))
            .map(|(&id, _)| id)
            .collect()
    }

    pub fn encode(&self, volume: &Volume) -> Vec<u8> {
        let mut renumbered: HashMap<u32, u32> = HashMap::new();
        let mut dictionary: Vec<&str> = Vec::new();
        let by_id: HashMap<u32, &str> = self.ids.iter().map(|(word, &id)| (id, &**word)).collect();
        let mut files = Vec::new();
        for (&id, file) in &self.files {
            if !volume.alive(id) {
                continue;
            }
            let mut words: Vec<u32> = file
                .words
                .iter()
                .map(|word| {
                    *renumbered.entry(*word).or_insert_with(|| {
                        dictionary.push(by_id[word]);
                        dictionary.len() as u32 - 1
                    })
                })
                .collect();
            words.sort_unstable();
            files.push((id, file.seen, words));
        }
        let mut body = Vec::new();
        put(&mut body, dictionary.len() as u64);
        for word in &dictionary {
            put(&mut body, word.len() as u64);
            body.extend_from_slice(word.as_bytes());
        }
        let put_seen = |body: &mut Vec<u8>, id: u32, seen: Seen| {
            let path = volume.path(Path::new(""), id);
            let path = path.as_os_str().as_bytes();
            put(body, path.len() as u64);
            body.extend_from_slice(path);
            put(body, zigzag(seen.stamp));
            put(body, seen.size);
        };
        put(&mut body, files.len() as u64);
        for (id, seen, words) in files {
            put_seen(&mut body, id, seen);
            put(&mut body, words.len() as u64);
            let mut last = 0;
            for word in words {
                put(&mut body, u64::from(word - last));
                last = word;
            }
        }
        let strikes: Vec<_> = self
            .strikes
            .iter()
            .filter(|(id, _)| volume.alive(**id))
            .collect();
        put(&mut body, strikes.len() as u64);
        for (&id, &(seen, count)) in strikes {
            put_seen(&mut body, id, seen);
            body.push(count);
        }
        let mut file = Vec::with_capacity(HEADER + body.len());
        file.extend_from_slice(MAGIC);
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&crc32fast::hash(&body).to_le_bytes());
        file.extend_from_slice(&body);
        file
    }

    pub fn decode(file: &[u8], volume: &Volume) -> Option<Self> {
        let body = file.get(HEADER..)?;
        if &file[..8] != MAGIC
            || file[8..12] != VERSION.to_le_bytes()
            || file[12..16] != crc32fast::hash(body).to_le_bytes()
        {
            return None;
        }
        let mut reader = Reader { bytes: body, at: 0 };
        let mut dictionary = Vec::new();
        for _ in 0..reader.count(1)? {
            let length = reader.count(1)?;
            dictionary.push(String::from_utf8(reader.take(length)?.to_vec()).ok()?);
        }
        let seen = |reader: &mut Reader| -> Option<(Option<u32>, Seen)> {
            let length = reader.count(1)?;
            let path = Path::new(std::ffi::OsStr::from_bytes(reader.take(length)?));
            let id = volume.lookup(path);
            let stamp = unzigzag(reader.varint()?);
            Some((
                id,
                Seen {
                    stamp,
                    size: reader.varint()?,
                },
            ))
        };
        let mut words = Words::default();
        for _ in 0..reader.count(1)? {
            let (id, seen) = seen(&mut reader)?;
            let mut last = 0u64;
            let file_words: Vec<String> = (0..reader.count(1)?)
                .map(|_| {
                    last = last.checked_add(reader.varint()?)?;
                    dictionary.get(usize::try_from(last).ok()?).cloned()
                })
                .collect::<Option<_>>()?;
            if let Some(id) = id {
                words.set(id, seen, &file_words);
            }
        }
        for _ in 0..reader.count(1)? {
            let (id, seen) = seen(&mut reader)?;
            let count = reader.byte()?;
            if let Some(id) = id {
                words.strikes.insert(id, (seen, count));
            }
        }
        Some(words)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::volume::tests::sample;

    #[test]
    fn content_words_fold_and_survive_a_save_and_a_renumbering() {
        let volume = sample();
        let readme = volume.lookup(Path::new("README")).unwrap();
        let seen = Seen { stamp: 5, size: 9 };
        let mut words = Words::default();
        assert_eq!(
            tokens("Ñandú, ÑANDÚ y a café-crème 42"),
            ["nandu", "cafe", "creme", "42"]
        );
        assert!(words.set(readme, seen, &tokens("Informe del ÑANDÚ")));
        assert!(!words.needs(readme, seen));
        assert!(words.needs(readme, Seen { stamp: 6, size: 9 }));
        assert_eq!(
            words.files_with(|word| word.starts_with("nan")),
            HashSet::from([readme])
        );
        let again = Words::decode(&words.encode(&volume), &volume).unwrap();
        assert_eq!(
            again.files_with(|word| word == "informe"),
            HashSet::from([readme])
        );
        assert!(Words::decode(&words.encode(&volume)[..20], &volume).is_none());
    }

    #[test]
    fn a_file_that_fails_twice_is_quarantined_until_it_changes() {
        let mut words = Words::default();
        let seen = Seen { stamp: 1, size: 2 };
        words.strike(7, seen);
        assert!(words.needs(7, seen));
        words.strike(7, seen);
        assert!(!words.needs(7, seen));
        assert_eq!(words.quarantined(), 1);
        let changed = Seen { stamp: 3, size: 2 };
        assert!(words.needs(7, changed));
        words.strike(7, changed);
        assert!(words.needs(7, changed));
        assert!(words.set(7, changed, &tokens("fine now")));
        assert_eq!(words.quarantined(), 0);
    }
}
