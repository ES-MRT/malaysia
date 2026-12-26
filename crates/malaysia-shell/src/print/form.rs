use bk::prelude::*;
use bk::style::text;
use bk::views::group::DisclosureGroup;
use cursetools::cups::{self, Printer};
use cursetools::ipp::{Attributes, Value};
use malaysia_config::PrintSettings;
use malaysia_design::PRINT_PAGES_GAP;

use super::controls::{Choice, Number, Radio, Radios, Toggle};
use super::job::{Pages, per_sheet};
use crate::localize::tr;
use crate::printers::{supplies, trouble_name};

const MOST_COPIES: usize = 999;
const NO_FINISHING: i32 = 3;

type Named = (String, String);

#[derive(Clone, Copy, PartialEq)]
pub struct Groups {
    media: State<bool>,
    layout: State<bool>,
    handling: State<bool>,
    finishing: State<bool>,
    info: State<bool>,
}

pub fn use_groups() -> Groups {
    Groups {
        media: use_state(|| false),
        layout: use_state(|| false),
        handling: use_state(|| false),
        finishing: use_state(|| false),
        info: use_state(|| false),
    }
}

pub struct Parts<'a> {
    pub settings: State<PrintSettings>,
    pub pages: State<Pages>,
    pub turned: State<bool>,
    pub count: Option<usize>,
    pub lying: bool,
    pub paper: &'a str,
    pub offered: &'a Attributes,
    pub printer: Option<&'a Printer>,
    pub groups: Groups,
}

fn spelled(keyword: &str) -> String {
    let mut words = keyword.replace(['-', '_'], " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    words
}

fn paper_label(name: &str) -> Option<String> {
    let paper = cups::paper(name)?;
    let short = match name
        .split('_')
        .take(2)
        .collect::<Vec<_>>()
        .join("_")
        .as_str()
    {
        "na_letter" => tr!("print-paper-letter").to_owned(),
        "na_legal" => tr!("print-paper-legal").to_owned(),
        "na_ledger" => tr!("print-paper-tabloid").to_owned(),
        _ => paper.name,
    };
    Some(match paper.inches {
        true => tr!(
            "print-paper-inches",
            name = short,
            width = format!("{:.2}", paper.width / cups::MM_PER_INCH),
            height = format!("{:.2}", paper.height / cups::MM_PER_INCH)
        ),
        false => tr!(
            "print-paper-millimeters",
            name = short,
            width = format!("{:.0}", paper.width),
            height = format!("{:.0}", paper.height)
        ),
    })
}

fn kind_label(kind: &str) -> String {
    match kind {
        "auto" => tr!("print-auto-select"),
        "stationery" => tr!("print-type-plain"),
        "stationery-letterhead" => tr!("print-type-letterhead"),
        "stationery-recycled" => tr!("print-type-recycled"),
        "photographic" => tr!("print-type-photo"),
        "photographic-glossy" => tr!("print-type-glossy"),
        "photographic-matte" => tr!("print-type-matte"),
        "envelope" => tr!("print-type-envelope"),
        "cardstock" => tr!("print-type-cardstock"),
        "labels" => tr!("print-type-labels"),
        "transparency" => tr!("print-type-transparency"),
        kind => return spelled(kind),
    }
    .to_owned()
}

fn tray_label(tray: &str) -> String {
    match tray {
        "auto" => tr!("print-auto-select").to_owned(),
        "manual" => tr!("print-tray-manual").to_owned(),
        "by-pass-tray" => tr!("print-tray-multipurpose").to_owned(),
        "envelope" => tr!("print-type-envelope").to_owned(),
        "face-down" => tr!("print-bin-face-down").to_owned(),
        "face-up" => tr!("print-bin-face-up").to_owned(),
        tray => match tray.strip_prefix("tray-") {
            Some(number) => tr!("print-tray", number = number),
            None => spelled(tray),
        },
    }
}

fn cover_label(cover: &str) -> String {
    match cover {
        "none" => tr!("print-cover-none"),
        "standard" => tr!("print-cover-standard"),
        "confidential" => tr!("print-cover-confidential"),
        "secret" => tr!("print-cover-secret"),
        "topsecret" => tr!("print-cover-top-secret"),
        "classified" => tr!("print-cover-classified"),
        "unclassified" => tr!("print-cover-unclassified"),
        cover => return spelled(cover),
    }
    .to_owned()
}

fn finishing_label(finishing: i32) -> Option<&'static str> {
    Some(match finishing {
        NO_FINISHING => tr!("print-finish-none"),
        4 => tr!("print-finish-staple"),
        5 => tr!("print-finish-punch"),
        8 => tr!("print-finish-saddle"),
        10 => tr!("print-finish-fold"),
        20 => tr!("print-finish-staple-top-left"),
        21 => tr!("print-finish-staple-bottom-left"),
        22 => tr!("print-finish-staple-top-right"),
        23 => tr!("print-finish-staple-bottom-right"),
        28 => tr!("print-finish-staple-left"),
        _ => return None,
    })
}

