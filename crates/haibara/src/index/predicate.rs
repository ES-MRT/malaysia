use std::collections::HashSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ctappearance::query::{Comparison, Flags, Operator, Predicate, Time, Value, escape};

use super::content;
use super::fold::{fold, strip};
use super::volume::{Kind, Match, Query, Volume};
use super::words::Words;

const APPLE_EPOCH: i64 = 978_307_200;
const NANOSECONDS: i64 = 1_000_000_000;
const MAX_OFFSET: i64 = 1_000_000;

#[derive(Clone, Copy)]
enum Field {
    Name,
    Tags,
    NameOrTags,
    Path,
}

#[derive(Clone, Copy)]
enum Measure {
    Size,
    Modified,
}

enum Attribute {
    Text(Field),
    Types { tree: bool },
    Measure(Measure),
    Content,
    Missing,
}

enum Node {
    All(Vec<Node>),
    Any(Vec<Node>),
    Not(Box<Node>),
    Text(Field, Pattern),
    Types { mask: u128, tree: bool },
    Number(Measure, Operator, i64),
    Content(usize),
    Never,
}

#[derive(Clone, Copy, PartialEq)]
enum Token {
    Char(char),
    One,
    Many,
}

#[derive(Clone)]
pub(super) struct Pattern {
    tokens: Vec<Token>,
    flags: Flags,
}

pub struct Prepared {
    node: Node,
    contents: Vec<Pattern>,
    pub(super) needle: String,
    pub(super) tag: Option<Pattern>,
    pub(super) content: Option<usize>,
}

impl Prepared {
    pub fn new(query: &Query) -> Result<Self, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        let mut contents = Vec::new();
        let node = compile(&Predicate::All(parts(query)), now, &mut contents)?;
        let top: &[Node] = match &node {
            Node::All(parts) => parts,
            _ => std::slice::from_ref(&node),
        };
        let needle = top
            .iter()
            .filter_map(|part| match part {
                Node::Text(Field::Name, pattern) => Some(pattern.needle()),
                _ => None,
            })
            .max_by_key(String::len)
            .unwrap_or_default();
        let tag = top.iter().find_map(|part| match part {
            Node::Text(Field::Tags, pattern) => Some(pattern.clone()),
            _ => None,
        });
        let content = top.iter().find_map(|part| match part {
            Node::Content(at) => Some(*at),
            _ => None,
        });
        Ok(Self {
            node,
            contents,
            needle,
            tag,
            content,
        })
    }

    pub(super) fn matched(&self, words: &Words) -> Vec<HashSet<u32>> {
        self.contents
            .iter()
            .map(|pattern| words.files_with(|word| pattern.matches(word, Some(word))))
            .collect()
    }

    pub(super) fn holds(
        &self,
        volume: &Volume,
        root: &Path,
        id: u32,
        matched: &[HashSet<u32>],
    ) -> bool {
        holds(&self.node, volume, root, id, matched)
    }
}

fn parts(query: &Query) -> Vec<Predicate> {
    let name = |pattern: String| {
        Predicate::compare(
            "kMDItemFSName",
            Operator::Equal,
            Value::text(&pattern, "cd"),
        )
    };
    let text = query.text.replace('\0', "");
    let mut parts: Vec<Predicate> = match query.mode {
        Match::Contains => text
            .split_whitespace()
            .map(|word| name(format!("*{}*", escape(word))))
            .collect(),
        Match::Prefix if text.is_empty() => Vec::new(),
        Match::Prefix => vec![name(format!("{}*", escape(&text)))],
    };
    if query.kinds != 0 {
        let kinds = [
            (Kind::File, "kMDItemContentTypeTree", "public.data"),
            (Kind::Folder, "kMDItemContentTypeTree", "public.folder"),
            (Kind::Link, "kMDItemContentTypeTree", "public.symlink"),
            (Kind::Other, "kMDItemContentType", "public.item"),
        ];
        parts.push(Predicate::Any(
            kinds
                .into_iter()
                .filter(|(kind, _, _)| query.kinds & kind.bit() != 0)
                .map(|(_, attribute, name)| {
                    Predicate::compare(attribute, Operator::Equal, Value::text(name, ""))
                })
                .collect(),
        ));
    }
    if let Some(tag) = &query.tag {
        parts.push(Predicate::compare(
            "kMDItemUserTags",
            Operator::Equal,
            Value::text(&escape(tag), ""),
        ));
    }
    parts.extend(query.predicate.clone());
    parts
}

