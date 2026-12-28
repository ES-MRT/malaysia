use std::time::{Duration, Instant};

use bk::app::use_watched;
use bk::charts::{Chart, Interpolation, MarkKind, Series};
use bk::prelude::*;
use config::{MenuBar, domain_path};
use ctdesign::CHART;
use design::{SETTINGS_GRAPHICS_AXIS, SETTINGS_USAGE_CHART_HEIGHT};
use services::gpu::clients::DESKTOP;
use services::gpu::{Card, Details, Kind, Reader, Reading, Share, power_limit};
use services::poll::use_polled_while_drawn;
use torin::prelude::Content;

use crate::apps::{ListedApp, app_row, named};
use crate::controls::{INDIGO, StoredSwitch, embedded, secondary};
use crate::graphics::{heading, kind};
use crate::graphics_cards::described;
use crate::graphics_care::{Performance, ShaderCache};
use crate::graphics_figures::{Figure, FigureTile, Known, gigabytes, known};
use crate::graphics_logs::LogsSection;
use crate::localize::tr;

pub const EVERY: Duration = Duration::from_secs(1);
const HISTORY: usize = 61;
const LONGEST_GAP: Duration = Duration::from_secs(3);
const TILES_IN_A_ROW: usize = 3;
const CHART_OVERHANG: f32 = CHART.point_size / 2.0 + CHART.rule_width;

#[derive(Clone, PartialEq)]
struct Shown {
    reading: Reading,
    history: [Vec<f64>; Figure::COUNT],
    programs: Vec<(Option<ListedApp>, f32)>,
}

fn follow(card: Card) -> impl FnMut() -> Shown + Send {
    let mut reader = Reader::new(card, true);
    let kind = reader.kind();
    let mut history = [const { Vec::new() }; Figure::COUNT];
    let mut last = Instant::now();
    move || {
        let reading = reader.read();
        let known = known(kind, &reading);
        for (figure, history) in Figure::ALL.into_iter().zip(&mut history) {
            let now = known.iter().find(|known| known.figure == figure);
            remember(history, now.map(|known| known.value), last.elapsed());
        }
        last = Instant::now();
        Shown {
            history: history.clone(),
            programs: reading
                .programs
                .iter()
                .map(|share| (listed(share), share.usage))
                .collect(),
            reading,
        }
    }
}

pub fn listed(share: &Share) -> Option<ListedApp> {
    (share.app != DESKTOP).then(|| named(&share.app))
}

pub fn programs(
    title: &'static str,
    used: impl Iterator<Item = (Option<ListedApp>, String)>,
) -> Option<Section> {
    let mut used = used.peekable();
    used.peek()?;
    Some(used.fold(Section::titled(title), |section, (app, usage)| {
        let row = match &app {
            Some(app) => app_row(app),
            None => Row::new(tr!("malaysia")).symbol(Symbol::Display, INDIGO),
        };
        section.row(row.control(secondary(usage)))
    }))
}

fn remember(history: &mut Vec<f64>, value: Option<f64>, gap: Duration) {
    if gap > LONGEST_GAP || value.is_none() {
        history.clear();
    }
    history.extend(value);
    let extra = history.len().saturating_sub(HISTORY);
    history.drain(..extra);
}

#[derive(PartialEq)]
pub struct Live {
    pub card: Card,
    pub name: String,
    pub driver: Row,
    pub in_software: bool,
    pub among_others: Option<bool>,
}

