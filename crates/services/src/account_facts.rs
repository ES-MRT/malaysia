use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use roxmltree::{Document, Node};
use serde_json::Value as Json;
use zbus::blocking::Connection;
use zeroize::Zeroizing;

use crate::goa::{self, Account, Checked, GOOGLE, MICROSOFT, Service};

const REQUEST_SECONDS: &str = "20";
const GRAPH: &str = "https://graph.microsoft.com/v1.0/me";
const APPLE: &str = ".icloud.com";
const DAV: &str = "DAV:";
const CALDAV: &str = "urn:ietf:params:xml:ns:caldav";
const CARDDAV: &str = "urn:ietf:params:xml:ns:carddav";
const LOW: u64 = 10;

pub enum Secret {
    Password(Zeroizing<String>),
    Token(Zeroizing<String>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub used: u64,
    pub size: u64,
}

impl Space {
    pub fn is_low(self) -> bool {
        self.size.saturating_sub(self.used) < self.size / LOW
    }
}

pub fn accepts(address: &str, user: &str, password: &Zeroizing<String>) -> Checked {
    let server = Server {
        user,
        secret: &Secret::Password(password.clone()),
    };
    match server.properties(address, "0", "<d:current-user-principal/>") {
        Ok((207, _)) => Checked::Accepted,
        Ok((401 | 403, _)) => Checked::Refused,
        _ => Checked::Unreachable,
    }
}

pub fn has_space(account: &Account) -> bool {
    account.address_of(Service::Files).is_some()
        || account.provider == GOOGLE && account.mail.is_some()
}

pub fn space(bus: &Connection, account: &Account) -> Option<Space> {
    if account.provider == GOOGLE {
        return quota(&ask_mailbox(bus, account, "GETQUOTAROOT INBOX").ok()?);
    }
    if account.provider == MICROSOFT {
        let quota = &graph(bus, account, "drive?$select=quota").ok()?["quota"];
        return space_of(quota["used"].as_u64()?, quota["total"].as_u64()?);
    }
    let files = mounted(account)?;
    let told = gio(&["info", "--filesystem", files]).ok()?;
    let bytes = |key| attribute(&told, key)?.parse::<u64>().ok();
    let size = bytes("filesystem::size:")?;
    let used = bytes("filesystem::used:")
        .or_else(|| Some(size.saturating_sub(bytes("filesystem::free:")?)))?;
    space_of(used, size)
}

fn space_of(used: u64, size: u64) -> Option<Space> {
    (size > 0).then_some(Space { used, size })
}

pub fn folder(account: &Account) -> Option<PathBuf> {
    let told = gio(&["info", mounted(account)?]).ok()?;
    attribute(&told, "local path:").map(PathBuf::from)
}

fn mounted(account: &Account) -> Option<&str> {
    let files = account.address_of(Service::Files)?;
    let is_new = gio(&["info", files]).is_err();
    if is_new && let Err(error) = gio(&["mount", "--device", files]) {
        eprintln!("the files of the account were not mounted: {error}");
        return None;
    }
    Some(files)
}

fn gio(arguments: &[&str]) -> io::Result<String> {
    let output = Command::new("gio")
        .args(arguments)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()?;
    match output.status.success() {
        true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        false => Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )),
    }
}

fn attribute<'a>(told: &'a str, key: &str) -> Option<&'a str> {
    let line = told
        .lines()
        .find_map(|line| line.trim_start().strip_prefix(key))?;
    Some(line.trim())
}

pub fn count(bus: &Connection, account: &Account, service: Service) -> io::Result<Option<usize>> {
    let counted = match (account.provider.as_str(), service) {
        (MICROSOFT, _) => count_in_graph(bus, account, service),
        (_, Service::Mail) => unread(bus, account),
        (_, Service::Calendar | Service::Contacts) => count_in_dav(bus, account, service),
        _ => return Ok(None),
    };
    counted
        .map(Some)
        .inspect_err(|error| eprintln!("{service:?} was not counted: {error}"))
}

fn missing(what: &str) -> io::Error {
    io::Error::other(format!("the server's answer has no {what}"))
}

