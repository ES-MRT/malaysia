use std::collections::BTreeSet;

use cursetools::cups::paper;
use cursetools::ipp::{Attributes, NAME, Value, keyword};
use malaysia_config::PrintSettings;

pub const PORTRAIT: i32 = 3;
const LANDSCAPE: i32 = 4;
const REVERSE_LANDSCAPE: i32 = 5;
const REVERSE_PORTRAIT: i32 = 6;
const POINTS_PER_MM: f32 = 72.0 / 25.4;

#[derive(Clone, Debug, PartialEq)]
pub enum Pages {
    All,
    Range(usize, usize),
    Selection(BTreeSet<usize>),
}

impl Pages {
    pub fn chosen(&self, count: usize) -> Vec<usize> {
        match self {
            Pages::All => (0..count).collect(),
            Pages::Range(from, to) => (0..count)
                .filter(|page| (*from..=*to).contains(&(page + 1)))
                .collect(),
            Pages::Selection(pages) => pages.iter().copied().filter(|page| *page < count).collect(),
        }
    }

    pub fn toggled(&self, page: usize, count: usize) -> Pages {
        let mut pages: BTreeSet<usize> = self.chosen(count).into_iter().collect();
        if !pages.remove(&page) {
            pages.insert(page);
        }
        Pages::Selection(pages)
    }
}