fn compile(predicate: &Predicate, now: i64, contents: &mut Vec<Pattern>) -> Result<Node, String> {
    let mut all = |parts: &[Predicate]| {
        parts
            .iter()
            .map(|part| compile(part, now, contents))
            .collect::<Result<Vec<Node>, String>>()
    };
    Ok(match predicate {
        Predicate::All(parts) => Node::All(all(parts)?),
        Predicate::Any(parts) => Node::Any(all(parts)?),
        Predicate::Not(inner) => Node::Not(Box::new(compile(inner, now, contents)?)),
        Predicate::Compare(comparison) => compare(comparison, now, contents)?,
    })
}

fn attribute(name: &str) -> Result<Attribute, String> {
    Ok(match name {
        "kMDItemFSName" | "kMDItemDisplayName" => Attribute::Text(Field::Name),
        "kMDItemUserTags" => Attribute::Text(Field::Tags),
        "*" => Attribute::Text(Field::NameOrTags),
        "kMDItemPath" => Attribute::Text(Field::Path),
        "kMDItemContentType" => Attribute::Types { tree: false },
        "kMDItemContentTypeTree" => Attribute::Types { tree: true },
        "kMDItemFSSize" | "kMDItemLogicalSize" => Attribute::Measure(Measure::Size),
        "kMDItemFSContentChangeDate" | "kMDItemContentModificationDate" => {
            Attribute::Measure(Measure::Modified)
        }
        "kMDItemTextContent" => Attribute::Content,
        _ if name.starts_with("kMDItem") => Attribute::Missing,
        _ => return Err(format!("unknown attribute {name}")),
    })
}

fn compare(comparison: &Comparison, now: i64, contents: &mut Vec<Pattern>) -> Result<Node, String> {
    let Comparison {
        attribute: name,
        operator,
        value,
    } = comparison;
    let text_operator = matches!(operator, Operator::Equal | Operator::NotEqual);
    let node = match (attribute(name)?, value) {
        (Attribute::Missing, _) => return Ok(Node::Never),
        (_, Value::Text { .. }) if !text_operator => {
            return Err(format!("{name}: text compares only with == and !="));
        }
        (Attribute::Text(field), Value::Text { pattern, flags }) => {
            Node::Text(field, Pattern::new(pattern, *flags))
        }
        (Attribute::Content, Value::Text { pattern, flags }) => {
            let folded = Flags {
                case: true,
                diacritics: true,
                ..*flags
            };
            contents.push(Pattern::new(pattern, folded));
            Node::Content(contents.len() - 1)
        }
        (Attribute::Types { tree }, Value::Text { pattern, flags }) => {
            let pattern = Pattern::new(pattern, *flags);
            let mask = content::names()
                .enumerate()
                .filter(|(_, type_name)| pattern.matches(type_name, None))
                .fold(0, |mask, (at, _)| mask | 1 << at);
            Node::Types { mask, tree }
        }
        (Attribute::Measure(Measure::Size), Value::Number(number)) => {
            return Ok(Node::Number(Measure::Size, *operator, *number as i64));
        }
        (Attribute::Measure(Measure::Modified), Value::Number(number)) => {
            let seconds = (*number as i64).saturating_add(APPLE_EPOCH);
            return Ok(Node::Number(
                Measure::Modified,
                *operator,
                seconds.saturating_mul(NANOSECONDS),
            ));
        }
        (Attribute::Measure(Measure::Modified), Value::Time(time)) => {
            let seconds =
                resolve(time, now).ok_or_else(|| format!("{name}: unreadable date {value}"))?;
            return Ok(Node::Number(
                Measure::Modified,
                *operator,
                seconds.saturating_mul(NANOSECONDS),
            ));
        }
        _ => return Err(format!("{name} does not compare with {value}")),
    };
    Ok(match operator {
        Operator::NotEqual => Node::Not(Box::new(node)),
        _ => node,
    })
}