fn count_in_graph(bus: &Connection, account: &Account, service: Service) -> io::Result<usize> {
    let number = |answer: &Json| answer.as_u64().map(|count| count as usize);
    match service {
        Service::Mail => {
            let inbox = graph(bus, account, "mailFolders/inbox?$select=unreadItemCount")?;
            number(&inbox["unreadItemCount"])
        }
        Service::Contacts => {
            let people = graph(bus, account, "contacts?$count=true&$top=1&$select=id")?;
            number(&people["@odata.count"])
        }
        _ => {
            let calendars = graph(bus, account, "calendars?$top=100&$select=id")?;
            calendars["value"].as_array().map(Vec::len)
        }
    }
    .ok_or_else(|| missing("count"))
}

fn graph(bus: &Connection, account: &Account, what: &str) -> io::Result<Json> {
    let secret = secret(bus, account)?;
    let server = Server {
        user: "",
        secret: &secret,
    };
    match server.ask(&format!("{GRAPH}/{what}"), &[])? {
        (200, answer) => Ok(serde_json::from_str(&answer)?),
        (status, _) => Err(io::Error::other(format!("status {status}"))),
    }
}

fn secret(bus: &Connection, account: &Account) -> io::Result<Secret> {
    goa::secret(bus, account).map_err(io::Error::other)
}

fn unread(bus: &Connection, account: &Account) -> io::Result<usize> {
    let answer = ask_mailbox(bus, account, "STATUS INBOX (UNSEEN)")?;
    unseen(&answer).ok_or_else(|| missing("unread count"))
}

fn ask_mailbox(
    bus: &Connection,
    account: &Account,
    request: &str,
) -> io::Result<Zeroizing<String>> {
    let mailbox = account.mail.as_ref().ok_or_else(|| missing("mailbox"))?;
    let scheme = match mailbox.incoming_ssl {
        true => "imaps",
        false => "imap",
    };
    let secret = secret(bus, account)?;
    let server = Server {
        user: match mailbox.user.is_empty() {
            true => &mailbox.address,
            false => &mailbox.user,
        },
        secret: &secret,
    };
    let (_, answer) = server.ask(
        &format!("{scheme}://{}/", mailbox.incoming),
        &[("request", request)],
    )?;
    Ok(answer)
}

fn unseen(answer: &str) -> Option<usize> {
    let (_, rest) = answer.split_once("(UNSEEN ")?;
    rest.split_once(')')?.0.parse().ok()
}

fn count_in_dav(bus: &Connection, account: &Account, service: Service) -> io::Result<usize> {
    let secret = secret(bus, account)?;
    let server = Server {
        user: match account.provider.as_str() {
            GOOGLE => "",
            _ => &account.identity,
        },
        secret: &secret,
    };
    let base = account
        .address_of(service)
        .ok_or_else(|| missing("address"))?;
    let (namespace, home, collection) = match service {
        Service::Calendar => (CALDAV, "calendar-home-set", "calendar"),
        _ => (CARDDAV, "addressbook-home-set", "addressbook"),
    };
    let principal = server.pointed(base, DAV, "current-user-principal")?;
    let home = server.pointed(&principal, namespace, home)?;
    let listed = server.listed(&home)?;
    let found = collections(&listed, namespace, collection)?;
    if service == Service::Calendar {
        return Ok(found.len());
    }
    found.iter().try_fold(0, |people, book| {
        let cards = server.listed(&reached(&home, book)?)?;
        Ok(people + entries(&cards)?)
    })
}

fn quota(answer: &str) -> Option<Space> {
    let (_, rest) = answer.split_once("(STORAGE ")?;
    let mut kibibytes = rest.split_once(')')?.0.split(' ').map(str::parse::<u64>);
    let mut bytes = || kibibytes.next()?.ok()?.checked_mul(1024);
    space_of(bytes()?, bytes()?)
}

struct Server<'a> {
    user: &'a str,
    secret: &'a Secret,
}