impl Parts<'_> {
    fn pick(
        &self,
        label: &'static str,
        items: Vec<Named>,
        shown: &str,
        field: fn(&mut PrintSettings) -> &mut String,
    ) -> Row {
        let mut settings = self.settings;
        let chosen = items
            .iter()
            .position(|(value, _)| value == shown)
            .unwrap_or(0);
        let (values, names): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        Row::new(label).control(Choice {
            label,
            icon: None,
            names,
            actions: Vec::new(),
            chosen,
            choose: Callback::new(move |index: usize| {
                *field(&mut settings.write()) = values[index].clone();
            }),
        })
    }

    fn fixed(
        &self,
        label: &'static str,
        items: &[(&str, &'static str)],
        field: fn(&mut PrintSettings) -> &mut String,
    ) -> Row {
        let shown = field(&mut self.settings.read().clone()).clone();
        let items = items
            .iter()
            .map(|(value, name)| ((*value).to_owned(), (*name).to_owned()));
        self.pick(label, items.collect(), &shown, field)
    }

    fn offers(
        &self,
        label: &'static str,
        attribute: &str,
        name: fn(&str) -> String,
        field: fn(&mut PrintSettings) -> &mut String,
    ) -> Option<Row> {
        let values = self.offered.texts(&format!("{attribute}-supported"));
        let chosen = field(&mut self.settings.read().clone()).clone();
        let shown = match values.contains(&chosen) {
            true => chosen,
            false => self
                .offered
                .text(&format!("{attribute}-default"))
                .unwrap_or_default()
                .to_owned(),
        };
        let items: Vec<Named> = values
            .into_iter()
            .map(|value| {
                let name = name(&value);
                (value, name)
            })
            .collect();
        (items.len() > 1).then(|| self.pick(label, items, &shown, field))
    }

    fn numbered(
        &self,
        label: &'static str,
        items: Vec<(i32, String)>,
        shown: i32,
        field: fn(&mut PrintSettings) -> &mut i32,
    ) -> Row {
        let mut settings = self.settings;
        let chosen = items
            .iter()
            .position(|(value, _)| *value == shown)
            .unwrap_or(0);
        let (values, names): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        Row::new(label).control(Choice {
            label,
            icon: None,
            names,
            actions: Vec::new(),
            chosen,
            choose: Callback::new(move |index: usize| {
                *field(&mut settings.write()) = values[index];
            }),
        })
    }

    fn toggle(&self, label: &'static str, field: fn(&mut PrintSettings) -> &mut bool) -> Row {
        let mut settings = self.settings;
        Row::new(label).control(Toggle {
            label,
            on: *field(&mut settings.read().clone()),
            turn: Callback::new(move |on| *field(&mut settings.write()) = on),
        })
    }

    fn pages(&self, count: usize) -> Element {
        let mut pages = self.pages;
        let now = pages.read().clone();
        let (from, to) = match now {
            Pages::Range(from, to) => (from, to.min(count)),
            _ => (1, count),
        };
        let bound = |label, value, set: fn(usize, usize, usize) -> Pages| Number {
            label,
            value,
            most: count,
            set: Callback::new(move |value| pages.set(set(value, from, to))),
        };
        let palette = Palette::current();
        VStack::new()
            .spacing(PRINT_PAGES_GAP)
            .cross_align(Alignment::Start)
            .child(text(tr!("print-pages"), BODY, palette.label))
            .child(Radio {
                label: tr!("print-pages-all", pages = count),
                on: now == Pages::All,
                choose: Callback::new(move |_| pages.set(Pages::All)),
            })
            .child(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(Radio {
                        label: tr!("print-pages-from").to_owned(),
                        on: matches!(now, Pages::Range(..)),
                        choose: Callback::new(move |_| pages.set(Pages::Range(1, count))),
                    })
                    .child(bound(tr!("print-pages-from"), from, |value, _, to| {
                        Pages::Range(value, to.max(value))
                    }))
                    .child(text(tr!("print-pages-to"), BODY, palette.label))
                    .child(bound(tr!("print-pages-to"), to, |value, from, _| {
                        Pages::Range(from.min(value), value)
                    })),
            )
            .child(Radio {
                label: tr!("print-pages-selection").to_owned(),
                on: matches!(now, Pages::Selection(_)),
                choose: Callback::new(move |_| {
                    let chosen = pages.peek().chosen(count).into_iter().collect();
                    pages.set(Pages::Selection(chosen));
                }),
            })
            .child(text(
                tr!("print-pages-sidebar"),
                CAPTION,
                palette.secondary_label,
            ))
            .into_element()
    }

    pub fn main(&self) -> Section {
        let settings = self.settings.read().clone();
        let mut store = self.settings;
        let mut turned = self.turned;
        let (lying, now) = (self.lying, *turned.read());
        let copies = match self.offered.first("copies-supported") {
            Some(Value::Range(_, most)) => (*most).clamp(1, MOST_COPIES as i32) as usize,
            _ => MOST_COPIES,
        };
        let mut section = Section::new().row(Row::new(tr!("print-copies")).control(Number {
            label: tr!("print-copies"),
            value: settings.copies.max(1) as usize,
            most: copies,
            set: Callback::new(move |copies| store.write().copies = copies as i32),
        }));
        if let Some(count) = self.count {
            section = section.child(self.pages(count));
        }
        let modes = self.offered.texts("print-color-mode-supported");
        if modes.iter().any(|mode| mode == "color") {
            section = section.row(self.toggle(tr!("print-in-color"), |it| &mut it.color));
        }
        let sides = self.offers(
            tr!("print-double-sided"),
            "sides",
            |sides| {
                match sides {
                    "two-sided-long-edge" => tr!("print-sides-long"),
                    "two-sided-short-edge" => tr!("print-sides-short"),
                    _ => tr!("print-sides-one"),
                }
                .to_owned()
            },
            |it| &mut it.sides,
        );
        if let Some(sides) = sides {
            section = section.row(sides);
        }
        let papers: Vec<Named> = self
            .offered
            .texts("media-supported")
            .into_iter()
            .filter_map(|paper| Some((paper.clone(), paper_label(&paper)?)))
            .collect();
        if !papers.is_empty() {
            let row = self.pick(tr!("print-paper-size"), papers, self.paper, |it| {
                &mut it.paper
            });
            section = section.row(row);
        }
        section.row(Row::new(tr!("print-orientation")).control(Radios {
            label: tr!("print-orientation"),
            names: [tr!("print-portrait"), tr!("print-landscape")],
            chosen: usize::from(lying != now),
            choose: Callback::new(move |chosen| turned.set((chosen == 1) != lying)),
        }))
    }

    fn media(&self) -> Vec<Row> {
        let qualities: Vec<(i32, String)> = self
            .offered
            .numbers("print-quality-supported")
            .into_iter()
            .filter_map(|quality| {
                let name = match quality {
                    3 => tr!("print-quality-draft"),
                    4 => tr!("print-quality-normal"),
                    5 => tr!("print-quality-best"),
                    _ => return None,
                };
                Some((quality, name.to_owned()))
            })
            .collect();
        let quality = match self.settings.read().quality {
            0 => self.offered.number("print-quality-default").unwrap_or(4),
            quality => quality,
        };
        let quality = (qualities.len() > 1).then(|| {
            self.numbered(tr!("print-quality"), qualities, quality, |it| {
                &mut it.quality
            })
        });
        [
            self.offers(tr!("print-feed"), "media-source", tray_label, |it| {
                &mut it.tray
            }),
            self.offers(tr!("print-paper-type"), "media-type", kind_label, |it| {
                &mut it.paper_type
            }),
            quality,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn layout(&self) -> Vec<Row> {
        let many: Vec<(i32, String)> = self
            .offered
            .numbers("number-up-supported")
            .into_iter()
            .map(|pages| (pages, pages.to_string()))
            .collect();
        if many.is_empty() {
            return Vec::new();
        }
        let settings = self.settings.read().clone();
        let mut rows = vec![self.numbered(
            tr!("print-per-sheet"),
            many,
            settings.pages_per_sheet,
            |it| &mut it.pages_per_sheet,
        )];
        if per_sheet(&settings) > 1 {
            rows.push(self.fixed(
                tr!("print-direction"),
                &[
                    ("", tr!("print-direction-lrtb")),
                    ("rltb", tr!("print-direction-rltb")),
                    ("tblr", tr!("print-direction-tblr")),
                    ("tbrl", tr!("print-direction-tbrl")),
                ],
                |it| &mut it.direction,
            ));
        }
        rows.push(self.fixed(
            tr!("print-border"),
            &[
                ("", tr!("print-border-none")),
                ("single", tr!("print-border-hairline")),
                ("single-thick", tr!("print-border-thin")),
                ("double", tr!("print-border-double-hairline")),
                ("double-thick", tr!("print-border-double-thin")),
            ],
            |it| &mut it.border,
        ));
        rows.push(self.toggle(tr!("print-reverse-orientation"), |it| {
            &mut it.reverse_orientation
        }));
        rows.push(self.toggle(tr!("print-flip"), |it| &mut it.mirror));
        rows
    }

    fn handling(&self) -> Vec<Row> {
        let mut settings = self.settings;
        let reverse = settings.read().reverse;
        let order = Row::new(tr!("print-order")).control(Choice {
            label: tr!("print-order"),
            icon: None,
            names: [tr!("print-order-normal"), tr!("print-order-reverse")]
                .map(str::to_owned)
                .into(),
            actions: Vec::new(),
            chosen: usize::from(reverse),
            choose: Callback::new(move |chosen| settings.write().reverse = chosen == 1),
        });
        let mut rows = vec![
            self.toggle(tr!("print-collate"), |it| &mut it.collate),
            self.fixed(
                tr!("print-sheets"),
                &[
                    ("", tr!("print-sheets-all")),
                    ("odd", tr!("print-sheets-odd")),
                    ("even", tr!("print-sheets-even")),
                ],
                |it| &mut it.sheets,
            ),
            order,
            self.toggle(tr!("print-fit"), |it| &mut it.fit),
        ];
        rows.extend(
            self.offers(tr!("print-cover"), "job-sheets", cover_label, |it| {
                &mut it.cover
            }),
        );
        rows
    }

    fn finishing(&self) -> Vec<Row> {
        let finishings: Vec<(i32, String)> = self
            .offered
            .numbers("finishings-supported")
            .into_iter()
            .filter_map(|finishing| Some((finishing, finishing_label(finishing)?.to_owned())))
            .collect();
        let chosen = self.settings.read().finishing;
        let finishing = (finishings.len() > 1).then(|| {
            self.numbered(tr!("print-finishing"), finishings, chosen, |it| {
                &mut it.finishing
            })
        });
        let bin = self.offers(tr!("print-bin"), "output-bin", tray_label, |it| &mut it.bin);
        finishing.into_iter().chain(bin).collect()
    }

    fn info(&self) -> Vec<Row> {
        let Some(printer) = self.printer else {
            return Vec::new();
        };
        let mut rows: Vec<Row> = [
            (tr!("printer-info-name"), &printer.name),
            (tr!("printer-info-location"), &printer.location),
            (tr!("printer-info-model"), &printer.model),
        ]
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .map(|(label, value)| Row::value(label, value.clone()))
        .collect();
        if let Some(trouble) = printer.trouble {
            rows.push(Row::value(
                tr!("printer-info-status"),
                trouble_name(trouble),
            ));
        }
        rows.extend(supplies(printer));
        rows
    }

    pub fn groups(&self) -> Vec<Section> {
        [
            (tr!("print-media-quality"), self.groups.media, self.media()),
            (tr!("print-layout"), self.groups.layout, self.layout()),
            (
                tr!("print-paper-handling"),
                self.groups.handling,
                self.handling(),
            ),
            (
                tr!("print-finishing-options"),
                self.groups.finishing,
                self.finishing(),
            ),
            (tr!("printer-info"), self.groups.info, self.info()),
        ]
        .into_iter()
        .filter(|(_, _, rows)| !rows.is_empty())
        .map(|(label, open, rows)| {
            let header = DisclosureGroup::new(label).is_expanded(open);
            let section = Section::new().header(header);
            match *open.read() {
                true => rows.into_iter().fold(section, Section::row),
                false => section,
            }
        })
        .collect()
    }
}
