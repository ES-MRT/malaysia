use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use simple::text::Format;
pub use simple::text::MAX_TEXT;

pub const MAX_FILES: usize = 64;
pub const MAX_PATH: usize = 4096;
const MAX_FRAME: usize = MAX_TEXT + 16;
const HEADER: usize = 5;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confinement {
    pub landlock: u32,
    pub seccomp: bool,
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    Ready(Confinement),
    Begin(u32),
    Text(u32, String),
    Done,
}

#[derive(Debug, PartialEq)]
pub enum Fault {
    TooLong,
    Malformed,
}

pub fn put(out: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(HEADER + payload.len());
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    out.write_all(&frame)
}

pub fn batch(files: &[(Format, &Path)]) -> Vec<u8> {
    let mut payload = vec![files.len() as u8];
    for (format, path) in files {
        let bytes = path.as_os_str().as_bytes();
        payload.push(
            FORMATS
                .iter()
                .position(|known| known == format)
                .unwrap_or_default() as u8,
        );
        payload.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        payload.extend_from_slice(bytes);
    }
    let mut frame = Vec::new();
    let _ = put(&mut frame, b'B', &payload);
    frame
}

pub fn read_batch(input: &mut impl Read) -> Result<Vec<(Format, PathBuf)>, Fault> {
    let mut header = [0; HEADER];
    input
        .read_exact(&mut header)
        .map_err(|_| Fault::Malformed)?;
    let length = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
    if header[0] != b'B' {
        return Err(Fault::Malformed);
    }
    if length > 1 + MAX_FILES * (3 + MAX_PATH) {
        return Err(Fault::TooLong);
    }
    let mut payload = vec![0; length];
    input
        .read_exact(&mut payload)
        .map_err(|_| Fault::Malformed)?;
    let (&count, mut rest) = payload.split_first().ok_or(Fault::Malformed)?;
    if usize::from(count) > MAX_FILES {
        return Err(Fault::TooLong);
    }
    let mut files = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let [format, low, high, tail @ ..] = rest else {
            return Err(Fault::Malformed);
        };
        let size = usize::from(u16::from_le_bytes([*low, *high]));
        let format = FORMATS
            .get(usize::from(*format))
            .copied()
            .ok_or(Fault::Malformed)?;
        if size > MAX_PATH || size > tail.len() || tail[..size].contains(&0) {
            return Err(Fault::Malformed);
        }
        files.push((
            format,
            PathBuf::from(std::ffi::OsStr::from_bytes(&tail[..size])),
        ));
        rest = &tail[size..];
    }
    match rest.is_empty() {
        true => Ok(files),
        false => Err(Fault::Malformed),
    }
}

pub fn reply(out: &mut impl Write, reply: &Reply) -> io::Result<()> {
    match reply {
        Reply::Ready(confinement) => {
            let mut payload = confinement.landlock.to_le_bytes().to_vec();
            payload.push(u8::from(confinement.seccomp));
            put(out, b'R', &payload)
        }
        Reply::Begin(file) => put(out, b'S', &file.to_le_bytes()),
        Reply::Text(file, text) => {
            let mut payload = file.to_le_bytes().to_vec();
            payload.extend_from_slice(text.as_bytes());
            put(out, b'T', &payload)
        }
        Reply::Done => put(out, b'D', &[]),
    }
}

#[derive(Default)]
pub struct Replies {
    buffer: Vec<u8>,
}

