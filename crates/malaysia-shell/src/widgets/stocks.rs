use std::collections::BTreeMap;
use std::time::SystemTime;

use bk::style::text;
use bk::symbol::{Image, TemplateRenderingMode};
use ctdesign::{BODY, CAPTION, CAPTION_2, HEADLINE, Rgba, TITLE_2};
use freya_core::prelude::*;
use malaysia_config::{Source, WidgetKind, WidgetSize};
use malaysia_design::{WIDGET_CHART, WIDGET_GAP, WIDGET_LIST_GAP, WIDGET_PADDING};
use serde::Deserialize;
use torin::prelude::{Alignment, Content, Direction, Size};

use super::net::{FRESH, fetched, use_refreshed};
use super::{Tones, points};
use crate::localize::tr;

const FRED: &str = "https://fred.stlouisfed.org/graph/fredgraph.csv";
const FRANKFURTER: &str = "https://api.frankfurter.dev/v1";
const DAYS_BACK: i64 = 45;
const LINE: f32 = 1.5;

pub(super) struct Symbol {
    pub(super) name: &'static str,
    code: &'static str,
}

const fn symbol(name: &'static str, code: &'static str) -> Symbol {
    Symbol { name, code }
}

pub(super) const SYMBOLS: [Symbol; 16] = [
    symbol("Dow Jones", "DJIA"),
    symbol("S&P 500", "SP500"),
    symbol("NASDAQ", "NASDAQCOM"),
    symbol("Nikkei 225", "NIKKEI225"),
    symbol("VIX", "VIXCLS"),
    symbol("WTI", "DCOILWTICO"),
    symbol("EUR/USD", ""),
    symbol("GBP/USD", ""),
    symbol("USD/JPY", ""),
    symbol("USD/MXN", ""),
    symbol("EUR/MXN", ""),
    symbol("USD/BRL", ""),
    symbol("USD/CAD", ""),
    symbol("USD/CHF", ""),
    symbol("USD/CNY", ""),
    symbol("AUD/USD", ""),
];
const USUAL: &str = "Dow Jones,S&P 500,NASDAQ,Nikkei 225,EUR/USD,USD/JPY,USD/MXN,GBP/USD";

pub(super) fn watched(source: Source) -> Vec<&'static Symbol> {
    let names = match source.is_usual() {
        true => USUAL,
        false => source.name(),
    };
    names
        .split(',')
        .filter_map(|name| SYMBOLS.iter().find(|symbol| symbol.name == name))
        .collect()
}

pub(super) fn with_toggled(source: Source, name: &str) -> Source {
    let mut names: Vec<&str> = watched(source).iter().map(|symbol| symbol.name).collect();
    match names.iter().position(|watched| *watched == name) {
        Some(_) if names.len() == 1 => {}
        Some(index) => {
            names.remove(index);
        }
        None => names.push(name),
    }
    names.join(",").into()
}

pub(super) fn symbol_named(source: Source) -> &'static Symbol {
    let named = SYMBOLS.iter().find(|symbol| symbol.name == source.name());
    named.unwrap_or(&SYMBOLS[0])
}

#[derive(Clone, Debug, PartialEq)]
struct Quote {
    name: &'static str,
    closes: Vec<f32>,
}

impl Quote {
    fn last(&self) -> Option<f32> {
        self.closes.last().copied()
    }

    fn change(&self) -> Option<f32> {
        let [.., before, last] = self.closes[..] else {
            return None;
        };
        (before != 0.0).then(|| (last - before) / before * 100.0)
    }
}

fn closes_in_table(table: &str) -> Vec<f32> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(',')?.1.trim().parse().ok())
        .collect()
}

#[derive(Deserialize)]
struct Rates {
    rates: BTreeMap<String, BTreeMap<String, f32>>,
}

fn day_before(days: i64) -> String {
    let seconds = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    tz::UtcDateTime::from_timespec(seconds - days * 86_400, 0).map_or(String::new(), |date| {
        format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            date.month(),
            date.month_day()
        )
    })
}

fn quote(symbol: &Symbol) -> Quote {
    let since = day_before(DAYS_BACK);
    let file = format!("stocks/{}", symbol.name.replace('/', "-"));
    let closes = match symbol.name.split_once('/') {
        Some((base, quoted)) => {
            let url = format!("{FRANKFURTER}/{since}..?base={base}&symbols={quoted}");
            fetched(&url, &file, FRESH)
                .and_then(|rates| serde_json::from_slice::<Rates>(&rates).ok())
                .map(|days| {
                    let days = days.rates.into_values();
                    days.filter_map(|rates| rates.into_values().next())
                        .collect()
                })
        }
        None => {
            let url = format!("{FRED}?id={}&cosd={since}", symbol.code);
            fetched(&url, &file, FRESH)
                .map(|table| closes_in_table(&String::from_utf8_lossy(&table)))
        }
    };
    Quote {
        name: symbol.name,
        closes: closes.unwrap_or_default(),
    }
}

fn price(value: f32) -> String {
    let decimals = match value.abs() {
        10_000.0.. => 0,
        20.0.. => 2,
        _ => 4,
    };
    let digits = format!("{value:.decimals$}");
    let (whole, part) = digits.split_once('.').unwrap_or((&digits, ""));
    let separator = tr!("number-group");
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push_str(separator);
        }
        grouped.push(digit);
    }
    match part {
        "" => grouped,
        part => format!("{grouped}{}{part}", tr!("number-decimal")),
    }
}

