use std::time::{Duration, Instant};

use bk::app::use_watched;
use bk::charts::{Chart, Interpolation, MarkKind, Series};
use bk::prelude::*;
use bk::progress::ProgressView;
use bk::views::feedback::Alert;
use config::{MenuBar, domain_path};
use ctdesign::CHART;
use design::{SETTINGS_GRAPHICS_BAR, SETTINGS_GRAPHICS_VALUE, SETTINGS_USAGE_CHART_HEIGHT};
use services::bus::run_while_shown;
use services::gpu::clients::DESKTOP;
use services::gpu::power_limit::{self, PowerLimit};
use services::gpu::{Card, Fan, Figures, Kind, Reader, Reading, Share};
use services::groups::refused;
use services::poll::use_polled_while_drawn;

use crate::apps::{ListedApp, app_row, named};
use crate::controls::{INDIGO, StoredSwitch, embedded, secondary, trailing, use_synced};
use crate::graphics::{heading, kind};
use crate::graphics_cards::described;
use crate::graphics_logs::ExportLogs;
use crate::localize::tr;

const EVERY: Duration = Duration::from_secs(1);
const HISTORY: usize = 61;
const LONGEST_GAP: Duration = Duration::from_secs(3);
const HOTTEST: f32 = 100.0;
const FULL: f32 = 100.0;
const GIB: f64 = 1_073_741_824.0;
const CHART_OVERHANG: f32 = CHART.point_size / 2.0 + CHART.rule_width;

#[derive(Clone, PartialEq)]
struct Shown {
    reading: Reading,
    history: Vec<f64>,
    programs: Vec<(Option<ListedApp>, f32)>,
}

fn follow(card: Card) -> impl FnMut() -> Shown + Send {
    let mut reader = Reader::new(card, true);
    let mut history = Vec::new();
    let mut last = Instant::now();
    move || {
        let reading = reader.read();
        history = remembered(
            std::mem::take(&mut history),
            reading.figures.usage,
            last.elapsed(),
        );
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

fn remembered(mut history: Vec<f64>, usage: Option<f32>, gap: Duration) -> Vec<f64> {
    if gap > LONGEST_GAP {
        history.clear();
    }
    let Some(usage) = usage else {
        return Vec::new();
    };
    history.push(f64::from(usage.round()));
    let extra = history.len().saturating_sub(HISTORY);
    history.drain(..extra);
    history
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
                size = tr!(
                    "gigabytes",
                    size = format!("{:.0}", (memory as f64 / GIB).round())
                )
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
            Some(shown) => self.data(form, &figures, shown),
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
        let limit = figures.limit.filter(|_| can_limit).map(|limit| {
            Row::new(tr!("graphics-power-limit"))
                .detail(tr!(
                    "graphics-power-limit-note",
                    watts = format!("{:.0}", limit.usual)
                ))
                .control(LimitSlider {
                    card: card.clone(),
                    limit,
                })
        });
        let options: Vec<Row> = menu_bar.into_iter().chain(limit).collect();
        let form = match options.is_empty() {
            true => form,
            false => form.section(
                options
                    .into_iter()
                    .fold(Section::titled(tr!("graphics-options")), Section::row),
            ),
        };
        embedded(form.section(Section::new().header(ExportLogs {
            cards: vec![card.clone()],
        })))
    }
}

impl Live {
    fn data(&self, form: Form, figures: &Figures, shown: &Shown) -> Form {
        let mut rows = rows(self.card.kind, figures);
        if self.in_software {
            rows.push(Row::value(
                tr!("graphics-acceleration"),
                tr!("graphics-in-software"),
            ));
        }
        let form = match (figures.usage, rows.is_empty()) {
            (None, true) => {
                return form.section(Section::new().footer(tr!("graphics-no-data")));
            }
            (usage, _) => {
                let section = match usage {
                    Some(usage) => Section::new().child(usage_chart(usage, &shown.history)),
                    None => Section::new(),
                };
                form.section(rows.into_iter().fold(section, Section::row))
            }
        };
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

fn gigabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / GIB)
}

fn usage_chart(usage: f32, history: &[f64]) -> impl IntoElement {
    let title = tr!("graphics-usage");
    let seconds = history.len() - 1;
    let caption = |text: String| secondary(text).font(CAPTION);
    let line = |first: Element, last: Element| {
        HStack::new()
            .width(Size::fill())
            .child(first)
            .child(Spacer::new())
            .child(last)
    };
    let view = VStack::new()
        .width(Size::fill())
        .cross_align(Alignment::Start)
        .spacing(SPACE_2)
        .child(line(
            Text::new(title).into_element(),
            Text::new(percent(usage)).font(HEADLINE).into_element(),
        ));
    if history.len() < 2 {
        return view;
    }
    view.child(
        rect()
            .width(Size::fill())
            .height(Size::px(SETTINGS_USAGE_CHART_HEIGHT + 2.0 * CHART_OVERHANG))
            .margin(-CHART_OVERHANG)
            .padding(CHART_OVERHANG)
            .overflow(Overflow::Clip)
            .child(
                Chart::new(title, MarkKind::Area)
                    .series(Series::new(title, history.to_vec()))
                    .interpolation(Interpolation::Monotone)
                    .y_domain(0.0, f64::from(FULL))
                    .unit(" %")
                    .height(SETTINGS_USAGE_CHART_HEIGHT)
                    .style(|style| ChartStyle {
                        animation: Animation::None,
                        ..style
                    }),
            ),
    )
    .child(line(
        caption(tr!("graphics-seconds-ago", seconds = seconds)).into_element(),
        caption(tr!("graphics-now").to_owned()).into_element(),
    ))
}

fn rows(kind: Kind, figures: &Figures) -> Vec<Row> {
    let row = |title: &'static str, share: Option<f32>, value: String| {
        let bar = share.map(|share| {
            rect()
                .width(Size::px(SETTINGS_GRAPHICS_BAR))
                .child(ProgressView::determinate(title, share))
                .into_element()
        });
        let value = secondary(value)
            .text_align(TextAlign::End)
            .width(Size::px(SETTINGS_GRAPHICS_VALUE))
            .into_element();
        Row::new(title).control(trailing(bar.into_iter().chain([value]).collect()))
    };
    let of = |now: String, most: Option<String>, unit: &str| match most {
        Some(most) => tr!("graphics-of", now = now, most = most, unit = unit),
        None => format!("{now} {unit}"),
    };
    let share = |now: f32, most: Option<f32>| most.map(|most| now / most);
    let whole = |value: f32| format!("{value:.0}");
    let mut rows = Vec::new();
    if let Some(heat) = figures.temperature {
        rows.push(row(
            tr!("graphics-temperature"),
            Some(heat / HOTTEST),
            format!("{} °C", whole(heat)),
        ));
    }
    if let Some(power) = figures.power {
        rows.push(row(
            tr!("graphics-power"),
            share(power, figures.most_power),
            of(whole(power), figures.most_power.map(whole), "W"),
        ));
    }
    match figures.fan {
        Some(Fan::Turns { now, most }) => rows.push(row(
            tr!("graphics-fan"),
            share(now as f32, most.map(|most| most as f32)),
            tr!("graphics-turns", turns = now),
        )),
        Some(Fan::Percent(speed)) => rows.push(row(
            tr!("graphics-fan"),
            Some(speed as f32 / FULL),
            percent(speed as f32),
        )),
        None => {}
    }
    if let Some(memory) = figures.memory {
        rows.push(match (kind, figures.most_memory) {
            (Kind::Integrated, _) => Row::value(
                tr!("memory"),
                tr!(
                    "graphics-shared-memory",
                    size = tr!("gigabytes", size = gigabytes(memory))
                ),
            ),
            (_, most) => row(
                tr!("memory"),
                most.map(|most| memory as f32 / most as f32),
                of(gigabytes(memory), most.map(gigabytes), "GB"),
            ),
        });
    }
    if let Some(now) = figures.frequency {
        let most = figures.most_frequency.filter(|most| *most > 0);
        rows.push(row(
            tr!("graphics-frequency"),
            share(now as f32, most.map(|most| most as f32)),
            of(now.to_string(), most.map(|most| most.to_string()), "MHz"),
        ));
    }
    rows
}

