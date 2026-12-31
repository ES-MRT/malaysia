use std::path::{Path, PathBuf};

use ctappearance::{language, xdg};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use crate::shared::base::apps::{App, themed_icon};

#[derive(Clone)]
pub struct AppInfo {
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub developer: Option<String>,
    pub license: Option<String>,
    pub url: Option<String>,
    pub icon: Option<PathBuf>,
}

#[derive(Default, PartialEq, Debug)]
struct Metainfo {
    summary: Option<String>,
    version: Option<String>,
    developer: Option<String>,
    license: Option<String>,
    url: Option<String>,
}

impl AppInfo {
    pub fn of(app: &App) -> AppInfo {
        let languages = language::requested_languages(None, language::locale_languages);
        let metainfo = metainfo_texts(app)
            .next()
            .map(|xml| metainfo(&xml, &languages))
            .unwrap_or_default();
        let snap = snap_yaml(&app.entry.path);
        AppInfo {
            name: app.name.clone(),
            description: app
                .entry
                .comment
                .clone()
                .or(metainfo.summary)
                .or_else(|| snap_field(snap.as_deref(), "summary")),
            version: metainfo
                .version
                .or_else(|| snap_field(snap.as_deref(), "version")),
            developer: metainfo.developer,
            license: metainfo.license,
            url: metainfo.url,
            icon: app
                .icon_document()
                .or_else(|| app.icon())
                .or_else(|| themed_icon("application-x-executable")),
        }
    }
}

fn metainfo_texts(app: &App) -> impl Iterator<Item = String> {
    let names = [
        format!("{}.metainfo.xml", app.id),
        format!("{}.appdata.xml", app.id),
    ];
    let folders: Vec<PathBuf> = xdg::data_home()
        .into_iter()
        .chain(xdg::data_dirs())
        .chain(flatpak_share(&app.entry.path, &app.id))
        .flat_map(|dir| [dir.join("metainfo"), dir.join("appdata")])
        .collect();
    let named: Vec<String> = folders
        .iter()
        .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect();
    let launched = format!(
        "<launchable type=\"desktop-id\">{}.desktop</launchable>",
        app.id
    );
    let launching = folders
        .into_iter()
        .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
        .filter_map(|file| std::fs::read_to_string(file.path()).ok())
        .filter(move |xml| xml.contains(&launched));
    named.into_iter().chain(launching)
}

fn flatpak_share(desktop: &Path, id: &str) -> Option<PathBuf> {
    let root = desktop
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "flatpak"))?;
    Some(root.join(format!("app/{id}/current/active/files/share")))
}

fn snap_yaml(desktop: &Path) -> Option<String> {
    desktop
        .starts_with("/var/lib/snapd/desktop")
        .then_some(())?;
    let file = desktop.file_stem()?.to_str()?;
    let snap = file.split_once('_').map_or(file, |(snap, _)| snap);
    std::fs::read_to_string(format!("/snap/{snap}/current/meta/snap.yaml")).ok()
}

fn snap_field(yaml: Option<&str>, key: &str) -> Option<String> {
    yaml?.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        let value = value.trim_matches(|quote| quote == '\'' || quote == '"');
        (!value.is_empty()).then(|| value.to_owned())
    })
}

fn attribute(start: &BytesStart, name: &[u8]) -> Option<String> {
    start
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.0 == name)
        .and_then(|attribute| attribute.normalized_value(XmlVersion::Implicit1_0).ok())
        .map(|value| value.into_owned())
}

fn language_rank(lang: Option<&str>, languages: &[String]) -> Option<usize> {
    let Some(lang) = lang else {
        return Some(languages.len());
    };
    let lang = lang.replace('-', "_");
    languages.iter().position(|wanted| {
        let wanted = wanted.replace('-', "_");
        lang == wanted || wanted.split('_').next() == Some(lang.as_str())
    })
}