impl Component for Live {
    fn render(&self) -> impl IntoElement {
        let card = &self.card;
        let followed = card.clone();
        let shown = use_polled_while_drawn(EVERY, follow(followed));
        let bar = use_watched(|| vec![domain_path("menubar")], MenuBar::load);
        let chosen = use_state(|| Figure::Usage);
        let can_limit = use_hook(|| power_limit::can_set(card));
        let shown = shown.read().clone();
        let figures = shown
            .as_ref()
            .map(|shown| shown.reading.figures.clone())
            .unwrap_or_default();
        let at_rest = shown
            .as_ref()
            .map_or_else(|| card.is_asleep(), |shown| shown.reading.at_rest);
        let note = match (card.kind, figures.most_memory) {
            (Kind::Integrated | Kind::Virtual, _) | (_, None) => kind(card).to_owned(),
            (_, Some(memory)) => tr!(
                "graphics-memory-size",
                size = tr!("gigabytes", size = format!("{:.0}", gigabytes(memory)))
            ),
        };
        let note = match self.among_others {
            Some(runs_games) => described(&note, card, runs_games),
            None => note,
        };
        let status = match at_rest {
            true => (SystemColor::Gray, tr!("graphics-at-rest")),
            false => (SystemColor::Green, tr!("graphics-awake")),
        };
        let header = Section::new()
            .child(heading(card, self.name.clone(), note, Some(status)))
            .row(self.driver.clone());
        let form = Form::new().section(header);
        let form = match &shown {
            Some(_) if at_rest => form.section(Section::new().footer(tr!("graphics-at-rest-note"))),
            Some(shown) => self.data(form, shown, chosen),
            None => form,
        };
        let menu_bar = self.among_others.is_none().then(|| {
            Row::new(tr!("graphics-menu-bar")).control(StoredSwitch {
                domain: "menubar",
                key: "graphics",
                label: tr!("graphics-menu-bar"),
                on: bar.read().graphics,
            })
        });
        let options = menu_bar.map(|row| Section::titled(tr!("graphics-options")).row(row));
        let read = shown.as_ref().filter(|_| !at_rest);
        let details = read.map(|shown| shown.reading.details).unwrap_or_default();
        let limit = figures.limit.filter(|_| can_limit && !at_rest);
        let fan = details.fan_mode.filter(|_| figures.fan.is_some());
        let more = more_data(&details).into_iter().chain(options);
        let more: Vec<Section> = more.collect();
        VStack::new()
            .width(Size::fill())
            .spacing(FormStyle::tengen().section_spacing)
            .child(embedded(form))
            .maybe_child(
                (limit.is_some() || fan.is_some() || details.brake.is_some()).then(|| {
                    Performance {
                        card: card.clone(),
                        limit,
                        fan,
                        brake: details.brake,
                    }
                }),
            )
            .maybe_child(
                (!more.is_empty())
                    .then(|| embedded(more.into_iter().fold(Form::new(), Form::section))),
            )
            .child(ShaderCache)
            .child(LogsSection {
                cards: vec![card.clone()],
            })
    }
}

fn more_data(details: &Details) -> Option<Section> {
    let heat = |heat: f32| format!("{heat:.0} °C");
    let rows: Vec<Row> = [
        (tr!("graphics-hot-spot"), details.hot_spot.map(heat)),
        (tr!("graphics-memory-heat"), details.memory_heat.map(heat)),
        (tr!("graphics-hardware-video"), details.video.map(percent)),
        (
            tr!("graphics-connection"),
            details
                .link
                .map(|link| format!("PCIe {} × {}", link.generation, link.lanes)),
        ),
    ]
    .into_iter()
    .filter_map(|(title, value)| Some(Row::value(title, value?)))
    .collect();
    (!rows.is_empty()).then(|| {
        rows.into_iter()
            .fold(Section::titled(tr!("graphics-more-data")), Section::row)
    })
}

