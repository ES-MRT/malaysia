use ctappearance::language;
use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use serde::Deserialize;

use super::listing::{Lead, Listing, MOST_ROWS, Row};
use super::net::{FRESH, TERRITORY, fetched};
use crate::localize::tr;
use crate::widgets::listing::Action;

const CHARTS: &str = "https://rss.marketingtools.apple.com/api/v2";
const MOVIES: &str = "https://itunes.apple.com";
const SMALL_ARTWORK: &str = "100x100bb";
const ARTWORK: &str = "200x200bb";

pub(super) struct Site {
    pub(super) name: &'static str,
    language: &'static str,
    feed: &'static str,
}

const fn site(name: &'static str, language: &'static str, feed: &'static str) -> Site {
    Site {
        name,
        language,
        feed,
    }
}

pub(super) const SITES: [Site; 7] = [
    site("BBC News", "en", "https://feeds.bbci.co.uk/news/rss.xml"),
    site(
        "BBC News Mundo",
        "es",
        "https://feeds.bbci.co.uk/mundo/rss.xml",
    ),
    site("DW", "en", "https://rss.dw.com/rdf/rss-en-all"),
    site("DW Español", "es", "https://rss.dw.com/rdf/rss-sp-all"),
    site(
        "El País",
        "es",
        "https://feeds.elpais.com/mrss-s/pages/ep/site/elpais.com/portada",
    ),
    site("NPR", "en", "https://feeds.npr.org/1001/rss.xml"),
    site(
        "The Guardian",
        "en",
        "https://www.theguardian.com/world/rss",
    ),
];

pub(super) fn site_named(source: &str) -> &'static Site {
    let named = SITES.iter().find(|site| site.name == source);
    named
        .or_else(|| {
            let languages = language::requested_languages(None, language::locale_languages);
            let language = languages.first()?.get(..2)?;
            SITES.iter().find(|site| site.language == language)
        })
        .unwrap_or(&SITES[0])
}

fn url_in(start: &BytesStart) -> Option<String> {
    let attribute = start.try_get_attribute("url").ok()??;
    let url = std::str::from_utf8(&attribute.value).ok()?;
    let url = url.replace("&amp;", "&");
    url.starts_with("https://").then_some(url)
}