fn holds(node: &Node, volume: &Volume, root: &Path, id: u32, matched: &[HashSet<u32>]) -> bool {
    match node {
        Node::All(parts) => parts
            .iter()
            .all(|part| holds(part, volume, root, id, matched)),
        Node::Any(parts) => parts
            .iter()
            .any(|part| holds(part, volume, root, id, matched)),
        Node::Not(inner) => !holds(inner, volume, root, id, matched),
        Node::Never => false,
        Node::Content(at) => matched[*at].contains(&id),
        Node::Text(field, pattern) => {
            let name = || {
                let raw = String::from_utf8_lossy(volume.name(id));
                pattern.matches(&raw, Some(volume.folded_name(id)))
            };
            let tags = || volume.tags_of(id).any(|tag| pattern.matches(tag, None));
            match field {
                Field::Name => name(),
                Field::Tags => tags(),
                Field::NameOrTags => name() || tags(),
                Field::Path => pattern.matches(&volume.path(root, id).to_string_lossy(), None),
            }
        }
        Node::Types { mask, tree } => {
            let found = content::of(volume.kind(id), volume.name(id));
            let types = match tree {
                true => content::tree(found),
                false => 1 << found,
            };
            types & mask != 0
        }
        Node::Number(measure, operator, against) => {
            let value = match measure {
                Measure::Size => i64::try_from(volume.size[id as usize]).unwrap_or(i64::MAX),
                Measure::Modified => volume.stamp(id),
            };
            match operator {
                Operator::Equal => value == *against,
                Operator::NotEqual => value != *against,
                Operator::Less => value < *against,
                Operator::LessOrEqual => value <= *against,
                Operator::Greater => value > *against,
                Operator::GreaterOrEqual => value >= *against,
            }
        }
    }
}

impl Pattern {
    fn new(pattern: &str, flags: Flags) -> Self {
        let mut tokens = Vec::new();
        let mut run = String::new();
        let flush = |run: &mut String, tokens: &mut Vec<Token>| {
            tokens.extend(
                strip(run, flags.case, flags.diacritics)
                    .chars()
                    .map(Token::Char),
            );
            run.clear();
        };
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => run.extend(chars.next()),
                '*' | '?' => {
                    flush(&mut run, &mut tokens);
                    let token = if c == '*' { Token::Many } else { Token::One };
                    if !(token == Token::Many && tokens.last() == Some(&Token::Many)) {
                        tokens.push(token);
                    }
                }
                _ => run.push(c),
            }
        }
        flush(&mut run, &mut tokens);
        Self { tokens, flags }
    }

    fn needle(&self) -> String {
        self.tokens
            .split(|token| !matches!(token, Token::Char(_)))
            .map(|run| {
                let literal: String = run
                    .iter()
                    .filter_map(|token| match token {
                        Token::Char(c) => Some(*c),
                        _ => None,
                    })
                    .collect();
                fold(&literal)
            })
            .max_by_key(String::len)
            .unwrap_or_default()
    }

    pub fn matches(&self, raw: &str, folded: Option<&str>) -> bool {
        let Flags {
            case, diacritics, ..
        } = self.flags;
        if self.flags.word {
            return word_starts(raw)
                .any(|at| glob(&self.tokens, &strip(&raw[at..], case, diacritics)));
        }
        match (case, diacritics, folded) {
            (false, false, _) => glob(&self.tokens, raw),
            (true, true, Some(folded)) => glob(&self.tokens, folded),
            _ => glob(&self.tokens, &strip(raw, case, diacritics)),
        }
    }
}

