use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use bk::date::CivilDate;
use malaysia_config::WidgetKind;

use super::clock::offset;
use super::events::{DAY, civil};
use super::listing::{Action, Lead, Listing, Row};
use crate::localize::tr;

const LONGEST: u64 = 1 << 20;
const TEXTS: [&str; 3] = ["md", "txt", "text"];
const LINKS: [&str; 3] = ["desktop", "url", "webloc"];
const CARDS: [&str; 1] = ["vcf"];
const OPEN_TASKS: [&str; 2] = ["- [ ] ", "* [ ] "];
const DONE_TASKS: [&str; 4] = ["- [x] ", "- [X] ", "* [x] ", "* [X] "];

pub(super) fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
}

pub(super) fn user_folder(kind: &str, usual: &str) -> Option<PathBuf> {
    ctappearance::xdg::user_dirs()
        .into_iter()
        .find_map(|(name, path)| (name == kind).then_some(path))
        .or_else(|| Some(ctappearance::xdg::home()?.join(usual)))
}

fn folder_name(kind: WidgetKind) -> Option<&'static str> {
    Some(match kind {
        WidgetKind::UpNext | WidgetKind::Events => "Calendars",
        WidgetKind::Reminders => "Reminders",
        WidgetKind::Note | WidgetKind::Notes | WidgetKind::QuickNote => "Notes",
        WidgetKind::Contact => "Contacts",
        WidgetKind::Journal => "Journal",
        WidgetKind::ReadingList => "Reading List",
        WidgetKind::Shortcuts => "Shortcuts",
        _ => return None,
    })
}

pub(super) fn folder(kind: WidgetKind) -> Option<PathBuf> {
    let name = folder_name(kind)?;
    Some(user_folder("DOCUMENTS", "Documents")?.join(name))
}

pub(super) fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extensions.contains(&&*extension.to_lowercase()))
}

pub(super) fn text_of(path: &Path) -> Option<String> {
    text_within(path, LONGEST)
}

pub(super) fn text_within(path: &Path, longest: u64) -> Option<String> {
    let size = fs::metadata(path).ok().filter(fs::Metadata::is_file)?.len();
    let bytes = (size <= longest).then(|| fs::read(path))?.ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn is_script(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o100 != 0)
}

pub(super) fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn files(kind: WidgetKind) -> Vec<PathBuf> {
    let Some(folder) = folder(kind) else {
        return Vec::new();
    };
    let wanted = |path: &PathBuf| {
        !stem(path).starts_with('.')
            && match kind {
                WidgetKind::Shortcuts => is_script(path),
                WidgetKind::ReadingList => has_extension(path, &LINKS),
                WidgetKind::Contact => has_extension(path, &CARDS),
                _ => has_extension(path, &TEXTS),
            }
    };
    let mut files: Vec<PathBuf> = entries(&folder).filter(wanted).collect();
    files.sort_by_key(|path| stem(path).to_lowercase());
    files
}

fn newest_first(kind: WidgetKind) -> Vec<PathBuf> {
    let mut files = files(kind);
    files.sort_by_cached_key(|path| {
        std::cmp::Reverse(
            fs::metadata(path)
                .and_then(|file| file.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH),
        )
    });
    files
}

fn chosen(kind: WidgetKind, source: &str) -> Vec<PathBuf> {
    let mut files = files(kind);
    if !source.is_empty() {
        files.retain(|path| stem(path) == source);
    }
    files
}

fn task(line: &str) -> Option<(bool, &str)> {
    let line = line.trim();
    let after = |marks: &[&str]| marks.iter().find_map(|mark| line.strip_prefix(mark));
    after(&OPEN_TASKS)
        .map(|title| (false, title))
        .or_else(|| after(&DONE_TASKS).map(|title| (true, title)))
}

pub(super) fn reminders(source: &str) -> Listing {
    let mut rows = Vec::new();
    let lists = chosen(WidgetKind::Reminders, source);
    let empty = match lists.is_empty() {
        true => tr!("widget-reminders-empty"),
        false => tr!("widget-reminders-none"),
    };
    for path in lists {
        let text = text_of(&path).unwrap_or_default();
        let list = stem(&path);
        rows.extend(text.lines().filter_map(|line| {
            let (done, title) = task(line)?;
            Some(Row {
                lead: Lead::Check(done),
                title: title.to_owned(),
                detail: match source.is_empty() {
                    true => list.clone(),
                    false => String::new(),
                },
                action: Some(Action::Toggle(path.clone(), line.to_owned())),
                ..Row::default()
            })
        }));
    }
    rows.sort_by_key(|row| matches!(row.lead, Lead::Check(true)));
    let left = rows
        .iter()
        .filter(|row| matches!(row.lead, Lead::Check(false)));
    Listing {
        heading: match source.is_empty() {
            true => tr!("widget-reminders").to_owned(),
            false => source.to_owned(),
        },
        note: left.count().to_string(),
        rows,
        whole: Some(Action::Folder(WidgetKind::Reminders)),
        empty,
        ..Listing::default()
    }
}

