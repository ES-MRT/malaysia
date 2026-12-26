use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;
use std::cell::Cell;
use std::collections::HashMap;

const OBJECT_LIMIT: u32 = 1 << 16;
const DEPTH_LIMIT: u8 = 32;
const TEXT_LIMIT: usize = 4 << 20;

#[derive(Debug, PartialEq)]
pub enum Value {
    Text(String),
    List(Vec<Value>),
    Table(HashMap<String, Value>),
    Other,
}

impl Value {
    pub fn text(&self, key: &str) -> Option<&str> {
        match self {
            Value::Table(table) => match table.get(key)? {
                Value::Text(text) if !text.is_empty() => Some(text),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> &[Value] {
        match self {
            Value::Table(table) => match table.get(key) {
                Some(Value::List(items)) => items,
                _ => &[],
            },
            _ => &[],
        }
    }
}

pub fn parse(bytes: &[u8]) -> Option<Value> {
    if bytes.starts_with(b"bplist00") {
        binary(bytes)
    } else {
        xml(std::str::from_utf8(bytes).ok()?)
    }
}

fn xml(text: &str) -> Option<Value> {
    let mut reader = Reader::from_str(text);
    let mut open: Vec<(Value, Option<String>)> = Vec::new();
    let mut characters = String::new();
    loop {
        let value = match reader.read_event().ok()? {
            Event::Start(start) => {
                match start.name().as_ref() {
                    b"dict" => open.push((Value::Table(HashMap::new()), None)),
                    b"array" => open.push((Value::List(Vec::new()), None)),
                    _ => characters.clear(),
                }
                if open.len() > usize::from(DEPTH_LIMIT) {
                    return None;
                }
                continue;
            }
            Event::Text(text) => {
                characters.push_str(&text.decode().ok()?);
                continue;
            }
            Event::GeneralRef(reference) => {
                match reference.resolve_char_ref() {
                    Ok(Some(char)) => characters.push(char),
                    _ => characters.extend(
                        reference
                            .decode()
                            .ok()
                            .and_then(|name| resolve_predefined_entity(&name)),
                    ),
                }
                continue;
            }
            Event::End(end) => match end.name().as_ref() {
                b"key" => {
                    open.last_mut()?.1 = Some(std::mem::take(&mut characters));
                    continue;
                }
                b"string" => Value::Text(std::mem::take(&mut characters)),
                b"dict" | b"array" => open.pop()?.0,
                b"plist" => continue,
                _ => Value::Other,
            },
            Event::Empty(_) => Value::Other,
            Event::Eof => return None,
            _ => continue,
        };
        match open.last_mut() {
            None => return Some(value),
            Some((Value::List(items), _)) => items.push(value),
            Some((Value::Table(table), key)) => {
                table.insert(key.take()?, value);
            }
            Some(_) => return None,
        }
    }
}

struct Binary<'a> {
    bytes: &'a [u8],
    object_count: usize,
    offsets: usize,
    offset_size: usize,
    reference_size: usize,
    objects_left: Cell<u32>,
    text_left: Cell<usize>,
}

fn number(bytes: &[u8]) -> Option<usize> {
    (bytes.len() <= 8).then(|| {
        bytes
            .iter()
            .fold(0, |sum, byte| sum << 8 | usize::from(*byte))
    })
}

fn binary(bytes: &[u8]) -> Option<Value> {
    let trailer = bytes.get(bytes.len().checked_sub(32)?..)?;
    let plist = Binary {
        bytes,
        object_count: number(&trailer[8..16])?,
        offsets: number(&trailer[24..32])?,
        offset_size: usize::from(trailer[6]),
        reference_size: usize::from(trailer[7]),
        objects_left: Cell::new(OBJECT_LIMIT),
        text_left: Cell::new(TEXT_LIMIT),
    };
    plist.object(number(&trailer[16..24])?, 0)
}

impl Binary<'_> {
    fn slice(&self, at: usize, length: usize) -> Option<&[u8]> {
        self.bytes.get(at..)?.get(..length)
    }

    fn text_bytes(&self, at: usize, length: usize) -> Option<&[u8]> {
        self.text_left
            .set(self.text_left.get().checked_sub(length)?);
        self.slice(at, length)
    }

    fn reference(&self, first: usize, nth: usize) -> Option<usize> {
        let at = first.checked_add(nth.checked_mul(self.reference_size)?)?;
        number(self.slice(at, self.reference_size)?)
    }

    fn object(&self, index: usize, depth: u8) -> Option<Value> {
        self.objects_left
            .set(self.objects_left.get().checked_sub(1)?);
        if depth > DEPTH_LIMIT || index >= self.object_count {
            return None;
        }
        let entry = self
            .offsets
            .checked_add(index.checked_mul(self.offset_size)?)?;
        let at = number(self.slice(entry, self.offset_size)?)?;
        let marker = *self.bytes.get(at)?;
        let (kind, short) = (marker >> 4, usize::from(marker & 0xf));
        let (count, body) = if short == 0xf && matches!(kind, 0x5 | 0x6 | 0xa | 0xd) {
            let width = 1 << (self.bytes.get(at + 1)? & 0xf);
            (number(self.slice(at + 2, width)?)?, at + 2 + width)
        } else {
            (short, at + 1)
        };
        Some(match kind {
            0x5 => Value::Text(String::from_utf8_lossy(self.text_bytes(body, count)?).into_owned()),
            0x6 => {
                let units: Vec<u16> = self
                    .text_bytes(body, count.checked_mul(2)?)?
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_be_bytes(*pair))
                    .collect();
                Value::Text(String::from_utf16_lossy(&units))
            }
            0xa => Value::List(
                (0..count)
                    .map(|nth| self.object(self.reference(body, nth)?, depth + 1))
                    .collect::<Option<_>>()?,
            ),
            0xd => {
                let values = body.checked_add(count.checked_mul(self.reference_size)?)?;
                Value::Table(
                    (0..count)
                        .map(|nth| {
                            let Value::Text(key) =
                                self.object(self.reference(body, nth)?, depth + 1)?
                            else {
                                return None;
                            };
                            Some((key, self.object(self.reference(values, nth)?, depth + 1)?))
                        })
                        .collect::<Option<_>>()?,
                )
            }
            _ => Value::Other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    #[test]
    fn an_xml_plist_gives_its_strings_lists_and_nested_tables_and_skips_other_kinds() {
        let info = parse(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>Notes &amp; More &#241;</string>
	<key>LSRequiresNativeExecution</key>
	<true/>
	<key>Size</key>
	<integer>3</integer>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeExtensions</key>
			<array>
				<string>txt</string>
				<string>md</string>
			</array>
		</dict>
	</array>
</dict>
</plist>"#,
        )
        .unwrap();
        assert_eq!(info.text("CFBundleName"), Some("Notes & More ñ"));
        assert_eq!(info.text("Size"), None);
        assert_eq!(info.text("LSRequiresNativeExecution"), None);
        let [kind] = info.list("CFBundleDocumentTypes") else {
            panic!("one document kind");
        };
        assert_eq!(
            kind.list("CFBundleTypeExtensions"),
            [text("txt"), text("md")]
        );
    }

    fn binary_plist(objects: &[&[u8]]) -> Vec<u8> {
        let mut bytes = b"bplist00".to_vec();
        let mut offsets = Vec::new();
        for object in objects {
            offsets.push(bytes.len() as u8);
            bytes.extend_from_slice(object);
        }
        let table = bytes.len() as u64;
        bytes.extend_from_slice(&offsets);
        bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 1, 1]);
        bytes.extend_from_slice(&(objects.len() as u64).to_be_bytes());
        bytes.extend_from_slice(&0u64.to_be_bytes());
        bytes.extend_from_slice(&table.to_be_bytes());
        bytes
    }

    #[test]
    fn a_binary_plist_gives_its_ascii_and_utf16_strings_by_key() {
        let info = parse(&binary_plist(&[
            &[0xd2, 1, 2, 3, 4],
            b"\x5cCFBundleName",
            b"\x54Icon",
            &[0x62, 0x00, 0xd1, 0x00, 0x75],
            &[0xa1, 3],
        ]))
        .unwrap();
        assert_eq!(info.text("CFBundleName"), Some("Ñu"));
        assert_eq!(info.list("Icon"), [text("Ñu")]);
    }

    #[test]
    fn a_binary_plist_that_contains_itself_or_points_outside_is_refused() {
        assert_eq!(parse(&binary_plist(&[&[0xa1, 0]])), None);
        assert_eq!(parse(&binary_plist(&[&[0xa1, 9]])), None);
        assert_eq!(parse(&binary_plist(&[&[0x5f, 0x13, 0xff, 0xff]])), None);
        assert_eq!(parse(b"bplist00"), None);
    }

    #[test]
    fn a_plist_that_repeats_a_long_string_or_nests_too_deep_is_refused() {
        let mut long = vec![0x5f, 0x12];
        long.extend_from_slice(&(1u32 << 15).to_be_bytes());
        long.resize(long.len() + (1 << 15), b'a');
        let mut often = vec![0xaf, 0x10, 200];
        often.resize(often.len() + 200, 1);
        assert!(parse(&binary_plist(&[&[0xa2, 1, 1], &long])).is_some());
        assert_eq!(parse(&binary_plist(&[&often, &long])), None);

        let nested = |depth| ["<array>".repeat(depth), "</array>".repeat(depth)].concat();
        assert!(parse(nested(32).as_bytes()).is_some());
        assert_eq!(parse(nested(33).as_bytes()), None);
    }
}