impl Server<'_> {
    fn pointed(&self, address: &str, namespace: &str, property: &str) -> io::Result<String> {
        let wanted = format!("<x:{property} xmlns:x=\"{namespace}\"/>");
        let (status, answer) = self.properties(address, "0", &wanted)?;
        if status != 207 {
            return Err(io::Error::other(format!("status {status}")));
        }
        let href = {
            let answer = parsed(&answer)?;
            answer
                .descendants()
                .find(|node| node.has_tag_name((namespace, property)))
                .and_then(|node| href(&node))
                .ok_or_else(|| missing(property))?
        };
        reached(address, &href)
    }

    fn listed(&self, address: &str) -> io::Result<Zeroizing<String>> {
        let wanted = format!(
            "<d:resourcetype/><d:getetag/><c:supported-calendar-component-set xmlns:c=\"{CALDAV}\"/>"
        );
        match self.properties(address, "1", &wanted)? {
            (207, answer) => Ok(answer),
            (status, _) => Err(io::Error::other(format!("status {status}"))),
        }
    }

    fn properties(
        &self,
        address: &str,
        depth: &str,
        wanted: &str,
    ) -> io::Result<(u16, Zeroizing<String>)> {
        self.ask(
            address,
            &[
                ("request", "PROPFIND"),
                ("header", &format!("Depth: {depth}")),
                ("header", "Content-Type: application/xml; charset=utf-8"),
                (
                    "data",
                    &format!("<d:propfind xmlns:d=\"DAV:\"><d:prop>{wanted}</d:prop></d:propfind>"),
                ),
            ],
        )
    }

    fn ask(&self, address: &str, options: &[(&str, &str)]) -> io::Result<(u16, Zeroizing<String>)> {
        let mut settings = Zeroizing::new(String::with_capacity(4096));
        let mut set = |name: &str, value: &str| {
            settings.push_str(name);
            settings.push_str(" = \"");
            value.chars().for_each(|each| match each {
                '"' | '\\' => settings.extend(['\\', each]),
                '\n' => settings.push_str("\\n"),
                '\r' => settings.push_str("\\r"),
                _ => settings.push(each),
            });
            settings.push_str("\"\n");
        };
        set("url", address);
        match self.secret {
            Secret::Password(password) => set(
                "user",
                &Zeroizing::new(format!("{}:{}", self.user, **password)),
            ),
            Secret::Token(token) => {
                if !self.user.is_empty() {
                    set("user", &format!("{}:", self.user));
                }
                set("oauth2-bearer", token);
            }
        }
        options.iter().for_each(|(name, value)| set(name, value));
        let mut curl = Command::new("curl")
            .args(["--disable", "--silent", "--show-error", "--ssl-reqd"])
            .args(["--proto", "=https,imaps,imap"])
            .args(["--max-time", REQUEST_SECONDS])
            .args(["--write-out", "\n%{response_code}", "--config", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let sent = curl
            .stdin
            .take()
            .map_or(Ok(()), |mut stdin| stdin.write_all(settings.as_bytes()));
        let output = curl.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!("curl: {}", output.status)));
        }
        sent?;
        let answer = Zeroizing::new(String::from_utf8_lossy(&output.stdout).into_owned());
        let (body, status) = answer.rsplit_once('\n').ok_or_else(|| missing("status"))?;
        Ok((
            status.parse().map_err(io::Error::other)?,
            body.to_owned().into(),
        ))
    }
}

fn parsed(answer: &str) -> io::Result<Document<'_>> {
    Document::parse(answer).map_err(io::Error::other)
}

fn href(node: &Node) -> Option<String> {
    node.descendants()
        .find(|node| node.has_tag_name((DAV, "href")))?
        .text()
        .map(|text| text.trim().to_owned())
}

fn host(address: &str) -> Option<&str> {
    address
        .strip_prefix("https://")?
        .split(['/', '?', '#', '\\'])
        .next()
}

fn reached(from: &str, href: &str) -> io::Result<String> {
    let own = host(from).ok_or_else(|| missing("secure address"))?;
    if href.starts_with('/') && !href.starts_with("//") {
        return Ok(format!("https://{own}{href}"));
    }
    let is_apple = |host: &str| host.trim_end_matches(":443").ends_with(APPLE);
    match host(href) {
        Some(host) if host == own || is_apple(host) && is_apple(own) => Ok(href.to_owned()),
        _ => Err(io::Error::other("the server points to another one")),
    }
}

fn responses<'a>(answer: &'a Document) -> impl Iterator<Item = Node<'a, 'a>> {
    answer
        .root_element()
        .children()
        .filter(|node| node.has_tag_name((DAV, "response")))
}

