use bk::choices::RadioGroup;
use bk::prelude::*;
use bk::styles::{CornerStyle, Shape, StateValue};
use config::{Address, AgeRange};
use ctdesign::{CHECKBOX, FOOTNOTE};
use design::{
    GREETINGS_ADDRESS_SPACING, GREETINGS_AGE_ROW_CHEVRON, GREETINGS_AGE_ROW_CHEVRON_INSET,
    GREETINGS_AGE_ROW_GAP, GREETINGS_AGE_ROW_HEIGHT, GREETINGS_AGE_ROW_LEAD,
    GREETINGS_AGE_ROW_RADIUS, GREETINGS_AGE_ROW_SYMBOL, GREETINGS_COLUMN_WIDTH,
    GREETINGS_SYMBOL_INK,
};
use torin::prelude::{Gaps, Position};

use crate::localize::tr;

pub const ADDRESS: &[u8] = include_bytes!("address.svg");
pub const AGE: &[u8] = include_bytes!("age.svg");
pub const NO_ADDRESS: usize = Address::NAMES.len();

const AGES: [(AgeRange, &[u8]); 3] = [
    (AgeRange::Child, include_bytes!("child.svg")),
    (AgeRange::Teen, include_bytes!("teen.svg")),
    (AgeRange::Adult, include_bytes!("adult.svg")),
];

fn age_text(age: AgeRange) -> (&'static str, &'static str) {
    match age {
        AgeRange::Child => (tr!("greetings-child"), tr!("greetings-child-years")),
        AgeRange::Teen => (tr!("greetings-teen"), tr!("greetings-teen-years")),
        _ => (tr!("greetings-adult"), tr!("greetings-adult-years")),
    }
}

fn note(text: &'static str) -> Text {
    Text::new(text)
        .font(FOOTNOTE)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

pub fn address(chosen: State<usize>) -> impl IntoElement {
    let left = CHECKBOX.size + CHECKBOX.gap;
    let examples = [
        tr!("greetings-feminine-example"),
        tr!("greetings-masculine-example"),
        tr!("greetings-neutral-example"),
    ];
    rect()
        .child(
            RadioGroup::new(tr!("greetings-address"), chosen)
                .style(|style| RadioGroupStyle {
                    spacing: GREETINGS_ADDRESS_SPACING,
                    ..style
                })
                .option(tr!("greetings-feminine"))
                .option(tr!("greetings-masculine"))
                .option(tr!("greetings-neutral")),
        )
        .children(examples.into_iter().enumerate().map(|(index, example)| {
            let top = CHECKBOX.size + index as f32 * (CHECKBOX.size + GREETINGS_ADDRESS_SPACING);
            rect()
                .position(Position::new_absolute().left(left).top(top))
                .width(Size::px(GREETINGS_COLUMN_WIDTH - left))
                .on_press(move |_| {
                    let mut chosen = chosen;
                    chosen.set(index)
                })
                .child(note(example))
                .into_element()
        }))
        .padding(Gaps::new(0.0, 0.0, GREETINGS_ADDRESS_SPACING, 0.0))
}

pub fn age(choose: impl Fn(AgeRange) + Clone + 'static) -> impl IntoElement {
    VStack::new()
        .width(Size::fill())
        .spacing(GREETINGS_AGE_ROW_GAP)
        .children(AGES.map(|(age, symbol)| {
            let (title, years) = age_text(age);
            let choose = choose.clone();
            Button::new(title)
                .style(|style| ButtonStyle {
                    height: GREETINGS_AGE_ROW_HEIGHT,
                    padding_x: 0.0,
                    shape: Shape::RoundedRectangle {
                        radius: GREETINGS_AGE_ROW_RADIUS,
                        style: CornerStyle::Continuous,
                    },
                    background: StateValue::new(ShapeStyle::Color(
                        bk::theme::resolved().surfaces.card,
                    )),
                    border: None,
                    ..style
                })
                .width(Size::fill())
                .label(move || {
                    HStack::new()
                        .width(Size::px(GREETINGS_COLUMN_WIDTH))
                        .cross_align(Alignment::Center)
                        .padding(Gaps::new(0.0, GREETINGS_AGE_ROW_CHEVRON_INSET, 0.0, 0.0))
                        .spacing(0.0)
                        .child(
                            rect()
                                .width(Size::px(GREETINGS_AGE_ROW_LEAD))
                                .cross_align(Alignment::Center)
                                .child(
                                    Image::data(symbol)
                                        .rendering_mode(TemplateRenderingMode::Template)
                                        .size(GREETINGS_AGE_ROW_SYMBOL)
                                        .color(GREETINGS_SYMBOL_INK),
                                ),
                        )
                        .child(
                            VStack::new()
                                .cross_align(Alignment::Start)
                                .spacing(0.0)
                                .child(Text::new(title))
                                .child(note(years)),
                        )
                        .child(Spacer::new())
                        .child(
                            Image::system(Symbol::ChevronRight)
                                .size(GREETINGS_AGE_ROW_CHEVRON)
                                .color(Palette::current().secondary_label),
                        )
                })
                .on_press(move |_| choose(age))
                .into_element()
        }))
}