impl Live {
    fn data(&self, form: Form, shown: &Shown, chosen: State<Figure>) -> Form {
        let known = known(self.card.kind, &shown.reading);
        let in_software = self
            .in_software
            .then(|| Row::value(tr!("graphics-acceleration"), tr!("graphics-in-software")));
        let form = match known.first() {
            None => form.section(Section::new().footer(tr!("graphics-no-data"))),
            Some(first) => {
                let wanted = *chosen.read();
                let drawn = known.iter().find(|known| known.figure == wanted);
                let drawn = drawn.unwrap_or(first);
                let history = &shown.history[drawn.figure as usize];
                form.section(
                    Section::new().child(
                        VStack::new()
                            .width(Size::fill())
                            .spacing(SPACE_3)
                            .child(chart(drawn, history))
                            .child(tiles(&known, drawn.figure, chosen)),
                    ),
                )
            }
        };
        let form = in_software
            .into_iter()
            .fold(form, |form, row| form.section(Section::new().row(row)));
        let used = shown.programs.iter().cloned();
        let used = used.map(|(app, usage)| (app, percent(usage)));
        match programs(tr!("graphics-programs"), used) {
            Some(programs) => form.section(programs),
            None => form,
        }
    }
}

pub fn percent(value: f32) -> String {
    tr!("percent", value = format!("{value:.0}"))
}

fn tiles(known: &[Known], drawn: Figure, chosen: State<Figure>) -> VStack {
    let rows = known.chunks(TILES_IN_A_ROW).map(|row| {
        let tiles = row.iter().map(|known| {
            FigureTile {
                known: known.clone(),
                is_drawn: known.figure == drawn,
                chosen,
            }
            .into_element()
        });
        let empty = TILES_IN_A_ROW - row.len();
        let empty = (0..empty).map(|_| rect().width(Size::flex(1.0)).into_element());
        HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .spacing(SPACE_2)
            .children(tiles.chain(empty).collect::<Vec<_>>())
            .into_element()
    });
    VStack::new()
        .width(Size::fill())
        .spacing(SPACE_2)
        .children(rows.collect::<Vec<_>>())
}

fn chart(known: &Known, history: &[f64]) -> VStack {
    let title = match known.figure {
        Figure::Usage => tr!("graphics-usage"),
        figure => figure.name(),
    };
    let caption = |text: String| secondary(text).font(CAPTION);
    let line = |first: Element, last: Element| {
        HStack::new()
            .width(Size::fill())
            .child(first)
            .child(Spacer::new())
            .child(last)
    };
    let plot = (history.len() > 1).then(|| {
        let plot = Chart::new(title, MarkKind::Area)
            .series(Series::new(title, history.to_vec()))
            .interpolation(Interpolation::Monotone)
            .unit(known.unit)
            .height(SETTINGS_USAGE_CHART_HEIGHT)
            .style(|style| ChartStyle {
                animation: Animation::None,
                axis_width: SETTINGS_GRAPHICS_AXIS,
                ..style
            });
        match known.most {
            Some(most) => plot.y_domain(0.0, history.iter().copied().fold(most, f64::max)),
            None => plot,
        }
    });
    VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(line(
            Text::new(title).into_element(),
            Text::new(known.shown.clone()).font(HEADLINE).into_element(),
        ))
        .child(
            rect()
                .key(title)
                .width(Size::fill())
                .height(Size::px(SETTINGS_USAGE_CHART_HEIGHT + 2.0 * CHART_OVERHANG))
                .margin(-CHART_OVERHANG)
                .padding(CHART_OVERHANG)
                .overflow(Overflow::Clip)
                .maybe_child(plot),
        )
        .child(line(
            caption(tr!(
                "graphics-seconds-ago",
                seconds = history.len().saturating_sub(1)
            ))
            .into_element(),
            caption(tr!("graphics-now").to_owned()).into_element(),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graph_keeps_one_minute_and_starts_again_after_the_window_was_hidden() {
        let second = Duration::from_secs(1);
        let mut history = Vec::new();
        for usage in 0..80 {
            remember(&mut history, Some(f64::from(usage)), second);
        }
        assert_eq!((history.len(), history[0]), (HISTORY, 19.0));
        remember(&mut history, Some(7.0), Duration::from_secs(40));
        assert_eq!(history, [7.0]);
        remember(&mut history, None, second);
        assert!(history.is_empty());
    }
}
