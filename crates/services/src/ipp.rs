use std::fs::File;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

const VERSION: [u8; 2] = [2, 0];
const END: u8 = 3;
const FIRST_VALUE: u8 = 0x10;
const TEXT_WITH_LANGUAGE: u8 = 0x35;
const NAME_WITH_LANGUAGE: u8 = 0x36;
const COLLECTION: u8 = 0x34;
const COLLECTION_END: u8 = 0x37;
const MEMBER: u8 = 0x4a;
const DEEPEST_COLLECTION: usize = 8;
const SOCKET: &str = "/run/cups/cups.sock";
const PORT: u16 = 631;
const PATIENCE: Duration = Duration::from_secs(30);
const LARGEST_ANSWER: u64 = 64 << 20;
const FIRST_ERROR: u16 = 0x0400;
const FORBIDDEN: std::ops::RangeInclusive<u16> = 0x0401..=0x0403;
const NOT_FOUND: u16 = 0x0406;

pub const OPERATION: u8 = 1;
pub const JOB: u8 = 2;
pub const PRINTER: u8 = 4;

pub const TEXT: u8 = 0x41;
pub const NAME: u8 = 0x42;
pub const KEYWORD: u8 = 0x44;
pub const URI: u8 = 0x45;
pub const CHARSET: u8 = 0x47;
pub const LANGUAGE: u8 = 0x48;
pub const MIME: u8 = 0x49;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Integer(i32),
    Boolean(bool),
    Enum(i32),
    Resolution(i32, i32, u8),
    Range(i32, i32),
    Collection(Attributes),
    Text(u8, String),
    Other(u8, Vec<u8>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attributes(pub Vec<(String, Vec<Value>)>);

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub code: u16,
    pub id: u32,
    pub groups: Vec<(u8, Attributes)>,
}

pub fn keyword(word: impl Into<String>) -> Value {
    Value::Text(KEYWORD, word.into())
}

impl Attributes {
    pub fn with(mut self, name: &str, value: Value) -> Self {
        self.set(name, vec![value]);
        self
    }

    pub fn set(&mut self, name: &str, values: Vec<Value>) {
        self.0.retain(|(known, _)| known != name);
        self.0.push((name.to_owned(), values));
    }

    pub fn all(&self, name: &str) -> &[Value] {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map_or(&[], |(_, values)| values)
    }

    pub fn first(&self, name: &str) -> Option<&Value> {
        self.all(name).first()
    }

    pub fn number(&self, name: &str) -> Option<i32> {
        self.first(name)?.number()
    }

    pub fn numbers(&self, name: &str) -> Vec<i32> {
        self.all(name).iter().filter_map(Value::number).collect()
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.first(name)?.text()
    }

    pub fn texts(&self, name: &str) -> Vec<String> {
        self.all(name)
            .iter()
            .filter_map(|value| value.text().map(str::to_owned))
            .collect()
    }

    pub fn is(&self, name: &str) -> bool {
        self.first(name) == Some(&Value::Boolean(true))
    }
}

impl Value {
    pub fn number(&self) -> Option<i32> {
        match self {
            Value::Integer(number) | Value::Enum(number) => Some(*number),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(_, text) => Some(text),
            _ => None,
        }
    }

    fn tag(&self) -> u8 {
        match self {
            Value::Integer(_) => 0x21,
            Value::Boolean(_) => 0x22,
            Value::Enum(_) => 0x23,
            Value::Resolution(..) => 0x32,
            Value::Range(..) => 0x33,
            Value::Collection(_) => COLLECTION,
            Value::Text(tag, _) | Value::Other(tag, _) => *tag,
        }
    }

    fn write(&self, name: &str, into: &mut Vec<u8>) {
        into.push(self.tag());
        field(name.as_bytes(), into);
        match self {
            Value::Integer(number) | Value::Enum(number) => field(&number.to_be_bytes(), into),
            Value::Boolean(on) => field(&[u8::from(*on)], into),
            Value::Resolution(across, along, unit) => field(
                &[
                    &across.to_be_bytes()[..],
                    &along.to_be_bytes()[..],
                    &[*unit],
                ]
                .concat(),
                into,
            ),
            Value::Range(from, to) => field(&[from.to_be_bytes(), to.to_be_bytes()].concat(), into),
            Value::Text(_, text) => field(text.as_bytes(), into),
            Value::Other(_, bytes) => field(bytes, into),
            Value::Collection(members) => {
                field(b"", into);
                for (member, values) in &members.0 {
                    into.push(MEMBER);
                    field(b"", into);
                    field(member.as_bytes(), into);
                    values.iter().for_each(|value| value.write("", into));
                }
                into.push(COLLECTION_END);
                field(b"", into);
                field(b"", into);
            }
        }
    }
}

