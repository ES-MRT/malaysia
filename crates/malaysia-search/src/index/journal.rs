use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::format::{Reader, put, unzigzag, zigzag};
use super::volume::{Child, KIND, Kind, MOUNT, ROOT, Volume};
use super::words::{Seen, Words};

pub const MAX_BYTES: u64 = 8 << 20;
const FRAME: usize = 8;

#[derive(Debug, PartialEq)]
pub enum Record {
    Listed {
        folder: PathBuf,
        stamp: i64,
        tags: Vec<String>,
        children: Vec<Child>,
    },
    Gone {
        folder: PathBuf,
    },
    Text {
        file: PathBuf,
        seen: Seen,
        words: Vec<String>,
    },
    Strike {
        file: PathBuf,
        seen: Seen,
    },
}

pub fn file(index: &Path) -> PathBuf {
    index.with_extension("journal")
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn put_tags(out: &mut Vec<u8>, tags: &[String]) {
    put(out, tags.len() as u64);
    for tag in tags {
        put_bytes(out, tag.as_bytes());
    }
}

pub fn encode(record: &Record) -> Vec<u8> {
    let mut body = Vec::new();
    match record {
        Record::Gone { folder } => {
            body.push(0);
            put_bytes(&mut body, folder.as_os_str().as_bytes());
        }
        Record::Text { file, seen, words } => {
            body.push(2);
            put_bytes(&mut body, file.as_os_str().as_bytes());
            put(&mut body, zigzag(seen.stamp));
            put(&mut body, seen.size);
            put_tags(&mut body, words);
        }
        Record::Strike { file, seen } => {
            body.push(3);
            put_bytes(&mut body, file.as_os_str().as_bytes());
            put(&mut body, zigzag(seen.stamp));
            put(&mut body, seen.size);
        }
        Record::Listed {
            folder,
            stamp,
            tags,
            children,
        } => {
            body.push(1);
            put_bytes(&mut body, folder.as_os_str().as_bytes());
            put(&mut body, zigzag(*stamp));
            put_tags(&mut body, tags);
            put(&mut body, children.len() as u64);
            for child in children {
                put_bytes(&mut body, &child.name);
                body.push(child.kind as u8 | if child.mount { MOUNT } else { 0 });
                put(&mut body, child.size);
                put(&mut body, child.blocks);
                put(&mut body, zigzag(child.stamp));
                put_tags(&mut body, &child.tags);
            }
        }
    }
    let mut frame = Vec::with_capacity(FRAME + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
    frame.extend_from_slice(&crc32fast::hash(&body).to_le_bytes());
    frame.extend_from_slice(&body);
    frame
}

fn text(reader: &mut Reader) -> Option<Vec<u8>> {
    let length = reader.count(1)?;
    Some(reader.take(length)?.to_vec())
}

fn tags(reader: &mut Reader) -> Option<Vec<String>> {
    (0..reader.count(1)?)
        .map(|_| String::from_utf8(text(reader)?).ok())
        .collect()
}

fn record(body: &[u8]) -> Option<Record> {
    let mut reader = Reader { bytes: body, at: 0 };
    let kind = reader.byte()?;
    let folder = PathBuf::from(OsStr::from_bytes(&text(&mut reader)?));
    match kind {
        0 => return Some(Record::Gone { folder }),
        1 => {}
        2 | 3 => {
            let seen = Seen {
                stamp: unzigzag(reader.varint()?),
                size: reader.varint()?,
            };
            return Some(match kind {
                2 => Record::Text {
                    file: folder,
                    seen,
                    words: tags(&mut reader)?,
                },
                _ => Record::Strike { file: folder, seen },
            });
        }
        _ => return None,
    }
    let stamp = unzigzag(reader.varint()?);
    let own = tags(&mut reader)?;
    let children = (0..reader.count(1)?)
        .map(|_| {
            let name = text(&mut reader)?;
            let flags = reader.byte()?;
            Some(Child {
                name,
                kind: Kind::of(flags & KIND),
                mount: flags & MOUNT != 0,
                size: reader.varint()?,
                blocks: reader.varint()?,
                stamp: unzigzag(reader.varint()?),
                tags: tags(&mut reader)?,
            })
        })
        .collect::<Option<Vec<Child>>>()?;
    Some(Record::Listed {
        folder,
        stamp,
        tags: own,
        children,
    })
}

pub fn decode(bytes: &[u8]) -> Vec<Record> {
    let mut records = Vec::new();
    let mut rest = bytes;
    while rest.len() >= FRAME {
        let length = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        let crc = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]);
        let Some(body) = rest.get(FRAME..FRAME + length) else {
            break;
        };
        match (crc32fast::hash(body) == crc)
            .then(|| record(body))
            .flatten()
        {
            Some(record) => records.push(record),
            None => break,
        }
        rest = &rest[FRAME + length..];
    }
    records
}