fn collections(answer: &str, namespace: &str, kind: &str) -> io::Result<Vec<String>> {
    let answer = parsed(answer)?;
    let found = responses(&answer).filter(|response| {
        let has = |tag| response.descendants().any(|node| node.has_tag_name(tag));
        let mut holds = response
            .descendants()
            .filter(|node| node.has_tag_name((CALDAV, "comp")))
            .filter_map(|node| node.attribute("name"))
            .peekable();
        let holds_events = holds.peek().is_none() || holds.any(|name| name == "VEVENT");
        has((namespace, kind)) && holds_events
    });
    Ok(found
        .filter_map(|response| href(&response))
        .filter(|href| !href.contains("/z-"))
        .collect())
}

fn entries(answer: &str) -> io::Result<usize> {
    let answer = parsed(answer)?;
    Ok(responses(&answer)
        .filter(|response| {
            !response
                .descendants()
                .any(|node| node.has_tag_name((DAV, "collection")))
        })
        .count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_only_follows_the_server_that_was_written_or_another_of_apple() {
        let reached = |from, href| reached(from, href).ok();
        assert_eq!(
            reached("https://lab/dav/", "/dav/ana/").as_deref(),
            Some("https://lab/dav/ana/")
        );
        let home = "https://p42-caldav.icloud.com:443/1/calendars/";
        assert_eq!(
            reached("https://caldav.icloud.com/", home).as_deref(),
            Some(home)
        );
        for refused in [
            "//other/dav/",
            "http://lab/dav/",
            "https://other/dav/",
            "https://p42-caldav.icloud.com/",
            "dav/ana",
        ] {
            assert_eq!(reached("https://lab/dav/", refused), None, "{refused}");
        }
        for refused in ["https://evilicloud.com/", "https://evil.com?.icloud.com/"] {
            assert_eq!(reached("https://caldav.icloud.com/", refused), None);
        }
    }

    #[test]
    fn reminders_and_folders_are_not_counted_as_calendars_nor_people() {
        let calendar = |name: &str, kind: &str, holds: &str| {
            format!(
                "<d:response><d:href>/{name}/</d:href><d:propstat><d:prop>\
                 <d:resourcetype><d:collection/>{kind}</d:resourcetype>\
                 <c:supported-calendar-component-set>{holds}</c:supported-calendar-component-set>\
                 </d:prop></d:propstat></d:response>"
            )
        };
        let answer = format!(
            "<d:multistatus xmlns:d=\"DAV:\" xmlns:c=\"{CALDAV}\">{}{}{}{}\
             <d:response><d:href>/ana.vcf</d:href></d:response></d:multistatus>",
            calendar("home", "", ""),
            calendar("work", "<c:calendar/>", "<c:comp name=\"VEVENT\"/>"),
            calendar("lists", "<c:calendar/>", "<c:comp name=\"VTODO\"/>"),
            calendar("old", "<c:calendar/>", ""),
        );
        assert_eq!(
            collections(&answer, CALDAV, "calendar").unwrap(),
            ["/work/", "/old/"]
        );
        assert_eq!(entries(&answer).unwrap(), 1);
    }

    #[test]
    fn what_the_tools_tell_is_read_as_they_write_it() {
        assert_eq!(unseen("* STATUS INBOX (UNSEEN 12)\r\n"), Some(12));
        assert_eq!(unseen("* STATUS INBOX (MESSAGES 3)\r\n"), None);
        assert_eq!(
            quota("* QUOTAROOT INBOX \"\"\r\n* QUOTA \"\" (STORAGE 6 15)\r\n"),
            Some(Space {
                used: 6 * 1024,
                size: 15 * 1024
            })
        );
        assert_eq!(quota("* QUOTAROOT INBOX\r\n"), None);
        let told =
            "uri: davs://lab/\nlocal path: /run/user/1/gvfs/dav:host=lab\n  filesystem::size: 50\n";
        assert_eq!(attribute(told, "filesystem::size:"), Some("50"));
        assert_eq!(
            attribute(told, "local path:"),
            Some("/run/user/1/gvfs/dav:host=lab")
        );
        assert!(
            Space {
                used: 91,
                size: 100
            }
            .is_low()
        );
        assert!(
            !Space {
                used: 90,
                size: 100
            }
            .is_low()
        );
    }
}