fn field(bytes: &[u8], into: &mut Vec<u8>) {
    let kept = &bytes[..bytes.len().min(usize::from(u16::MAX >> 1))];
    into.extend((kept.len() as u16).to_be_bytes());
    into.extend(kept);
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn field(&mut self) -> Option<&'a [u8]> {
        let length = u16::from_be_bytes(self.array()?);
        self.take(length.into())
    }

    fn value(&mut self, tag: u8, depth: usize) -> Option<Value> {
        let bytes = self.field()?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let mut inner = Reader(bytes);
        Some(match tag {
            0x21 => Value::Integer(i32::from_be_bytes(inner.array()?)),
            0x22 => Value::Boolean(inner.array::<1>()? != [0]),
            0x23 => Value::Enum(i32::from_be_bytes(inner.array()?)),
            0x32 => Value::Resolution(
                i32::from_be_bytes(inner.array()?),
                i32::from_be_bytes(inner.array()?),
                u8::from_be_bytes(inner.array()?),
            ),
            0x33 => Value::Range(
                i32::from_be_bytes(inner.array()?),
                i32::from_be_bytes(inner.array()?),
            ),
            COLLECTION => Value::Collection(self.members(depth + 1)?),
            TEXT_WITH_LANGUAGE | NAME_WITH_LANGUAGE => {
                inner.field()?;
                let plain = if tag == TEXT_WITH_LANGUAGE {
                    TEXT
                } else {
                    NAME
                };
                Value::Text(plain, text(inner.field()?))
            }
            TEXT..=MIME => Value::Text(tag, text(bytes)),
            _ => Value::Other(tag, bytes.to_vec()),
        })
    }

    fn members(&mut self, depth: usize) -> Option<Attributes> {
        if depth > DEEPEST_COLLECTION {
            return None;
        }
        let mut members = Attributes::default();
        loop {
            let [tag] = self.array()?;
            self.field()?;
            match tag {
                COLLECTION_END => {
                    self.field()?;
                    return Some(members);
                }
                MEMBER => {
                    let name = String::from_utf8_lossy(self.field()?).into_owned();
                    members.0.push((name, Vec::new()));
                }
                tag => {
                    let value = self.value(tag, depth)?;
                    members.0.last_mut()?.1.push(value);
                }
            }
        }
    }
}

impl Message {
    pub fn new(code: u16, operation: Attributes) -> Message {
        let mut first = Attributes::default()
            .with("attributes-charset", Value::Text(CHARSET, "utf-8".into()))
            .with(
                "attributes-natural-language",
                Value::Text(LANGUAGE, "en".into()),
            );
        first.0.extend(operation.0);
        Message {
            code,
            id: 1,
            groups: vec![(OPERATION, first)],
        }
    }

    pub fn group(&self, tag: u8) -> impl Iterator<Item = &Attributes> {
        self.groups
            .iter()
            .filter(move |(known, _)| *known == tag)
            .map(|(_, attributes)| attributes)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = VERSION.to_vec();
        bytes.extend(self.code.to_be_bytes());
        bytes.extend(self.id.to_be_bytes());
        for (tag, attributes) in &self.groups {
            bytes.push(*tag);
            for (name, values) in &attributes.0 {
                for (index, value) in values.iter().enumerate() {
                    value.write(if index == 0 { name } else { "" }, &mut bytes);
                }
            }
        }
        bytes.push(END);
        bytes
    }

    pub fn decode(bytes: &[u8]) -> Option<(Message, &[u8])> {
        let mut reader = Reader(bytes);
        reader.array::<2>()?;
        let code = u16::from_be_bytes(reader.array()?);
        let id = u32::from_be_bytes(reader.array()?);
        let mut groups: Vec<(u8, Attributes)> = Vec::new();
        loop {
            match reader.array()? {
                [END] => return Some((Message { code, id, groups }, reader.0)),
                [tag] if tag < FIRST_VALUE => groups.push((tag, Attributes::default())),
                [tag] => {
                    let name = String::from_utf8_lossy(reader.field()?).into_owned();
                    let value = reader.value(tag, 0)?;
                    let attributes = &mut groups.last_mut()?.1.0;
                    match name.is_empty() {
                        true => attributes.last_mut()?.1.push(value),
                        false => attributes.push((name, vec![value])),
                    }
                }
            }
        }
    }
}

trait Wire: Read + Write {}

impl<T: Read + Write> Wire for T {}

fn server() -> String {
    let configured = || {
        let own = ctappearance::xdg::home().map(|home| home.join(".cups/client.conf"));
        own.into_iter()
            .chain(["/etc/cups/client.conf".into()])
            .filter_map(|file| std::fs::read_to_string(file).ok())
            .find_map(|file| {
                file.lines()
                    .find_map(|line| Some(line.trim().strip_prefix("ServerName ")?.trim().into()))
            })
    };
    std::env::var("CUPS_SERVER")
        .ok()
        .filter(|server| !server.is_empty())
        .or_else(configured)
        .unwrap_or_else(|| match Path::new(SOCKET).exists() {
            true => SOCKET.to_owned(),
            false => "localhost".to_owned(),
        })
}

