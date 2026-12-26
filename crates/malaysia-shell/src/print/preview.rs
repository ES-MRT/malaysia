use bk::group::{CompositingGroup, GroupEffect};
use bk::prelude::*;
use bk::style::text;
use bk::styles::TableStyle;
use bk::theme::color;
use malaysia_config::PrintSettings;
use malaysia_design::{
    PRINT_BORDER_FINE, PRINT_BORDER_GAP, PRINT_BORDER_INK, PRINT_BORDER_NORMAL,
    PRINT_CAPSULE_BOTTOM, PRINT_CAPSULE_GAP, PRINT_CAPSULE_HEIGHT, PRINT_CAPSULE_OPACITY,
    PRINT_CAPSULE_PADDING, PRINT_PAGE_GAP, PRINT_PAGE_WIDTH, PRINT_PAPER, PRINT_PAPER_EDGE,
    PRINT_PAPER_SHADOW,
};
use torin::prelude::{Gaps, Position};

use super::document::{Document, Pictures};
use super::job::{Pages, Place, Sheet, per_sheet, sheet};
use crate::localize::tr;

const CAPSULE_LAYER: i16 = 32;
const GRAY: [f32; 20] = [
    0.2126, 0.7152, 0.0722, 0.0, 0.0, 0.2126, 0.7152, 0.0722, 0.0, 0.0, 0.2126, 0.7152, 0.0722,
    0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
];

#[derive(PartialEq)]
pub struct Preview {
    pub document: Document,
    pub pictures: Pictures,
    pub ask: Callback<usize, ()>,
    pub paper: (f32, f32),
    pub turned: bool,
    pub gray: bool,
    pub settings: PrintSettings,
    pub pages: State<Pages>,
}

#[derive(PartialEq)]
struct Picture {
    page: usize,
    place: Place,
    pictures: Pictures,
    ask: Callback<usize, ()>,
}

impl Component for Picture {
    fn render(&self) -> impl IntoElement {
        let (page, pictures, ask) = (self.page, self.pictures, self.ask.clone());
        use_hook(move || {
            if !pictures.peek().contains_key(&page) {
                ask.call(page);
            }
        });
        let Place { width, height, .. } = self.place;
        rect().maybe_child(
            self.pictures
                .read()
                .get(&page)
                .cloned()
                .map(|picture| Image::data(picture).frame(width, height)),
        )
    }
}

fn border(kind: &str, content: Rect) -> Rect {
    let line = |width: f32, content: Rect| {
        content.border(Border::new().width(width).fill(color(PRINT_BORDER_INK)))
    };
    let width = match kind {
        "single" | "double" => PRINT_BORDER_FINE,
        "single-thick" | "double-thick" => PRINT_BORDER_NORMAL,
        _ => return content,
    };
    match kind.starts_with("double") {
        true => line(width, rect())
            .padding(PRINT_BORDER_GAP)
            .child(line(width, content)),
        false => line(width, content),
    }
}

impl Preview {
    fn sheets(&self) -> Vec<Vec<usize>> {
        let count = self.document.sizes.len();
        let pages = self.pages.read();
        let many = per_sheet(&self.settings);
        match many == 1 || matches!(&*pages, Pages::Selection(_)) {
            true => (0..count).map(|page| vec![page]).collect(),
            false => pages
                .chosen(count)
                .chunks(many)
                .map(<[usize]>::to_vec)
                .collect(),
        }
    }

    fn drawn(&self, pages: &[usize]) -> Sheet {
        let alone = PrintSettings {
            pages_per_sheet: match pages.len() {
                1 if matches!(&*self.pages.read(), Pages::Selection(_)) => 1,
                _ => self.settings.pages_per_sheet,
            },
            ..self.settings.clone()
        };
        let sizes: Vec<_> = pages
            .iter()
            .filter_map(|page| self.document.sizes.get(*page).copied())
            .collect();
        sheet(self.paper, &sizes, self.turned, &alone)
    }
}