fn word_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut previous: Option<char> = None;
    text.char_indices()
        .filter(move |&(_, c)| {
            let start = c.is_alphanumeric()
                && previous.is_none_or(|before| {
                    !before.is_alphanumeric() || (before.is_lowercase() && c.is_uppercase())
                });
            previous = Some(c);
            start
        })
        .map(|(at, _)| at)
}

fn glob(tokens: &[Token], text: &str) -> bool {
    let (mut token, mut at) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while let Some(c) = text[at..].chars().next() {
        match tokens.get(token) {
            Some(Token::Many) => {
                star = Some((token, at));
                token += 1;
                continue;
            }
            Some(Token::One) => {
                token += 1;
                at += c.len_utf8();
                continue;
            }
            Some(Token::Char(expected)) if *expected == c => {
                token += 1;
                at += c.len_utf8();
                continue;
            }
            _ => {}
        }
        let Some((star_token, star_at)) = star else {
            return false;
        };
        let skipped = text[star_at..].chars().next().map_or(1, char::len_utf8);
        star = Some((star_token, star_at + skipped));
        token = star_token + 1;
        at = star_at + skipped;
    }
    tokens[token..].iter().all(|token| *token == Token::Many)
}

fn local(seconds: i64) -> libc::tm {
    let mut tm = malaysia_config::local_time(seconds);
    tm.tm_hour = 0;
    tm.tm_min = 0;
    tm.tm_sec = 0;
    tm.tm_isdst = -1;
    tm
}

fn offset(offset: i64) -> Option<i32> {
    i32::try_from(offset)
        .ok()
        .filter(|_| offset.abs() <= MAX_OFFSET)
}

fn resolve(time: &Time, now: i64) -> Option<i64> {
    let mut tm = local(now);
    match time {
        Time::Now(seconds) => return now.checked_add(*seconds),
        Time::Iso(text) => return iso(text),
        Time::Today(days) => tm.tm_mday += offset(*days)?,
        Time::ThisWeek(weeks) => tm.tm_mday += offset(*weeks)?.checked_mul(7)? - tm.tm_wday,
        Time::ThisMonth(months) => {
            tm.tm_mday = 1;
            tm.tm_mon += offset(*months)?;
        }
        Time::ThisYear(years) => {
            tm.tm_mday = 1;
            tm.tm_mon = 0;
            tm.tm_year += offset(*years)?;
        }
    }
    Some(seconds(&mut tm, false))
}

fn blank() -> libc::tm {
    unsafe { std::mem::zeroed() }
}

fn seconds(tm: &mut libc::tm, utc: bool) -> i64 {
    (unsafe {
        match utc {
            true => libc::timegm(tm),
            false => libc::mktime(tm),
        }
    }) as i64
}