pub fn ranges(pages: &[usize]) -> Vec<Value> {
    pages
        .chunk_by(|before, after| before + 1 == *after)
        .filter_map(|run| {
            Some(Value::Range(
                *run.first()? as i32 + 1,
                *run.last()? as i32 + 1,
            ))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub width: f32,
    pub height: f32,
    pub places: Vec<Place>,
}

pub fn per_sheet(settings: &PrintSettings) -> usize {
    match settings.pages_per_sheet {
        many @ (2 | 4 | 6 | 9 | 16) => many as usize,
        _ => 1,
    }
}

pub fn sheet(
    paper: (f32, f32),
    pages: &[(f32, f32)],
    turned: bool,
    settings: &PrintSettings,
) -> Sheet {
    let (short, long) = (paper.0.min(paper.1), paper.0.max(paper.1));
    let first = pages.first().copied().unwrap_or((short, long));
    let landscape = (first.0 > first.1) != turned;
    let (columns, rows) = match (per_sheet(settings), landscape) {
        (2, false) => (2, 1),
        (2, true) => (1, 2),
        (6, false) => (3, 2),
        (6, true) => (2, 3),
        (many, _) => {
            let side = many.isqrt();
            (side, side)
        }
    };
    let (width, height) = match landscape != (columns != rows) {
        true => (long, short),
        false => (short, long),
    };
    let cell = (width / columns as f32, height / rows as f32);
    let grows = settings.fit || columns * rows > 1;
    let places = pages.iter().enumerate().map(|(index, page)| {
        let (column, row) = match settings.direction.as_str() {
            "rltb" => (columns - 1 - index % columns, index / columns),
            "tblr" => (index / rows, index % rows),
            "tbrl" => (columns - 1 - index / rows, index % rows),
            _ => (index % columns, index / columns),
        };
        let fitting = (cell.0 / page.0).min(cell.1 / page.1);
        let scale = match grows {
            true => fitting,
            false => fitting.min(1.0),
        };
        let (wide, tall) = (page.0 * scale, page.1 * scale);
        Place {
            x: column as f32 * cell.0 + (cell.0 - wide) / 2.0,
            y: row as f32 * cell.1 + (cell.1 - tall) / 2.0,
            width: wide,
            height: tall,
        }
    });
    Sheet {
        width,
        height,
        places: places.collect(),
    }
}

pub fn paper_points(name: &str) -> Option<(f32, f32)> {
    let paper = paper(name)?;
    Some((paper.width * POINTS_PER_MM, paper.height * POINTS_PER_MM))
}

pub fn paper_like(page: (f32, f32), papers: &[String]) -> Option<&String> {
    const SLACK: f32 = 4.0;
    let (short, long) = (page.0.min(page.1), page.0.max(page.1));
    papers.iter().find(|name| {
        paper_points(name).is_some_and(|(width, height)| {
            (width.min(height) - short).abs() < SLACK && (width.max(height) - long).abs() < SLACK
        })
    })
}

pub struct Print<'a> {
    pub settings: &'a PrintSettings,
    pub paper: &'a str,
    pub pages: Option<&'a [usize]>,
    pub landscape: Option<bool>,
}

pub fn options(print: &Print, offered: &Attributes) -> Attributes {
    let settings = print.settings;
    let mut options = Attributes::default();
    let offers = |name: &str, value: &str| {
        !value.is_empty() && offered.texts(name).iter().any(|each| each == value)
    };
    options.set("copies", vec![Value::Integer(settings.copies.max(1))]);
    if settings.copies > 1 {
        let handling = match settings.collate {
            true => "separate-documents-collated-copies",
            false => "separate-documents-uncollated-copies",
        };
        options.set("multiple-document-handling", vec![keyword(handling)]);
    }
    let kind = offers("media-type-supported", &settings.paper_type);
    let tray = offers("media-source-supported", &settings.tray);
    match (paper(print.paper), kind || tray) {
        (Some(size), true) => {
            let hundredths = |length: f32| Value::Integer((length * 100.0).round() as i32);
            let mut media = Attributes::default().with(
                "media-size",
                Value::Collection(
                    Attributes::default()
                        .with("x-dimension", hundredths(size.width))
                        .with("y-dimension", hundredths(size.height)),
                ),
            );
            if tray {
                media.set("media-source", vec![keyword(&settings.tray)]);
            }
            if kind {
                media.set("media-type", vec![keyword(&settings.paper_type)]);
            }
            options.set("media-col", vec![Value::Collection(media)]);
        }
        (Some(_), false) => options.set("media", vec![keyword(print.paper)]),
        (None, _) => {}
    }
    for (name, value) in [
        ("sides", &settings.sides),
        ("output-bin", &settings.bin),
        ("job-sheets", &settings.cover),
    ] {
        if offers(&format!("{name}-supported"), value) {
            let value = match name {
                "job-sheets" => Value::Text(NAME, value.clone()),
                _ => keyword(value),
            };
            options.set(name, vec![value]);
        }
    }
    if offers("print-color-mode-supported", "color") {
        let mode = match settings.color {
            true => "color",
            false => "monochrome",
        };
        options.set("print-color-mode", vec![keyword(mode)]);
    }
    for (name, value) in [
        ("print-quality", settings.quality),
        ("finishings", settings.finishing),
    ] {
        if offered
            .numbers(&format!("{name}-supported"))
            .contains(&value)
        {
            options.set(name, vec![Value::Enum(value)]);
        }
    }
    if let Some(pages) = print.pages {
        options.set("page-ranges", ranges(pages));
    }
    let upside_down = settings.reverse_orientation;
    if print.landscape.is_some() || upside_down {
        let orientation = match (print.landscape == Some(true), upside_down) {
            (false, false) => PORTRAIT,
            (true, false) => LANDSCAPE,
            (true, true) => REVERSE_LANDSCAPE,
            (false, true) => REVERSE_PORTRAIT,
        };
        options.set("orientation-requested", vec![Value::Enum(orientation)]);
    }
    if per_sheet(settings) > 1 {
        options.set("number-up", vec![Value::Integer(settings.pages_per_sheet)]);
        if !settings.direction.is_empty() {
            options.set("number-up-layout", vec![keyword(&settings.direction)]);
        }
    }
    if !settings.border.is_empty() {
        options.set("page-border", vec![keyword(&settings.border)]);
    }
    if settings.mirror {
        options.set("mirror", vec![Value::Boolean(true)]);
    }
    if !settings.sheets.is_empty() {
        options.set("page-set", vec![keyword(&settings.sheets)]);
    }
    if settings.reverse {
        options.set("page-delivery", vec![keyword("reverse-order")]);
    }
    if settings.fit {
        options.set("print-scaling", vec![keyword("fit")]);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f32, f32) = (595.0, 842.0);

    fn many(pages: i32, direction: &str) -> PrintSettings {
        PrintSettings {
            pages_per_sheet: pages,
            direction: direction.into(),
            ..PrintSettings::default()
        }
    }

    #[test]
    fn neighbouring_pages_become_one_range_counted_from_one() {
        assert_eq!(
            ranges(&[0, 1, 2, 5, 7, 8]),
            [Value::Range(1, 3), Value::Range(6, 6), Value::Range(8, 9)]
        );
    }

    #[test]
    fn a_page_taken_out_of_all_leaves_the_others_selected() {
        let pages = Pages::All.toggled(1, 3);
        assert_eq!(pages.chosen(3), [0, 2]);
        assert_eq!(pages.toggled(1, 3).chosen(3), [0, 1, 2]);
        assert_eq!(Pages::Range(2, 9).chosen(3), [1, 2]);
    }

    #[test]
    fn two_upright_pages_share_a_lying_sheet_in_the_asked_direction() {
        let shared = sheet(A4, &[A4, A4], false, &many(2, "rltb"));
        assert!(shared.width > shared.height);
        assert!(shared.places[0].x > shared.places[1].x);
        let down = sheet(A4, &[A4; 4], false, &many(4, "tblr"));
        assert_eq!(down.places[0].x, down.places[1].x);
        assert!(down.places[1].y > down.places[0].y);
    }

    #[test]
    fn a_small_page_keeps_its_size_until_it_is_asked_to_fit_and_a_big_one_shrinks() {
        let small = (200.0, 300.0);
        let kept = sheet(A4, &[small], false, &PrintSettings::default());
        assert_eq!((kept.places[0].width, kept.places[0].height), small);
        let fit = PrintSettings {
            fit: true,
            ..PrintSettings::default()
        };
        assert!(sheet(A4, &[small], false, &fit).places[0].width > small.0);
        let big = sheet(A4, &[(1190.0, 1684.0)], false, &PrintSettings::default());
        assert!(big.places[0].width <= A4.0 + 0.1);
    }

    #[test]
    fn only_what_the_printer_offers_is_asked_of_it() {
        let settings = PrintSettings {
            sides: "two-sided-long-edge".into(),
            quality: 5,
            tray: "tray-9".into(),
            ..PrintSettings::default()
        };
        let mut offered = Attributes::default();
        offered.set("sides-supported", vec![keyword("one-sided")]);
        offered.set("print-quality-supported", vec![Value::Enum(5)]);
        let print = Print {
            settings: &settings,
            paper: "iso_a4_210x297mm",
            pages: None,
            landscape: None,
        };
        let asked = options(&print, &offered);
        assert_eq!(asked.text("sides"), None);
        assert_eq!(asked.number("print-quality"), Some(5));
        assert_eq!(asked.text("media"), Some("iso_a4_210x297mm"));
        assert_eq!(asked.text("print-color-mode"), None);
    }
}