fn address(server: &str) -> String {
    let host = server
        .split_once('/')
        .map_or(server, |(host, _version)| host);
    let has_port = host
        .rsplit_once(':')
        .is_some_and(|(before, port)| !before.ends_with(':') && port.parse::<u16>().is_ok());
    match has_port {
        true => host.to_owned(),
        false => format!("{host}:{PORT}"),
    }
}

fn connect(server: &str) -> io::Result<Box<dyn Wire>> {
    if server.starts_with('/') {
        let wire = UnixStream::connect(server)?;
        wire.set_read_timeout(Some(PATIENCE))?;
        wire.set_write_timeout(Some(PATIENCE))?;
        return Ok(Box::new(wire));
    }
    let wire = TcpStream::connect(address(server))?;
    wire.set_read_timeout(Some(PATIENCE))?;
    wire.set_write_timeout(Some(PATIENCE))?;
    Ok(Box::new(wire))
}

pub fn send(
    resource: &str,
    user: &str,
    request: &Message,
    document: Option<File>,
) -> io::Result<(Message, Vec<u8>)> {
    let server = server();
    let local = server.starts_with('/');
    let body = request.encode();
    let sent = document.as_ref().map(File::metadata).transpose()?;
    let length = body.len() as u64 + sent.map_or(0, |document| document.len());
    let authorization = match local && !user.contains(['\r', '\n']) {
        true => format!("Authorization: PeerCred {user}\r\n"),
        false => String::new(),
    };
    let mut wire = connect(&server)?;
    write!(
        wire,
        "POST {resource} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/ipp\r\n{authorization}Content-Length: {length}\r\n\r\n",
    )?;
    wire.write_all(&body)?;
    if let Some(document) = document {
        io::copy(&mut document.take(length - body.len() as u64), &mut wire)?;
    }
    wire.flush()?;
    let mut answer = Vec::new();
    wire.take(LARGEST_ANSWER).read_to_end(&mut answer)?;
    let (message, document) = answered(&answer)?;
    Ok((message, document.to_vec()))
}

fn answered(answer: &[u8]) -> io::Result<(Message, &[u8])> {
    let malformed = || io::Error::new(io::ErrorKind::InvalidData, "not an IPP answer");
    let end = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(malformed)?;
    let head = String::from_utf8_lossy(&answer[..end]);
    let status = head.split_whitespace().nth(1).ok_or_else(malformed)?;
    match status {
        "200" => {}
        "401" | "403" => return Err(io::ErrorKind::PermissionDenied.into()),
        status => return Err(io::Error::other(format!("HTTP {status}"))),
    }
    let (message, document) = Message::decode(&answer[end + 4..]).ok_or_else(malformed)?;
    if message.code < FIRST_ERROR {
        return Ok((message, document));
    }
    let kind = match message.code {
        code if FORBIDDEN.contains(&code) => io::ErrorKind::PermissionDenied,
        NOT_FOUND => io::ErrorKind::NotFound,
        _ => io::ErrorKind::Other,
    };
    let reason = message
        .group(OPERATION)
        .find_map(|operation| operation.text("status-message"))
        .map_or_else(|| format!("IPP {:#06x}", message.code), str::to_owned);
    Err(io::Error::new(kind, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> Message {
        let size = Attributes::default()
            .with("x-dimension", Value::Integer(21000))
            .with("y-dimension", Value::Integer(29700));
        let media = Attributes::default()
            .with("media-size", Value::Collection(size))
            .with("media-source", keyword("tray-1"));
        let mut job = Attributes::default().with("media-col", Value::Collection(media));
        job.set("page-ranges", vec![Value::Range(1, 2), Value::Range(5, 5)]);
        let mut message = Message::new(
            0x0002,
            Attributes::default().with("job-name", Value::Text(NAME, "Menú".into())),
        );
        message.groups.push((JOB, job));
        message
    }

    #[test]
    fn a_message_with_nested_collections_and_many_values_survives_the_wire_and_leaves_its_document()
    {
        let mut bytes = request().encode();
        bytes.extend(b"%PDF-1.7");
        let (decoded, document) = Message::decode(&bytes).unwrap();
        assert_eq!(decoded, request());
        assert_eq!(document, b"%PDF-1.7");
    }

    #[test]
    fn a_message_cut_anywhere_or_nested_without_end_is_refused_without_a_panic() {
        let bytes = request().encode();
        assert!((0..bytes.len()).all(|cut| Message::decode(&bytes[..cut]).is_none()));
        let mut endless = vec![
            2, 0, 0, 2, 0, 0, 0, 1, OPERATION, COLLECTION, 0, 1, b'a', 0, 0,
        ];
        for _ in 0..10_000 {
            endless.extend([MEMBER, 0, 0, 0, 1, b'b', COLLECTION, 0, 0, 0, 0]);
        }
        assert!(Message::decode(&endless).is_none());
    }

    #[test]
    fn a_server_without_a_port_gets_the_one_of_ipp() {
        assert_eq!(address("print.local"), "print.local:631");
        assert_eq!(address("127.0.0.1:8631/version=1.1"), "127.0.0.1:8631");
        assert_eq!(address("[::1]"), "[::1]:631");
    }
}
