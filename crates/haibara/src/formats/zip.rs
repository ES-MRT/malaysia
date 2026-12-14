use std::cell::Cell;
use std::io::Read;

use flate2::read::DeflateDecoder;

const MAX_ENTRIES: usize = 20_000;
pub const MAX_ENTRY: u64 = 16 << 20;
pub const MAX_INFLATED: u64 = 64 << 20;
const END: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;
const END_SIZE: usize = 22;

struct Entry<'a> {
    name: &'a [u8],
    method: u16,
    compressed: usize,
    local: usize,
}

pub struct Archive<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry<'a>>,
    inflated: Cell<u64>,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8]) -> Option<Self> {
        let search_from = bytes.len().checked_sub(END_SIZE)?;
        let end = (search_from.saturating_sub(u16::MAX as usize)..=search_from)
            .rev()
            .find(|&at| u32_at(bytes, at) == Some(END))?;
        let count = usize::from(u16_at(bytes, end + 10)?).min(MAX_ENTRIES);
        let mut at = u32_at(bytes, end + 16)? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            if u32_at(bytes, at)? != CENTRAL {
                break;
            }
            let name_size = usize::from(u16_at(bytes, at + 28)?);
            let skipped =
                usize::from(u16_at(bytes, at + 30)?) + usize::from(u16_at(bytes, at + 32)?);
            entries.push(Entry {
                method: u16_at(bytes, at + 10)?,
                compressed: u32_at(bytes, at + 20)? as usize,
                local: u32_at(bytes, at + 42)? as usize,
                name: bytes.get(at + 46..at + 46 + name_size)?,
            });
            at += 46 + name_size + skipped;
        }
        Some(Self {
            bytes,
            entries,
            inflated: Cell::new(0),
        })
    }

    pub fn names(&self) -> impl Iterator<Item = &'a [u8]> + '_ {
        self.entries.iter().map(|entry| entry.name)
    }

    pub fn read(&self, name: &[u8]) -> Option<Vec<u8>> {
        let entry = self.entries.iter().find(|entry| entry.name == name)?;
        let local = entry.local;
        if u32_at(self.bytes, local)? != LOCAL {
            return None;
        }
        let start = local
            + 30
            + usize::from(u16_at(self.bytes, local + 26)?)
            + usize::from(u16_at(self.bytes, local + 28)?);
        let data = self
            .bytes
            .get(start..start.checked_add(entry.compressed)?)?;
        let budget = MAX_ENTRY.min(MAX_INFLATED.saturating_sub(self.inflated.get()));
        let mut out = Vec::new();
        match entry.method {
            0 => out.extend_from_slice(&data[..data.len().min(budget as usize)]),
            8 => {
                let _ = DeflateDecoder::new(data).take(budget).read_to_end(&mut out);
            }
            _ => return None,
        }
        self.inflated.set(self.inflated.get() + out.len() as u64);
        Some(out)
    }
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use flate2::Compression;
    use flate2::write::DeflateEncoder;

    use super::*;

    pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut out, mut central) = (Vec::new(), Vec::new());
        for (name, data) in files {
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
            encoder.write_all(data).unwrap();
            let packed = encoder.finish().unwrap();
            let offset = out.len() as u32;
            out.extend_from_slice(&LOCAL.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&packed);
            central.extend_from_slice(&CENTRAL.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&END.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&at.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out
    }

    #[test]
    fn a_zip_bomb_inflates_only_to_the_entry_and_archive_limits() {
        let zeros = vec![0u8; 40 << 20];
        let bomb = archive(&[
            ("a", &zeros),
            ("b", &zeros),
            ("c", &zeros),
            ("d", &zeros),
            ("e", &zeros),
        ]);
        assert!(bomb.len() < 1 << 20);
        let opened = Archive::open(&bomb).unwrap();
        let sizes: Vec<usize> = [b"a", b"b", b"c", b"d", b"e"]
            .iter()
            .map(|name| opened.read(*name).unwrap().len())
            .collect();
        assert_eq!(sizes, [16 << 20, 16 << 20, 16 << 20, 16 << 20, 0]);
        assert!(Archive::open(&bomb[..bomb.len() / 2]).is_none());
        assert!(Archive::open(b"PK").is_none());
    }
}
