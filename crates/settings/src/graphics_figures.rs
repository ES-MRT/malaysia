use bk::interaction::use_interaction;
use bk::prelude::*;
use ctdesign::{FOCUS_RING, HAIRLINE};
use design::SETTINGS_GRAPHICS_FIGURE_RADIUS;
use services::gpu::{Fan, Kind, Reading};

use crate::controls::secondary;
use crate::graphics_live::percent;
use crate::localize::tr;

const FULL: f64 = 100.0;
const GIB: f64 = 1_073_741_824.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Figure {
    Usage,
    Temperature,
    Power,
    Fan,
    Memory,
    Frequency,
}

impl Figure {
    pub const COUNT: usize = 6;
    pub const ALL: [Figure; Figure::COUNT] = [
        Figure::Usage,
        Figure::Temperature,
        Figure::Power,
        Figure::Fan,
        Figure::Memory,
        Figure::Frequency,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Figure::Usage => tr!("graphics-usage-short"),
            Figure::Temperature => tr!("graphics-temperature"),
            Figure::Power => tr!("graphics-power"),
            Figure::Fan => tr!("graphics-fan"),
            Figure::Memory => tr!("memory"),
            Figure::Frequency => tr!("graphics-frequency"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub figure: Figure,
    pub value: f64,
    pub most: Option<f64>,
    pub unit: &'static str,
    pub shown: String,
    note: String,
}

pub fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / GIB
}

pub fn known(kind: Kind, reading: &Reading) -> Vec<Known> {
    let figures = &reading.figures;
    let of_the_card = match kind {
        Kind::Integrated => tr!("graphics-of-the-graphics"),
        _ => tr!("graphics-of-the-card"),
    };
    let of = |most: Option<String>| match most {
        Some(most) => tr!("graphics-of-most", most = most),
        None => of_the_card.to_owned(),
    };
    let measured = |figure, unit: &'static str, value: f64, most: Option<f64>| {
        let shown = |value: f64| match figure {
            Figure::Memory => format!("{value:.1}{unit}"),
            _ => format!("{value:.0}{unit}"),
        };
        Known {
            figure,
            value,
            most,
            unit,
            shown: shown(value),
            note: of(most.map(shown)),
        }
    };
    let positive = |most: Option<f64>| most.filter(|most| *most > 0.0);
    let share = |figure, share: f64, note: &str| Known {
        shown: percent(share as f32),
        note: note.to_owned(),
        ..measured(figure, " %", share, Some(FULL))
    };
    let usage = figures
        .usage
        .map(|usage| share(Figure::Usage, usage.round().into(), of_the_card));
    let temperature = figures.temperature.map(|heat| Known {
        note: match reading.details.hot_spot {
            Some(_) => tr!("graphics-middle-point").to_owned(),
            None => of_the_card.to_owned(),
        },
        ..measured(Figure::Temperature, " °C", heat.round().into(), Some(FULL))
    });
    let power = figures.power.map(|power| {
        let most = positive(figures.most_power.map(f64::from));
        measured(Figure::Power, " W", power.round().into(), most)
    });
    let fan = figures.fan.map(|fan| match fan {
        Fan::Turns { now, most } => measured(
            Figure::Fan,
            " rpm",
            now.into(),
            positive(most.map(f64::from)),
        ),
        Fan::Percent(speed) => share(Figure::Fan, speed.into(), tr!("graphics-of-its-most")),
    });
    let memory = figures.memory.map(|memory| {
        let most = positive(figures.most_memory.map(gigabytes));
        let known = measured(Figure::Memory, " GB", gigabytes(memory), most);
        match kind {
            Kind::Integrated => Known {
                note: tr!("graphics-of-the-computer").to_owned(),
                ..known
            },
            _ => known,
        }
    });
    let frequency = figures.frequency.map(|now| {
        let most = positive(figures.most_frequency.map(f64::from));
        measured(Figure::Frequency, " MHz", now.into(), most)
    });
    [usage, temperature, power, fan, memory, frequency]
        .into_iter()
        .flatten()
        .collect()
}

#[derive(PartialEq)]
pub struct FigureTile {
    pub known: Known,
    pub is_drawn: bool,
    pub chosen: State<Figure>,
}

impl Component for FigureTile {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let palette = Palette::current();
        let (mut chosen, is_drawn) = (self.chosen, self.is_drawn);
        let Known {
            figure,
            shown,
            note,
            ..
        } = self.known.clone();
        let radius = SETTINGS_GRAPHICS_FIGURE_RADIUS;
        let (width, ink) = match is_drawn {
            true => (FOCUS_RING.width, palette.accent),
            false => (HAIRLINE, palette.separator),
        };
        let border = Border::new()
            .width(width)
            .alignment(BorderAlignment::Inner)
            .fill(color(ink));
        let tile = interaction
            .attach(rect(), true)
            .width(Size::fill())
            .padding((SPACE_2, SPACE_3))
            .corner_radius(radius)
            .background_style(ShapeStyle::Role(Role::ContentBackground))
            .border(border)
            .a11y_role(AccessibilityRole::RadioButton)
            .a11y_alt(format!("{}, {shown}, {note}", figure.name()))
            .a11y_builder(move |node| node.set_toggled(is_drawn.into()))
            .on_press(move |_| chosen.set(figure))
            .child(secondary(figure.name()).font(CAPTION))
            .child(Text::new(shown).font(TITLE_3).line_limit(1))
            .child(secondary(note).font(CAPTION).line_limit(1));
        rect()
            .width(Size::flex(1.0))
            .child(interaction.focus_ring(tile, radius))
    }
}

#[cfg(test)]
mod tests {
    use services::gpu::{Details, Figures};

    use super::*;

    #[test]
    fn a_card_shows_only_the_figures_it_gives_each_against_its_own_most() {
        let reading = Reading {
            figures: Figures {
                usage: Some(22.4),
                memory: Some(1 << 30),
                frequency: Some(900),
                most_frequency: Some(0),
                ..Figures::default()
            },
            details: Details::default(),
            ..Reading::default()
        };
        let known = known(Kind::Integrated, &reading);
        let shown: Vec<_> = known
            .iter()
            .map(|known| (known.figure, &*known.shown, known.most))
            .collect();
        assert_eq!(
            shown[1..],
            [
                (Figure::Memory, "1.0 GB", None),
                (Figure::Frequency, "900 MHz", None)
            ]
        );
        assert_eq!((shown[0].0, shown[0].2), (Figure::Usage, Some(FULL)));
    }
}