fn toggled(text: &str, line: &str) -> Option<String> {
    let (done, _) = task(line)?;
    let (from, to) = match done {
        true => ('x', "[ ]"),
        false => (' ', "[x]"),
    };
    let mark = line.to_lowercase().find(&format!("[{from}]"))?;
    let changed = format!("{}{to}{}", &line[..mark], &line[mark + 3..]);
    let start = text
        .split_inclusive('\n')
        .scan(0, |at, piece| {
            let start = *at;
            *at += piece.len();
            Some((start, piece))
        })
        .find(|(_, piece)| piece.trim_end_matches(['\n', '\r']) == line)?
        .0;
    Some(format!(
        "{}{changed}{}",
        &text[..start],
        &text[start + line.len()..]
    ))
}

pub(super) fn toggle(path: &Path, line: &str) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let text = fs::read_to_string(path)?;
    let Some(text) = toggled(&text, line) else {
        return Ok(());
    };
    let mode = fs::metadata(path)?.permissions().mode() & 0o777;
    ctappearance::replace_file(&path.canonicalize()?, text.as_bytes(), mode)
}

fn written_day(path: &Path) -> String {
    let since = fs::metadata(path)
        .and_then(|file| file.modified())
        .ok()
        .and_then(|written| written.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs() as i64);
    let (year, month, day) = civil((since + offset("", since)).div_euclid(DAY));
    tr!(
        "widget-day-in-digits",
        year = format!("{:02}", year % 100),
        month = format!("{month:02}"),
        day = format!("{day:02}")
    )
}

fn first_line(text: &str) -> &str {
    text.lines()
        .map(|line| line.trim_start_matches('#').trim())
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

fn rest(text: &str) -> String {
    let mut lines = text.lines().skip_while(|line| line.trim().is_empty());
    lines.next();
    let lines: Vec<&str> = lines.skip_while(|line| line.trim().is_empty()).collect();
    lines.join("\n").trim_end().to_owned()
}

pub(super) fn note(source: &str) -> Listing {
    let path = match source.is_empty() {
        true => newest_first(WidgetKind::Note).into_iter().next(),
        false => chosen(WidgetKind::Note, source).into_iter().next(),
    };
    let Some(path) = path else {
        return Listing {
            heading: tr!("widget-notes").to_owned(),
            whole: Some(Action::Folder(WidgetKind::Note)),
            empty: tr!("widget-notes-empty"),
            ..Listing::default()
        };
    };
    let text = text_of(&path).unwrap_or_default();
    Listing {
        heading: match first_line(&text) {
            "" => stem(&path),
            title => title.to_owned(),
        },
        body: rest(&text),
        note: written_day(&path),
        whole: Some(Action::File(path)),
        ..Listing::default()
    }
}

pub(super) fn notes() -> Listing {
    let notes = newest_first(WidgetKind::Notes);
    Listing {
        heading: tr!("widget-notes").to_owned(),
        rows: notes
            .into_iter()
            .take(super::listing::MOST_ROWS)
            .map(|path| {
                let text = text_of(&path).unwrap_or_default();
                Row {
                    title: match first_line(&text) {
                        "" => stem(&path),
                        title => title.to_owned(),
                    },
                    detail: first_line(&rest(&text)).to_owned(),
                    note: written_day(&path),
                    action: Some(Action::File(path)),
                    ..Row::default()
                }
            })
            .collect(),
        whole: Some(Action::Folder(WidgetKind::Notes)),
        empty: tr!("widget-notes-empty"),
        ..Listing::default()
    }
}

pub(super) fn quick_note() -> Listing {
    Listing {
        heading: tr!("widget-quick-note").to_owned(),
        body: tr!("widget-quick-note-write").to_owned(),
        whole: Some(Action::NewNote),
        ..Listing::default()
    }
}

pub(super) fn new_note() -> Option<PathBuf> {
    let CivilDate { year, month, day } = CivilDate::today();
    let (hour, minute) = ctappearance::local_clock().unwrap_or_default();
    let title = tr!("widget-quick-note");
    let name = format!("{title} {year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.md");
    Some(folder(WidgetKind::QuickNote)?.join(name))
}

fn written_on(day: CivilDate) -> Option<PathBuf> {
    let CivilDate { year, month, day } = day;
    Some(folder(WidgetKind::Journal)?.join(format!("{year:04}-{month:02}-{day:02}.md")))
}

pub(super) fn journal() -> Listing {
    let today = CivilDate::today();
    let written = |day| {
        written_on(day)
            .is_some_and(|path| text_of(&path).is_some_and(|text| !text.trim().is_empty()))
    };
    let since = i64::from(!written(today));
    let streak = (since..).take_while(|&ago| written(today.add_days(-ago)));
    let text = written_on(today)
        .and_then(|path| text_of(&path))
        .unwrap_or_default();
    Listing {
        heading: tr!("widget-journal").to_owned(),
        note: tr!("widget-journal-streak", days = streak.count()),
        body: match text.trim() {
            "" => tr!("widget-journal-write").to_owned(),
            text => text.to_owned(),
        },
        whole: written_on(today).map(Action::New),
        ..Listing::default()
    }
}

fn link_in(text: &str) -> Option<String> {
    let url = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("URL="))
        .or_else(|| Some(text.split_once("<string>")?.1.split_once("</string>")?.0))?;
    let url = url.trim().replace("&amp;", "&");
    url.starts_with("http").then_some(url)
}