fn paper(
    preview: &Preview,
    pages: &[usize],
    drawn: &Sheet,
    scale: f32,
) -> impl IntoElement + use<> {
    let settings = &preview.settings;
    let places = pages.iter().zip(&drawn.places).map(|(page, place)| {
        let place = Place {
            x: place.x * scale,
            y: place.y * scale,
            width: place.width * scale,
            height: place.height * scale,
        };
        rect()
            .key(*page)
            .position(Position::new_absolute().left(place.x).top(place.y))
            .width(Size::px(place.width))
            .height(Size::px(place.height))
            .child(border(
                &settings.border,
                rect().expanded().overflow(Overflow::Clip).child(Picture {
                    page: *page,
                    place,
                    pictures: preview.pictures,
                    ask: preview.ask.clone(),
                }),
            ))
    });
    let (width, height) = (drawn.width * scale, drawn.height * scale);
    let sheet = rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .background(color(PRINT_PAPER))
        .overflow(Overflow::Clip)
        .maybe(settings.mirror, |sheet| sheet.scale((-1.0, 1.0)))
        .maybe(settings.reverse_orientation, |sheet| sheet.rotate(180.0))
        .children(places);
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .shadow(
            Shadow::new()
                .y(1.0)
                .blur(PRINT_PAPER_EDGE)
                .color(color(PRINT_PAPER_SHADOW)),
        )
        .child(match preview.gray {
            true => CompositingGroup::new(GroupEffect::ColorMatrix(GRAY))
                .child(sheet)
                .into_element(),
            false => sheet.into_element(),
        })
}

fn capsule(caption: String, chosen: Option<bool>) -> impl IntoElement {
    let palette = Palette::current();
    let mark = chosen.map(|chosen| {
        Image::system(match chosen {
            true => Symbol::CheckmarkCircleFill,
            false => Symbol::Circle,
        })
        .size(CALLOUT.size as f32)
        .color(match chosen {
            true => palette.accent,
            false => palette.secondary_label,
        })
    });
    HStack::new()
        .spacing(PRINT_CAPSULE_GAP)
        .cross_align(Alignment::Center)
        .height(Size::px(PRINT_CAPSULE_HEIGHT))
        .padding(Gaps::new(
            0.0,
            PRINT_CAPSULE_PADDING,
            0.0,
            PRINT_CAPSULE_PADDING,
        ))
        .corner_radius(PRINT_CAPSULE_HEIGHT / 2.0)
        .background(color(ctdesign::Rgba {
            a: PRINT_CAPSULE_OPACITY,
            ..palette.window_background
        }))
        .maybe_child(mark)
        .child(text(caption, CALLOUT, palette.label))
}

impl Component for Preview {
    fn render(&self) -> impl IntoElement {
        let sheets = std::rc::Rc::new(self.sheets());
        let Some(first) = sheets.first().map(|pages| self.drawn(pages)) else {
            return rect().into_element();
        };
        let height = PRINT_PAGE_WIDTH * first.height / first.width;
        let count = self.document.sizes.len();
        let names: Vec<String> = (1..=sheets.len())
            .map(|sheet| tr!("print-page-of", page = sheet, pages = sheets.len()))
            .collect();
        let captions = names.clone();
        let preview = Preview {
            document: self.document.clone(),
            settings: self.settings.clone(),
            ask: self.ask.clone(),
            ..*self
        };
        let single = sheets.iter().all(|pages| pages.len() == 1) && self.document.pdf;
        List::new(tr!("print-preview"), names)
            .row(move |row| {
                let shown = &sheets[row];
                let drawn = preview.drawn(shown);
                let scale = (PRINT_PAGE_WIDTH / drawn.width).min(height / drawn.height);
                let mut pages = preview.pages;
                let page = shown[0];
                let chosen = single.then(|| pages.read().chosen(count).contains(&page));
                rect()
                    .width(Size::fill())
                    .height(Size::px(height + PRINT_PAGE_GAP))
                    .center()
                    .map(chosen, |row_view, chosen| {
                        row_view
                            .a11y_role(AccessibilityRole::CheckBox)
                            .a11y_alt(&*captions[row])
                            .a11y_builder(move |node| node.set_toggled(chosen.into()))
                            .on_press(move |_| {
                                let toggled = pages.peek().toggled(page, count);
                                pages.set(toggled);
                            })
                    })
                    .child(paper(&preview, shown, &drawn, scale))
                    .child(
                        rect()
                            .position(
                                Position::new_absolute()
                                    .left(0.0)
                                    .bottom(PRINT_CAPSULE_BOTTOM),
                            )
                            .layer(CAPSULE_LAYER)
                            .width(Size::fill())
                            .cross_align(Alignment::Center)
                            .child(capsule(captions[row].clone(), chosen)),
                    )
            })
            .style(move |style| TableStyle {
                row_height: style.font.line_height as f32,
                padding_x: 0.0,
                row_inset: 0.0,
                background: StateValue::new(ShapeStyle::Clear),
                row_separator: None,
                ..style
            })
            .width(Size::fill())
            .height(Size::fill())
            .into_element()
    }
}