pub fn append(index: &Path, record: &Record) -> io::Result<u64> {
    let frame = encode(record);
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(file(index))?
        .write_all(&frame)?;
    Ok(frame.len() as u64)
}

pub fn replay(volume: &mut Volume, words: &mut Words, records: Vec<Record>) {
    for record in records {
        match record {
            Record::Text {
                file,
                seen,
                words: found,
            } => {
                if let Some(id) = volume.lookup(&file) {
                    words.set(id, seen, &found);
                }
            }
            Record::Strike { file, seen } => {
                if let Some(id) = volume.lookup(&file) {
                    words.strike(id, seen);
                }
            }
            Record::Gone { folder } => {
                if let Some(id) = volume.lookup(&folder) {
                    volume.forget(id);
                }
            }
            Record::Listed {
                folder,
                stamp,
                tags,
                children,
            } => {
                let Some(id) = volume.lookup(&folder).filter(|&id| volume.entered(id)) else {
                    continue;
                };
                if id != ROOT {
                    volume.set_tags(id, &tags);
                }
                volume.apply(id, stamp, children);
            }
        }
    }
}

pub fn remove(index: &Path) {
    let _ = fs::remove_file(file(index));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::format;
    use crate::index::volume::tests::{child, sample};

    fn names(volume: &Volume) -> Vec<String> {
        let mut names: Vec<String> = (1..volume.slots() as u32)
            .filter(|&id| volume.alive(id))
            .map(|id| volume.path(Path::new(""), id).display().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_journal_brings_a_saved_index_up_to_date_and_ignores_a_torn_tail() {
        let saved = format::encode((1, 2), Path::new("/r"), &sample());
        let mut tagged = child("new.txt", Kind::File, 30);
        tagged.tags = vec!["Blue".into()];
        let mut docs = child("Docs", Kind::Folder, 31);
        docs.tags = vec!["Green".into()];
        let records = [
            Record::Listed {
                folder: PathBuf::from("Docs"),
                stamp: 31,
                tags: vec!["Green".into()],
                children: vec![
                    child("Café.txt", Kind::File, 14),
                    child("Deep", Kind::Folder, 16),
                    tagged,
                ],
            },
            Record::Gone {
                folder: PathBuf::from("Docs/Deep"),
            },
            Record::Listed {
                folder: PathBuf::new(),
                stamp: 32,
                tags: Vec::new(),
                children: vec![docs, child("README", Kind::File, 33)],
            },
            Record::Text {
                file: PathBuf::from("README"),
                seen: Seen { stamp: 33, size: 1 },
                words: vec!["ñandu".into()],
            },
        ];
        let mut journal: Vec<u8> = records.iter().flat_map(encode).collect();
        let whole = journal.len();
        journal.extend_from_slice(&encode(&records[0])[..20]);
        assert_eq!(decode(&journal), records);
        let mut damaged = journal[..whole].to_vec();
        damaged[whole - 1] ^= 1;
        assert_eq!(decode(&damaged).len(), 3);

        let mut volume = format::decode(&saved).unwrap().volume;
        let mut words = Words::default();
        replay(&mut volume, &mut words, decode(&journal));
        let readme = volume.lookup(Path::new("README")).unwrap();
        assert_eq!(words.files_with(|word| word == "ñandu"), [readme].into());
        let expected = ["Docs", "Docs/Café.txt", "Docs/new.txt", "README"];
        assert_eq!(names(&volume), expected);
        let docs = volume.lookup(Path::new("Docs")).unwrap();
        let new = volume.lookup(Path::new("Docs/new.txt")).unwrap();
        assert_eq!(
            (volume.tags(docs), volume.tags(new)),
            (vec!["Green"], vec!["Blue"])
        );

        let merged = format::encode((1, 2), Path::new("/r"), &volume);
        let mut again = format::decode(&merged).unwrap().volume;
        replay(&mut again, &mut Words::default(), decode(&journal));
        assert_eq!(names(&again), expected);
    }
}
