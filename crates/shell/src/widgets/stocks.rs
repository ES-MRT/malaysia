use std::collections::BTreeMap;
use std::time::SystemTime;

use bk::style::text;
use bk::symbol::{Image, Symbol};
use config::{Source, WidgetKind, WidgetSize};
use ctdesign::{CAPTION, HAIRLINE, HEADLINE, Rgba, TITLE_3};
use design::{WIDGET_CHART, WIDGET_GAP, WIDGET_LIST_GAP, WIDGET_PADDING, WIDGET_SMALL};
use freya_core::prelude::*;
use serde::Deserialize;
use torin::prelude::{Alignment, Content, Direction, Size};

use super::cards::separator;
use super::net::{FRESH, fetched, use_refreshed};
use super::{Tones, points, strip};
use crate::localize::tr;

const FRED: &str = "https://fred.stlouisfed.org/graph/fredgraph.csv";
const FRANKFURTER: &str = "https://api.frankfurter.dev/v1";
const DAYS_BACK: i64 = 45;
const LINE: f32 = 1.5;

pub(super) struct Quoted {
    pub(super) name: &'static str,
    code: &'static str,
}

const fn symbol(name: &'static str, code: &'static str) -> Quoted {
    Quoted { name, code }
}

pub(super) const SYMBOLS: [Quoted; 16] = [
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

pub(super) fn watched(source: Source) -> Vec<&'static Quoted> {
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

pub(super) fn symbol_named(source: Source) -> &'static Quoted {
    let named = SYMBOLS.iter().find(|symbol| symbol.name == source.name());
    named.unwrap_or(&SYMBOLS[0])
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Quote {
    name: &'static str,
    code: &'static str,
    pub(super) closes: Vec<f32>,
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

pub(super) fn quote(symbol: &Quoted) -> Quote {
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
        code: symbol.code,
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

pub(super) fn path(closes: &[f32], [left, top, width, height]: [f32; 4]) -> String {
    let low = closes.iter().copied().fold(f32::MAX, f32::min);
    let high = closes.iter().copied().fold(f32::MIN, f32::max);
    let span = (high - low).max(f32::EPSILON);
    let steps = closes.len().saturating_sub(1).max(1) as f32;
    closes
        .iter()
        .enumerate()
        .map(|(index, close)| {
            let x = left + index as f32 / steps * width;
            let y = top + (high - close) / span * height;
            format!("{}{x:.1} {y:.1}", if index == 0 { "M" } else { "L" })
        })
        .collect()
}

fn chart(quote: &Quote, (width, height): (f32, f32), tones: Tones) -> Rect {
    let inner = [LINE, LINE, width - 2.0 * LINE, height - 2.0 * LINE];
    let path = path(&quote.closes, inner);
    if quote.closes.len() < 2 {
        return rect().width(Size::px(width)).height(Size::px(height));
    }
    let floor = height - LINE;
    let line = format!(
        r#"<linearGradient id="a" x1="0" y1="0" x2="0" y2="1"><stop stop-opacity="0.5"/><stop offset="1" stop-opacity="0.1"/></linearGradient><path d="{path}V{floor}H{LINE}Z" fill="url(#a)"/><path d="{path}" fill="none" stroke="black" stroke-width="{LINE}" stroke-linecap="round" stroke-linejoin="round"/><path d="M{LINE} {floor}H{width}" stroke="black" stroke-opacity="0.5" stroke-dasharray="2 2"/>"#
    );
    strip(&line, (width, height), ink(quote, tones))
}

pub(super) fn numbers(quote: &Quote) -> (String, String) {
    let unknown = || "–".to_owned();
    (
        quote.last().map_or_else(unknown, price),
        quote.change().map_or_else(unknown, percent),
    )
}

fn full_name(quote: &Quote) -> String {
    match quote.name.split_once('/') {
        Some((base, quoted)) => {
            let [base, quoted] = [base, quoted].map(|code| tr!("widget-currency", code = code));
            format!("{base} / {quoted}")
        }
        None => tr!("widget-index", index = quote.code),
    }
}

fn named(quote: &Quote, tones: Tones) -> Rect {
    let falls = quote.change().is_some_and(|change| change < 0.0);
    let arrow = match falls {
        true => Symbol::ArrowTriangleDownFill,
        false => Symbol::ArrowTriangleUpFill,
    };
    rect()
        .width(Size::flex(1.0))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(WIDGET_LIST_GAP / 2.0)
        .child(
            Image::system(arrow)
                .font_size(CAPTION.size as f32)
                .color(ink(quote, tones)),
        )
        .child(
            text(quote.name, HEADLINE, tones.label)
                .width(Size::flex(1.0))
                .text_overflow(TextOverflow::Ellipsis),
        )
}

fn row(quote: &Quote, tones: Tones) -> Rect {
    let (price, change) = numbers(quote);
    let line = || {
        rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
    };
    line()
        .spacing(WIDGET_LIST_GAP)
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(line().child(named(quote, tones)))
                .child(
                    text(full_name(quote), CAPTION, tones.secondary)
                        .width(Size::fill())
                        .text_overflow(TextOverflow::Ellipsis),
                ),
        )
        .child(chart(quote, (WIDGET_CHART[0], WIDGET_CHART[1]), tones))
        .child(
            rect()
                .width(Size::px(WIDGET_CHART[0]))
                .cross_align(Alignment::End)
                .child(text(price, HEADLINE, tones.label))
                .child(text(change, CAPTION, ink(quote, tones)).font_weight(600)),
        )
}

fn single(quote: &Quote, size: WidgetSize, tones: Tones) -> Rect {
    let width = points(size).width - 2.0 * WIDGET_PADDING;
    if size != WidgetSize::Small {
        let taken = row_height() + 2.0 * WIDGET_PADDING + 2.0 * WIDGET_LIST_GAP;
        return rect()
            .expanded()
            .spacing(WIDGET_LIST_GAP)
            .child(row(quote, tones))
            .child(separator(tones))
            .child(chart(quote, (width, WIDGET_SMALL - taken), tones));
    }
    let (price, change) = numbers(quote);
    rect()
        .expanded()
        .main_align(Alignment::SpaceBetween)
        .child(
            rect()
                .width(Size::fill())
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .child(named(quote, tones))
                .child(text(price, HEADLINE, tones.label)),
        )
        .child(chart(quote, (width, 2.0 * WIDGET_CHART[1]), tones))
        .child(
            rect()
                .child(text(tr!("widget-stocks-close"), CAPTION, tones.secondary))
                .child(text(change, TITLE_3, ink(quote, tones)).font_weight(700)),
        )
}

fn row_height() -> f32 {
    (HEADLINE.line_height + CAPTION.line_height) as f32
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
            let Quoted { name, code } = *symbol_named(source);
            let waiting = Quote {
                name,
                code,
                closes: Vec::new(),
            };
            return single(quotes.first().unwrap_or(&waiting), self.size, tones);
        }
        let (shown, columns) = match self.size {
            WidgetSize::Medium => (3, 1),
            WidgetSize::ExtraLarge => (6, 2),
            _ => (6, 1),
        };
        let room = points(self.size).height - 2.0 * WIDGET_PADDING;
        let lines = (shown - 1) as f32;
        let gap = (room - shown as f32 * row_height() - lines * HAIRLINE) / (2.0 * lines);
        let column = |quotes: &[Quote]| {
            rect()
                .width(Size::flex(1.0))
                .spacing(gap)
                .children(quotes.iter().enumerate().flat_map(|(index, quote)| {
                    let line = (index > 0).then(|| separator(tones).into_element());
                    line.into_iter().chain([row(quote, tones).into_element()])
                }))
                .into_element()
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
            code: "SP500",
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