impl Replies {
    pub fn feed(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    pub fn next(&mut self, files: usize) -> Result<Option<Reply>, Fault> {
        let Some(header) = self.buffer.get(..HEADER) else {
            return Ok(None);
        };
        let length = u32::from_le_bytes([header[1], header[2], header[3], header[4]]) as usize;
        if length > MAX_FRAME {
            return Err(Fault::TooLong);
        }
        let Some(payload) = self.buffer.get(HEADER..HEADER + length) else {
            return Ok(None);
        };
        let file = || {
            let index = u32::from_le_bytes(payload.get(..4)?.try_into().ok()?);
            ((index as usize) < files).then_some(index)
        };
        let parsed = match (header[0], payload.len()) {
            (b'R', 5) if payload[4] <= 1 => Some(Reply::Ready(Confinement {
                landlock: u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]),
                seccomp: payload[4] == 1,
            })),
            (b'S', 4) => file().map(Reply::Begin),
            (b'T', size) if (4..=4 + MAX_TEXT).contains(&size) => file().and_then(|index| {
                let text = String::from_utf8(payload[4..].to_vec()).ok()?;
                Some(Reply::Text(index, text))
            }),
            (b'D', 0) => Some(Reply::Done),
            _ => None,
        };
        self.buffer.drain(..HEADER + length);
        parsed.map(Some).ok_or(Fault::Malformed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, kind, payload).unwrap();
        out
    }

    #[test]
    fn a_batch_round_trips_and_a_hostile_batch_is_refused() {
        let files = [
            (Format::Pdf, Path::new("/home/a/b.pdf")),
            (Format::Text, Path::new("/x")),
        ];
        let sent = batch(&files);
        let read = read_batch(&mut &sent[..]).unwrap();
        assert_eq!(read[0], (Format::Pdf, PathBuf::from("/home/a/b.pdf")));
        assert_eq!(read.len(), 2);
        assert_eq!(
            read_batch(&mut &sent[..sent.len() - 1]),
            Err(Fault::Malformed)
        );
        let huge = [b'B', 0xff, 0xff, 0xff, 0x7f];
        assert_eq!(read_batch(&mut &huge[..]), Err(Fault::TooLong));
        assert_eq!(
            read_batch(&mut &frame(b'B', &[200])[..]),
            Err(Fault::TooLong)
        );
        assert_eq!(
            read_batch(&mut &frame(b'B', &[1, 0, 9, 0, b'/'])[..]),
            Err(Fault::Malformed)
        );
        assert_eq!(
            read_batch(&mut &frame(b'B', &[1, 99, 1, 0, b'/'])[..]),
            Err(Fault::Malformed)
        );
        assert_eq!(
            read_batch(&mut &frame(b'B', &[1, 0, 2, 0, b'/', 0])[..]),
            Err(Fault::Malformed)
        );
        assert_eq!(
            read_batch(&mut &frame(b'X', &[0])[..]),
            Err(Fault::Malformed)
        );
    }

    #[test]
    fn replies_arrive_in_pieces_and_hostile_replies_stop_the_reader() {
        let mut stream = Vec::new();
        reply(&mut stream, &Reply::Begin(1)).unwrap();
        reply(&mut stream, &Reply::Text(1, "héllo".into())).unwrap();
        reply(&mut stream, &Reply::Done).unwrap();
        let mut replies = Replies::default();
        let mut got = Vec::new();
        for byte in &stream {
            replies.feed(std::slice::from_ref(byte));
            while let Some(reply) = replies.next(2).unwrap() {
                got.push(reply);
            }
        }
        assert_eq!(
            got,
            [Reply::Begin(1), Reply::Text(1, "héllo".into()), Reply::Done]
        );
        let hostile = |bytes: Vec<u8>| {
            let mut replies = Replies::default();
            replies.feed(&bytes);
            replies.next(2)
        };
        assert_eq!(
            hostile(vec![b'T', 0xff, 0xff, 0xff, 0xff]),
            Err(Fault::TooLong)
        );
        assert_eq!(
            hostile(frame(b'S', &5u32.to_le_bytes())),
            Err(Fault::Malformed)
        );
        assert_eq!(
            hostile(frame(b'T', &[0, 0, 0, 0, 0xff, 0xfe])),
            Err(Fault::Malformed)
        );
        assert_eq!(hostile(frame(b'T', &[0])), Err(Fault::Malformed));
        assert_eq!(hostile(frame(b'Q', &[])), Err(Fault::Malformed));
        assert_eq!(
            hostile(frame(b'R', &[1, 0, 0, 0, 7])),
            Err(Fault::Malformed)
        );
        assert_eq!(hostile(vec![b'D', 0, 0]), Ok(None));
    }
}