fn stories(feed: &str) -> Vec<Row> {
    let mut reader = Reader::from_str(feed);
    let mut rows = Vec::new();
    let mut story: Option<(Row, String)> = None;
    let mut content = String::new();
    while rows.len() < MOST_ROWS {
        match reader.read_event() {
            Ok(Event::Start(start)) if start.name().as_ref() == b"item" => {
                story = Some(Default::default());
            }
            Ok(Event::Start(start) | Event::Empty(start)) => {
                content.clear();
                if let Some((row, _)) = &mut story
                    && matches!(row.lead, Lead::None)
                    && matches!(
                        start.name().as_ref(),
                        b"media:thumbnail" | b"media:content" | b"enclosure"
                    )
                    && let Some(url) = url_in(&start)
                {
                    row.lead = Lead::Picture(url);
                }
            }
            Ok(Event::Text(text)) => content.push_str(&text.decode().unwrap_or_default()),
            Ok(Event::CData(text)) => content.push_str(&text.decode().unwrap_or_default()),
            Ok(Event::GeneralRef(reference)) => match reference.resolve_char_ref() {
                Ok(Some(char)) => content.push(char),
                _ => content.extend(
                    reference
                        .decode()
                        .ok()
                        .and_then(|name| resolve_predefined_entity(&name)),
                ),
            },
            Ok(Event::End(end)) => match (end.name().as_ref(), &mut story) {
                (b"item", _) => {
                    if let Some((mut row, link)) = story.take()
                        && !row.title.is_empty()
                    {
                        row.action = Some(Action::Link(link));
                        rows.push(row);
                    }
                }
                (b"title", Some((row, _))) => row.title = content.trim().to_owned(),
                (b"link", Some((_, link))) => *link = content.trim().to_owned(),
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    rows
}

pub(super) fn news(source: &str) -> Listing {
    let site = site_named(source);
    let feed = fetched(site.feed, &format!("news/{}.xml", site.name), FRESH);
    Listing {
        heading: site.name.to_owned(),
        rows: feed
            .map(|feed| stories(&String::from_utf8_lossy(&feed)))
            .unwrap_or_default(),
        empty: tr!("widget-news-empty"),
        ..Listing::default()
    }
}

#[derive(Deserialize)]
struct Chart {
    feed: ChartFeed,
}

#[derive(Deserialize)]
struct ChartFeed {
    results: Vec<Ranked>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ranked {
    name: String,
    artist_name: String,
    #[serde(default)]
    artwork_url100: String,
    url: String,
}

fn country() -> String {
    match TERRITORY.is_empty() {
        true => "us".to_owned(),
        false => TERRITORY.to_lowercase(),
    }
}

fn ranked(chart: &[u8]) -> Vec<Row> {
    let Ok(chart) = serde_json::from_slice::<Chart>(chart) else {
        return Vec::new();
    };
    let results = chart.feed.results.into_iter();
    results
        .map(|ranked| Row {
            lead: Lead::Picture(ranked.artwork_url100.replace(SMALL_ARTWORK, ARTWORK)),
            title: ranked.name,
            detail: ranked.artist_name,
            action: Some(Action::Link(ranked.url)),
            ..Row::default()
        })
        .collect()
}

fn chart(path: &str, file: &str) -> Vec<Row> {
    let country = country();
    let url = format!("{CHARTS}/{country}/{path}/{MOST_ROWS}/{file}.json");
    let chart = fetched(&url, &format!("charts/{file}-{country}.json"), FRESH);
    chart.map(|chart| ranked(&chart)).unwrap_or_default()
}

pub(super) fn podcasts() -> Listing {
    Listing {
        heading: tr!("widget-podcasts").to_owned(),
        note: tr!("widget-chart-top").to_owned(),
        rows: chart("podcasts/top", "podcasts"),
        empty: tr!("widget-chart-empty"),
        ..Listing::default()
    }
}

pub(super) fn albums() -> Listing {
    Listing {
        heading: tr!("widget-top-albums").to_owned(),
        rows: chart("music/most-played", "albums"),
        empty: tr!("widget-chart-empty"),
        ..Listing::default()
    }
}

fn label(value: &serde_json::Value) -> String {
    value["label"].as_str().unwrap_or_default().to_owned()
}

fn movie(entry: &serde_json::Value) -> Option<Row> {
    let link = entry["link"].get(0).unwrap_or(&entry["link"]);
    Some(Row {
        lead: Lead::Picture(label(entry["im:image"].as_array()?.last()?)),
        title: label(&entry["im:name"]),
        detail: entry["category"]["attributes"]["label"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        action: Some(Action::Link(
            link["attributes"]["href"].as_str()?.to_owned(),
        )),
        ..Row::default()
    })
}

pub(super) fn movies() -> Listing {
    let country = country();
    let url = format!("{MOVIES}/{country}/rss/topmovies/limit={MOST_ROWS}/json");
    let rows = fetched(&url, &format!("charts/movies-{country}.json"), FRESH)
        .and_then(|chart| serde_json::from_slice::<serde_json::Value>(&chart).ok())
        .and_then(|chart| {
            let entries = chart["feed"]["entry"].as_array()?;
            Some(entries.iter().filter_map(movie).collect())
        });
    Listing {
        heading: tr!("widget-movies").to_owned(),
        rows: rows.unwrap_or_default(),
        empty: tr!("widget-chart-empty"),
        ..Listing::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_gives_the_title_the_link_and_the_first_secure_picture_of_each_story() {
        let feed = r#"<rss><channel><title>Site</title><link>https://site</link>
            <item><title><![CDATA[Rain & "wind"]]></title><link>https://site/1?a=1&amp;b=2</link>
            <media:thumbnail url="http://site/1.jpg"/><media:content url="https://site/1.jpg?w=2&amp;h=3"></media:content>
            <enclosure url="https://site/other.jpg"/></item>
            <item><title>It&#8217;s &lt;b&gt;</title><link>https://site/2</link></item>
            <item><link>https://site/3</link></item></channel></rss>"#;
        let rows = stories(feed);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Rain & \"wind\"");
        assert!(matches!(&rows[0].lead, Lead::Picture(url) if url == "https://site/1.jpg?w=2&h=3"));
        assert!(
            matches!(&rows[0].action, Some(Action::Link(url)) if url == "https://site/1?a=1&b=2")
        );
        assert_eq!(rows[1].title, "It\u{2019}s <b>");
        assert!(matches!(rows[1].lead, Lead::None));
    }
}