fn host(url: &str) -> &str {
    let host = url.split('/').nth(2).unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}

pub(super) fn reading_list() -> Listing {
    Listing {
        heading: tr!("widget-reading-list").to_owned(),
        rows: newest_first(WidgetKind::ReadingList)
            .into_iter()
            .take(super::listing::MOST_ROWS)
            .filter_map(|path| {
                let url = link_in(&text_of(&path)?)?;
                Some(Row {
                    title: stem(&path),
                    detail: host(&url).to_owned(),
                    action: Some(Action::Link(url)),
                    ..Row::default()
                })
            })
            .collect(),
        whole: Some(Action::Folder(WidgetKind::ReadingList)),
        empty: tr!("widget-reading-list-empty"),
        ..Listing::default()
    }
}

pub(super) fn shortcuts(source: &str) -> Listing {
    Listing {
        heading: tr!("widget-shortcuts").to_owned(),
        rows: chosen(WidgetKind::Shortcuts, source)
            .into_iter()
            .map(|path| Row {
                lead: Lead::Play,
                title: stem(&path),
                action: Some(Action::Run(path)),
                ..Row::default()
            })
            .collect(),
        whole: Some(Action::Folder(WidgetKind::Shortcuts)),
        empty: tr!("widget-shortcuts-empty"),
        ..Listing::default()
    }
}

pub(super) fn run(script: &Path) -> io::Result<()> {
    let status = Command::new("systemd-run")
        .args(["--user", "--collect", "--quiet", "--"])
        .arg(script)
        .status()?;
    match status.success() {
        true => Ok(()),
        false => Err(io::Error::other(status.to_string())),
    }
}

fn unfolded(card: &str) -> String {
    card.replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "")
}

fn card_values<'a>(card: &'a str, wanted: &'a str) -> impl Iterator<Item = String> + 'a {
    card.lines().filter_map(move |line| {
        let (name, value) = line.split_once(':')?;
        let name = name.split(';').next()?.rsplit('.').next()?;
        name.eq_ignore_ascii_case(wanted)
            .then(|| value.trim().replace("\\,", ",").replace("\\;", ";"))
    })
}

pub(super) fn contact(source: &str) -> Listing {
    let card = chosen(WidgetKind::Contact, source)
        .into_iter()
        .next()
        .and_then(|path| Some((stem(&path), unfolded(&text_of(&path)?))));
    let Some((file, card)) = card else {
        return Listing {
            heading: tr!("widget-contacts").to_owned(),
            whole: Some(Action::Folder(WidgetKind::Contact)),
            empty: tr!("widget-contacts-empty"),
            ..Listing::default()
        };
    };
    let name = card_values(&card, "FN").next().unwrap_or(file);
    let reach = |field: &'static str, scheme: &'static str| {
        let rows: Vec<Row> = card_values(&card, field)
            .map(|value| value.trim_start_matches("tel:").to_owned())
            .map(|value| Row {
                action: Some(Action::Link(format!("{scheme}:{}", value.replace(' ', "")))),
                title: value,
                ..Row::default()
            })
            .collect();
        rows
    };
    Listing {
        initials: name
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase(),
        heading: name,
        rows: [reach("TEL", "tel"), reach("EMAIL", "mailto")].concat(),
        ..Listing::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_a_reminder_changes_its_mark_and_nothing_else() {
        let list = "# Home\r\n- [ ] Milk [x]\r\n- [ ] Milk\r\n  * [X] Bread\n";
        let checked = toggled(list, "- [ ] Milk").expect("it is in the list");
        assert_eq!(
            checked,
            "# Home\r\n- [ ] Milk [x]\r\n- [x] Milk\r\n  * [X] Bread\n"
        );
        assert_eq!(toggled(&checked, "- [x] Milk").as_deref(), Some(list));
        assert!(toggled(list, "- [ ] Eggs").is_none());
        assert_eq!(
            toggled(list, "  * [X] Bread").as_deref(),
            Some("# Home\r\n- [ ] Milk [x]\r\n- [ ] Milk\r\n  * [ ] Bread\n")
        );
    }

    #[test]
    fn a_link_is_read_from_each_kind_of_link_file() {
        for file in [
            "[Desktop Entry]\nType=Link\nURL=https://example.org/a?b=1&c=2\n",
            "[InternetShortcut]\r\nURL=https://example.org/a?b=1&c=2\r\n",
            "<plist><dict><key>URL</key><string>https://example.org/a?b=1&amp;c=2</string></dict></plist>",
        ] {
            assert_eq!(
                link_in(file).as_deref(),
                Some("https://example.org/a?b=1&c=2")
            );
        }
        assert!(link_in("URL=file:///etc/passwd").is_none());
    }
}