fn iso(text: &str) -> Option<i64> {
    let number = |text: &str| text.parse::<i32>().ok();
    let (date, time) = text.split_once('T').unwrap_or((text, ""));
    let mut fields = date.splitn(3, '-').map(number);
    let mut tm = blank();
    tm.tm_year = fields.next()?? - 1900;
    tm.tm_mon = fields.next()?? - 1;
    tm.tm_mday = fields.next()??;
    tm.tm_isdst = -1;
    if !(0..12).contains(&tm.tm_mon) || !(1..=31).contains(&tm.tm_mday) {
        return None;
    }
    let zone_at = time.find(['Z', '+', '-']).unwrap_or(time.len());
    let (clock, zone) = time.split_at(zone_at);
    if !clock.is_empty() {
        let mut fields = clock.splitn(3, ':');
        tm.tm_hour = number(fields.next()?)?;
        tm.tm_min = number(fields.next()?)?;
        tm.tm_sec = fields
            .next()
            .map_or(Some(0), |seconds| number(seconds.split('.').next()?))?;
    }
    let shift = match zone.split_at(zone.len().min(1)) {
        ("", _) => return Some(seconds(&mut tm, false)),
        ("Z", "") => 0,
        (sign @ ("+" | "-"), rest) => {
            let (hours, minutes) = rest.split_once(':').unwrap_or((rest, "0"));
            let below = |text, limit| number(text).filter(|value| (0..limit).contains(value));
            let shift = below(hours, 24)? * 3600 + below(minutes, 60)? * 60;
            if sign == "+" { shift } else { -shift }
        }
        _ => return None,
    };
    Some(seconds(&mut tm, true) - i64::from(shift))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::volume::ROOT;
    use crate::index::volume::tests::{child, sample};

    fn find(volume: &Volume, predicate: &str) -> Vec<String> {
        let query = Query {
            predicate: Some(ctappearance::query::parse(predicate).unwrap()),
            ..Query::default()
        };
        let prepared = Prepared::new(&query).unwrap();
        volume
            .find(&prepared, Path::new("/r"), ROOT, 1, &[])
            .into_iter()
            .map(|id| volume.path(Path::new("/r"), id).display().to_string())
            .collect()
    }

    #[test]
    fn text_content_matches_folded_words_alone_or_beside_names() {
        let volume = sample();
        let readme = volume.lookup(Path::new("README")).unwrap();
        let mut words = Words::default();
        let seen = super::super::words::Seen { stamp: 1, size: 1 };
        words.set(
            readme,
            seen,
            &super::super::words::tokens("Informe del Ñandú"),
        );
        let find = |predicate: &str| {
            let query = Query {
                predicate: Some(ctappearance::query::parse(predicate).unwrap()),
                ..Query::default()
            };
            let prepared = Prepared::new(&query).unwrap();
            let matched = prepared.matched(&words);
            let mut found: Vec<String> = volume
                .find(&prepared, Path::new("/r"), ROOT, 1, &matched)
                .into_iter()
                .map(|id| volume.path(Path::new("/r"), id).display().to_string())
                .collect();
            found.sort();
            found
        };
        assert_eq!(find(r#"kMDItemTextContent == "ÑAN*"cdw"#), ["/r/README"]);
        assert_eq!(find(r#"kMDItemTextContent == "informe""#), ["/r/README"]);
        assert!(find(r#"kMDItemTextContent == "nada*"cdw"#).is_empty());
        assert_eq!(
            find(r#"kMDItemFSName == "*e*"cd || kMDItemTextContent == "nandu*"cdw"#),
            find(r#"kMDItemFSName == "*e*"cd"#)
        );
        assert!(
            find(r#"kMDItemFSName == "*zzz*"cd || kMDItemTextContent == "nandu*"cdw"#)
                == ["/r/README"]
        );
    }

    fn pattern(pattern: &str, flags: &str) -> Pattern {
        let Value::Text { pattern, flags } = Value::text(pattern, flags) else {
            unreachable!()
        };
        Pattern::new(&pattern, flags)
    }

    #[test]
    fn patterns_honour_wildcards_escapes_case_accents_and_word_starts() {
        assert!(pattern("*caf?*", "cd").matches("Mi Café.txt", None));
        assert!(pattern("*CAFÉ*", "c").matches("mi café", None));
        assert!(!pattern("*CAFE*", "c").matches("mi café", None));
        assert!(!pattern("*cafe*", "").matches("Café", None));
        assert!(pattern("Caf*", "").matches("Café", None));
        assert!(pattern(r"a\*b", "").matches("a*b", None));
        assert!(!pattern(r"a\*b", "").matches("axxb", None));
        assert!(pattern("rep*", "cw").matches("myReport.pdf", None));
        assert!(pattern("rep*", "cw").matches("old report", None));
        assert!(!pattern("port*", "cw").matches("myReport.pdf", None));
        assert!(pattern("*a*a*a*a*b", "").matches(&format!("{}b", "a".repeat(200)), None));
        assert!(!pattern("*a*a*a*a*b", "").matches(&"a".repeat(200), None));
        assert_eq!(pattern("*Ñandú*.TXT", "cd").needle(), "nandu");
    }

    #[test]
    fn predicates_compare_names_types_sizes_dates_and_tags() {
        let volume = sample();
        assert_eq!(
            find(
                &volume,
                r#"kMDItemFSName == "*e*"cd && kMDItemContentTypeTree == "public.text""#
            ),
            ["/r/Docs/Café.txt", "/r/Docs/Notes.md"]
        );
        assert_eq!(
            find(&volume, r#"kMDItemContentTypeTree == "com.adobe.pdf""#),
            ["/r/Docs/Deep/report.pdf"]
        );
        assert_eq!(
            find(&volume, r#"kMDItemContentType == "public.folder""#),
            ["/r/Docs", "/r/Docs/Deep"]
        );
        assert_eq!(
            find(&volume, "kMDItemFSSize >= 9 && kMDItemFSSize < 10"),
            ["/r/Docs/Café.txt"]
        );
        assert_eq!(
            find(
                &volume,
                r#"kMDItemUserTags == "red"c || (* == "readme"c && !(kMDItemFSSize > 6))"#
            ),
            ["/r/README", "/r/Docs/Notes.md"]
        );
        assert_eq!(
            find(
                &volume,
                "kMDItemFSContentChangeDate < $time.iso(1970-01-02T00:00:00Z) && kMDItemFSName == \"r*\"c"
            ),
            ["/r/README", "/r/Docs/Deep/report.pdf"]
        );
        assert!(find(&volume, "kMDItemFSContentChangeDate >= $time.today(-7)").is_empty());
        assert!(find(&volume, r#"kMDItemAuthors == "x""#).is_empty());
        assert_eq!(
            find(
                &volume,
                r#"!(kMDItemAuthors == "x") && kMDItemFSName == "link""#
            ),
            ["/r/link"]
        );
        let mut stamped = Volume::default();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        stamped.apply(
            ROOT,
            1,
            vec![
                child("new", Kind::File, now * NANOSECONDS),
                child("old", Kind::File, (now - 9 * 86_400) * NANOSECONDS),
            ],
        );
        assert_eq!(
            find(&stamped, "kMDItemFSContentChangeDate >= $time.today(-7)"),
            ["/r/new"]
        );
        assert_eq!(
            find(
                &stamped,
                "InRange(kMDItemFSContentChangeDate, $time.now(-864000), $time.now(-86400))"
            ),
            ["/r/old"]
        );
    }

    #[test]
    fn a_predicate_the_index_cannot_read_is_refused_with_its_reason() {
        let error = |predicate: &str| {
            Prepared::new(&Query {
                predicate: Some(ctappearance::query::parse(predicate).unwrap()),
                ..Query::default()
            })
            .err()
            .unwrap()
        };
        assert_eq!(error("color == 1"), "unknown attribute color");
        assert_eq!(
            error(r#"kMDItemFSName > "a""#),
            "kMDItemFSName: text compares only with == and !="
        );
        assert_eq!(
            error("kMDItemFSSize == $time.now"),
            "kMDItemFSSize does not compare with $time.now(0)"
        );
        assert_eq!(
            error("kMDItemFSContentChangeDate > $time.iso(2026-13-01)"),
            "kMDItemFSContentChangeDate: unreadable date $time.iso(2026-13-01)"
        );
        assert_eq!(
            error("kMDItemFSContentChangeDate > $time.iso(2026-01-01T00:00:00+999999999)"),
            "kMDItemFSContentChangeDate: unreadable date $time.iso(2026-01-01T00:00:00+999999999)"
        );
        assert_eq!(
            iso("2026-01-01T00:00:00+23:59"),
            iso("2025-12-31T00:01:00Z")
        );
        assert_eq!(iso("2026-01-01T00:00:00+24"), None);
        assert_eq!(iso("2026-01-01T00:00:00+01:60"), None);
    }
}