fn percent(change: f32) -> String {
    let sign = if change < 0.0 { "−" } else { "+" };
    let digits = format!("{:.2}", change.abs()).replace('.', tr!("number-decimal"));
    format!("{sign}{digits}%")
}

fn ink(quote: &Quote, tones: Tones) -> Rgba {
    match quote.change() {
        Some(change) if change < 0.0 => tones.accent,
        _ => tones.good,
    }
}

fn chart(quote: &Quote, (width, height): (f32, f32), tones: Tones) -> Rect {
    let low = quote.closes.iter().copied().fold(f32::MAX, f32::min);
    let high = quote.closes.iter().copied().fold(f32::MIN, f32::max);
    let span = (high - low).max(f32::EPSILON);
    let steps = quote.closes.len().saturating_sub(1).max(1) as f32;
    let path: String = quote
        .closes
        .iter()
        .enumerate()
        .map(|(index, close)| {
            let x = LINE + index as f32 / steps * (width - 2.0 * LINE);
            let y = LINE + (high - close) / span * (height - 2.0 * LINE);
            format!("{}{x:.1} {y:.1}", if index == 0 { "M" } else { "L" })
        })
        .collect();
    let side = width.max(height);
    let picture = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {side} {side}"><path d="{path}" fill="none" stroke="black" stroke-width="{LINE}" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .overflow(Overflow::Clip)
        .maybe_child((quote.closes.len() > 1).then(|| {
            Image::data(picture.into_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .color(ink(quote, tones))
                .frame(side, side)
        }))
}

fn numbers(quote: &Quote) -> (String, String) {
    let unknown = || "–".to_owned();
    (
        quote.last().map_or_else(unknown, price),
        quote.change().map_or_else(unknown, percent),
    )
}

fn single(quote: &Quote, size: WidgetSize, tones: Tones) -> Rect {
    let room = points(size);
    let (price, change) = numbers(quote);
    rect()
        .expanded()
        .main_align(Alignment::SpaceBetween)
        .child(
            rect()
                .child(text(quote.name, HEADLINE, tones.label))
                .child(text(tr!("widget-stocks-close"), CAPTION, tones.secondary)),
        )
        .child(chart(
            quote,
            (room.width - 2.0 * WIDGET_PADDING, WIDGET_CHART[1]),
            tones,
        ))
        .child(
            rect()
                .child(text(price, TITLE_2, tones.label))
                .child(text(change, CAPTION, ink(quote, tones)).font_weight(600)),
        )
}

fn row(quote: &Quote, tones: Tones) -> Element {
    let (price, change) = numbers(quote);
    rect()
        .width(Size::fill())
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_LIST_GAP)
        .child(
            text(quote.name, HEADLINE, tones.label)
                .width(Size::flex(1.0))
                .text_overflow(TextOverflow::Ellipsis),
        )
        .child(chart(
            quote,
            (WIDGET_CHART[0], BODY.line_height as f32),
            tones,
        ))
        .child(
            rect()
                .width(Size::px(WIDGET_CHART[0]))
                .cross_align(Alignment::End)
                .child(text(price, BODY, tones.label))
                .child(text(change, CAPTION_2, ink(quote, tones)).font_weight(600)),
        )
        .into_element()
}

#[derive(PartialEq)]
pub struct Stocks {
    pub kind: WidgetKind,
    pub size: WidgetSize,
    pub source: Source,
    pub tones: Tones,
}

impl Component for Stocks {
    fn render_key(&self) -> DiffKey {
        (&(self.kind as u8, self.size as u8, self.source)).into()
    }

    fn render(&self) -> impl IntoElement {
        let (kind, source, tones) = (self.kind, self.source, self.tones);
        let (quotes, _) = use_refreshed(Vec::new, move || match kind {
            WidgetKind::Symbol => vec![quote(symbol_named(source))],
            _ => watched(source).into_iter().map(quote).collect(),
        });
        let quotes = quotes.read();
        if kind == WidgetKind::Symbol {
            let waiting = Quote {
                name: symbol_named(source).name,
                closes: Vec::new(),
            };
            return single(quotes.first().unwrap_or(&waiting), self.size, tones);
        }
        let column = |quotes: &[Quote]| {
            rect()
                .width(Size::flex(1.0))
                .height(Size::fill())
                .main_align(Alignment::SpaceBetween)
                .children(quotes.iter().map(|quote| row(quote, tones)))
                .into_element()
        };
        let (shown, columns) = match self.size {
            WidgetSize::Medium => (3, 1),
            WidgetSize::ExtraLarge => (quotes.len().div_ceil(2).max(4), 2),
            _ => (8, 1),
        };
        rect()
            .expanded()
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .spacing(2.0 * WIDGET_GAP)
            .children(quotes.chunks(shown).take(columns).map(column))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_without_a_close_is_left_out_of_the_table() {
        let table = "observation_date,SP500\n2026-12-21,7349.16\n2026-12-22,\n2026-12-23,7318.07\n";
        let quote = Quote {
            name: "S&P 500",
            closes: closes_in_table(table),
        };
        assert_eq!(quote.closes, [7349.16, 7318.07]);
        assert!((quote.change().unwrap() + 0.423).abs() < 0.001);
    }

    #[test]
    fn the_last_watched_symbol_cannot_be_taken_away() {
        let one = Source::from("VIX".to_owned());
        assert_eq!(with_toggled(one, "VIX"), one);
        assert_eq!(with_toggled(one, "WTI").name(), "VIX,WTI");
    }
}