fn metainfo(xml: &str, languages: &[String]) -> Metainfo {
    let mut reader = Reader::from_str(xml);
    let mut info = Metainfo::default();
    let mut path: Vec<Vec<u8>> = Vec::new();
    let (mut summary_rank, mut developer_rank) = (usize::MAX, usize::MAX);
    let mut pending: Option<(&[u8], usize, String)> = None;
    loop {
        let (start, empty) = match reader.read_event() {
            Ok(Event::Start(start)) => (start, false),
            Ok(Event::Empty(start)) => (start, true),
            Ok(Event::Text(text)) => {
                if let (Some((.., value)), Ok(text)) = (&mut pending, text.decode()) {
                    value.push_str(&text);
                }
                continue;
            }
            Ok(Event::GeneralRef(reference)) => {
                if let Some((.., value)) = &mut pending {
                    match reference.resolve_char_ref() {
                        Ok(Some(char)) => value.push(char),
                        _ => value.extend(
                            reference
                                .decode()
                                .ok()
                                .and_then(|name| resolve_predefined_entity(&name)),
                        ),
                    }
                }
                continue;
            }
            Ok(Event::End(_)) => {
                if let Some((field, rank, value)) = pending.take() {
                    let value = Some(value.trim().to_owned()).filter(|value| !value.is_empty());
                    match field {
                        b"summary" if rank < summary_rank => {
                            summary_rank = rank;
                            info.summary = value;
                        }
                        b"developer" if rank < developer_rank => {
                            developer_rank = rank;
                            info.developer = value;
                        }
                        b"project_license" => info.license = value,
                        b"url" => info.url = value,
                        _ => {}
                    }
                }
                path.pop();
                continue;
            }
            Ok(Event::Eof) | Err(_) => return info,
            _ => continue,
        };
        let name = start.name().0.to_vec();
        let parent = path.last().map(Vec::as_slice);
        let rank = || language_rank(attribute(&start, b"xml:lang").as_deref(), languages);
        let field: Option<(&[u8], usize)> = match (path.len(), parent, name.as_slice()) {
            (1, _, b"summary") => rank().map(|rank| (&b"summary"[..], rank)),
            (1, _, b"developer_name") | (2, Some(b"developer"), b"name") => {
                rank().map(|rank| (&b"developer"[..], rank))
            }
            (1, _, b"project_license") => Some((&b"project_license"[..], 0)),
            (1, _, b"url") if attribute(&start, b"type").as_deref() == Some("homepage") => {
                Some((&b"url"[..], 0))
            }
            (2, Some(b"releases"), b"release") => {
                info.version = info
                    .version
                    .take()
                    .or_else(|| attribute(&start, b"version"));
                None
            }
            _ => None,
        };
        if !empty {
            pending = field.map(|(field, rank)| (field, rank, String::new()));
            path.push(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const METAINFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>org.example.Notes</id>
  <name>Notes</name>
  <summary>Write notes</summary>
  <summary xml:lang="es">Escribe notas</summary>
  <developer id="org.example"><name>Example &amp; Co</name></developer>
  <project_license>GPL-3.0-or-later</project_license>
  <url type="bugtracker">https://example.org/bugs</url>
  <url type="homepage">https://example.org</url>
  <description><p>Long text</p><ul><li>no summary here</li></ul></description>
  <releases>
    <release version="2.1" date="2026-11-01"><description><p>New</p></description></release>
    <release version="2.0" date="2026-01-01"/>
  </releases>
</component>"#;

    #[test]
    fn metainfo_takes_the_summary_in_the_wanted_language_and_the_latest_release() {
        let info = metainfo(METAINFO, &["es_MX".into(), "es".into()]);
        assert_eq!(
            info,
            Metainfo {
                summary: Some("Escribe notas".into()),
                version: Some("2.1".into()),
                developer: Some("Example & Co".into()),
                license: Some("GPL-3.0-or-later".into()),
                url: Some("https://example.org".into()),
            }
        );
        assert_eq!(
            metainfo(METAINFO, &["de".into()]).summary.as_deref(),
            Some("Write notes")
        );
    }

    #[test]
    fn a_snap_field_drops_its_quotes_and_a_missing_one_is_none() {
        let yaml = "name: notes\nversion: '2.1'\nsummary: Write notes\n";
        assert_eq!(snap_field(Some(yaml), "version").as_deref(), Some("2.1"));
        assert_eq!(
            snap_field(Some(yaml), "summary").as_deref(),
            Some("Write notes")
        );
        assert_eq!(snap_field(Some(yaml), "license"), None);
    }
}