#[derive(PartialEq)]
struct LimitSlider {
    card: Card,
    limit: PowerLimit,
}

impl Component for LimitSlider {
    fn render(&self) -> impl IntoElement {
        let limit = self.limit;
        let mut asked = use_state(|| None::<f32>);
        let mut failed = use_state(|| false);
        if asked.peek().is_some_and(|asked| asked == limit.now.round()) {
            asked.set(None);
        }
        let current = asked.read().unwrap_or(limit.now);
        let card = self.card.clone();
        let shown = use_synced(current, move |wanted: f32| {
            let mut asked = asked;
            let (card, watts) = (card.clone(), wanted.round());
            if watts == limit.now.round() {
                return Ok(());
            }
            asked.set(Some(watts));
            run_while_shown(
                move || power_limit::set(&card, watts as u32),
                move |changed| {
                    if let Err(error) = changed {
                        asked.set(None);
                        failed.set(!refused(&error));
                        eprintln!("the power limit was not changed: {error}");
                    }
                },
            );
            Ok(())
        });
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(
                rect().width(Size::px(SETTINGS_GRAPHICS_BAR)).child(
                    Slider::new(tr!("graphics-power-limit"), shown)
                        .range(limit.least.ceil()..=limit.most.floor())
                        .continuous(false)
                        .disabled(asked.read().is_some()),
                ),
            )
            .child(secondary(format!("{:.0} W", *shown.read())))
            .alert(failed, move || {
                Alert::new(tr!("graphics-power-limit-failed"), "").single_button()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_graph_keeps_one_minute_and_starts_again_after_the_window_was_hidden() {
        let second = Duration::from_secs(1);
        let mut history = Vec::new();
        for usage in 0..80 {
            history = remembered(history, Some(usage as f32), second);
        }
        assert_eq!((history.len(), history[0]), (HISTORY, 19.0));
        let after = remembered(history.clone(), Some(7.0), Duration::from_secs(40));
        assert_eq!(after, [7.0]);
        assert!(remembered(history, None, second).is_empty());
    }
}
