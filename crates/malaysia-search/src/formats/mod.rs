mod markup;
mod xml;
mod zip;

use crate::frame::MAX_TEXT;

pub const MAX_FILE: u64 = 64 << 20;
const BINARY_SAMPLE: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Html,
    Rtf,
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    OpenDocument,
    Epub,
}

const FORMATS: [Format; 10] = [
    Format::Text,
    Format::Markdown,
    Format::Html,
    Format::Rtf,
    Format::Pdf,
    Format::Docx,
    Format::Xlsx,
    Format::Pptx,
    Format::OpenDocument,
    Format::Epub,
];

impl Format {
    pub fn from_byte(byte: u8) -> Option<Self> {
        FORMATS.get(usize::from(byte)).copied()
    }
}

pub struct Sink {
    text: String,
    limit: usize,
}

impl Sink {
    fn new() -> Self {
        Self {
            text: String::new(),
            limit: MAX_TEXT,
        }
    }

    fn full(&self) -> bool {
        self.text.len() >= self.limit
    }

    fn push_str(&mut self, text: &str) {
        let room = self.limit.saturating_sub(self.text.len());
        let mut end = text.len().min(room);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        self.text.push_str(&text[..end]);
        if end < text.len() {
            self.limit = self.text.len();
        }
    }

    fn push(&mut self, c: char) {
        self.push_str(c.encode_utf8(&mut [0; 4]));
    }

    fn separate(&mut self, separator: char) {
        if !self.text.is_empty() && !self.text.ends_with(['\n', ' ']) {
            self.push(separator);
        }
    }
}

pub fn extract(format: Format, bytes: &[u8]) -> String {
    let mut sink = Sink::new();
    match format {
        Format::Text => sink.push_str(&decode(bytes)),
        Format::Markdown => markup::markdown(&decode(bytes), &mut sink),
        Format::Html => markup::html(&decode(bytes), &mut sink),
        Format::Rtf => markup::rtf(bytes, &mut sink),
        Format::Pdf => {
            if let Ok(document) = simple::pdf::Document::new(bytes) {
                sink.push_str(&document.text(MAX_TEXT));
            }
        }
        Format::Docx | Format::Xlsx | Format::Pptx | Format::OpenDocument | Format::Epub => {
            if let Some(archive) = zip::Archive::open(bytes) {
                xml::package(format, &archive, &mut sink);
            }
        }
    }
    sink.text
}

pub fn decode(bytes: &[u8]) -> String {
    let utf16 = |bytes: &[u8], big: bool| {
        let units = bytes.as_chunks::<2>().0.iter().map(|pair| match big {
            true => u16::from_be_bytes(*pair),
            false => u16::from_le_bytes(*pair),
        });
        char::decode_utf16(units)
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    };
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, false),
        [0xfe, 0xff, rest @ ..] => utf16(rest, true),
        _ if bytes[..bytes.len().min(BINARY_SAMPLE)].contains(&0) => String::new(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(error) if error.error_len().is_none() => {
                String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned()
            }
            Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_detects_utf8_utf16_with_a_bom_and_latin1_and_skips_binary() {
        assert_eq!(decode("Ñandú".as_bytes()), "Ñandú");
        assert_eq!(decode(b"\xef\xbb\xbfbom"), "bom");
        assert_eq!(decode(b"\xff\xfeh\x00\xe9\x00"), "hé");
        assert_eq!(decode(b"\xfe\xff\x00h\x00\xe9"), "hé");
        assert_eq!(decode(b"caf\xe9 cr\xe8me"), "café crème");
        assert_eq!(decode(b"cut \xc3"), "cut ");
        assert_eq!(decode(b"\x7fELF\x02\x01\x00\x00"), "");
        let long = "é".repeat(MAX_TEXT);
        let text = extract(Format::Text, long.as_bytes());
        assert_eq!(text.len(), MAX_TEXT);
    }
}
