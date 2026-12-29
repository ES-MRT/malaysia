use std::time::Duration;

use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use config::GameMode;
use design::SETTINGS_GRAPHICS_DRAWING;
use people::spinner;
use services::bus::run_while_shown;
use services::gpu::games::for_games;
use services::gpu::libraries::{self, Libraries, Support};
use services::gpu::{self, Brand, Card, Kind};
use services::poll::use_polled_while_drawn;
use torin::prelude::Gaps;

use crate::controls::{TEAL, embedded, pane_form, secondary, trailing, unavailable};
use crate::graphics_cards::{ManyCards, WhichCard, card_list, use_game_card};
use crate::graphics_driver::Driver;
use crate::graphics_live::Live;
use crate::localize::tr;
use crate::storage::dot;

pub const DRIVER: &str = "graphics-driver";
const CARD: &str = "graphics-card";
const INLINE: usize = 2;
const LOOK_AGAIN: Duration = Duration::from_secs(2);
const GLYPH: Symbol = Symbol::GraphicsCard;

macro_rules! drawings {
    ($maker:literal) => {
        [
            include_bytes!(concat!("cards/", $maker, "-chip.svg")),
            include_bytes!(concat!("cards/", $maker, "-card.svg")),
            include_bytes!(concat!("cards/", $maker, "-box.svg")),
        ]
    };
}
const AMD: [&[u8]; 3] = drawings!("amd");
const INTEL: [&[u8]; 3] = drawings!("intel");
const NVIDIA: [&[u8]; 3] = drawings!("nvidia");
const OTHER: [&[u8]; 3] = drawings!("other");
const VIRTUAL: &[u8] = include_bytes!("cards/virtual.svg");
const DRAWN_HEIGHT: f32 = 564.0;

pub fn pane() -> Pane {
    let shared = Shared {
        cards: use_state(|| None),
        chosen: use_state(|| None),
        libraries: use_state(|| None),
    };
    Pane::new(
        "graphics",
        tr!("graphics"),
        GLYPH,
        TEAL,
        pane_form(Overview(shared)),
    )
    .topic(tr!("graphics-which-card"))
    .topic(tr!("graphics-usage"))
    .topic(tr!("graphics-mode"))
    .topic(tr!("graphics-cache"))
    .topic(tr!("logs-keep"))
    .topic(tr!("graphics-export"))
    .page(Pane::new(
        CARD,
        tr!("graphics-unknown"),
        GLYPH,
        TEAL,
        pane_form(OneCard(shared)),
    ))
    .page(
        Pane::new(
            DRIVER,
            tr!("graphics-driver"),
            GLYPH,
            TEAL,
            pane_form(Driver(shared)),
        )
        .topic(tr!("graphics-libraries")),
    )
}

#[derive(Clone, Copy, PartialEq)]
pub struct Shared {
    cards: State<Option<Vec<Card>>>,
    chosen: State<Option<String>>,
    libraries: State<Option<(String, Libraries)>>,
}

impl Shared {
    pub fn use_cards(mut self) -> Option<Vec<Card>> {
        let polled = use_polled_while_drawn(LOOK_AGAIN, gpu::follow());
        let found = use_memo(move || polled.read().clone());
        use_side_effect(move || {
            let Some(cards) = found.read().clone() else {
                return;
            };
            let shown = shown_of(&cards, self.chosen.peek().as_deref());
            self.cards.set(Some(cards));
            if let Some(card) = shown {
                self.look_at(card);
            }
        });
        self.cards.read().clone()
    }

    fn choose(mut self, card: Card) {
        self.chosen.set(Some(card.id.clone()));
        self.look_at(card);
    }

    fn look_at(mut self, card: Card) {
        run_while_shown(
            move || (card.id.clone(), libraries::read(&card)),
            move |read| self.libraries.set(Some(read)),
        );
    }

    pub fn chosen(self, cards: &[Card]) -> Option<Card> {
        shown_of(cards, self.chosen.read().as_deref())
    }

    fn has_lost(self, shown: &Card) -> bool {
        let chosen = self.chosen.read();
        chosen.as_ref().is_some_and(|chosen| *chosen != shown.id)
    }

    pub fn libraries(self, card: &Card) -> Option<Libraries> {
        let libraries = self.libraries.read();
        let (id, libraries) = libraries.as_ref()?;
        (*id == card.id).then(|| libraries.clone())
    }
}

fn shown_of(cards: &[Card], chosen: Option<&str>) -> Option<Card> {
    let chosen = cards.iter().find(|card| Some(card.id.as_str()) == chosen);
    chosen.or(cards.first()).cloned()
}

pub fn name(card: &Card, libraries: Option<&Libraries>) -> String {
    if card.kind == Kind::Virtual {
        return tr!("graphics-virtual").to_owned();
    }
    let name = libraries
        .and_then(|libraries| libraries.renderer.clone())
        .or(card.name.clone())
        .unwrap_or_else(|| match card.brand.name() {
            Some(brand) => tr!("graphics-of-brand", brand = brand),
            None => tr!("graphics-unknown").to_owned(),
        });
    card.numbered(name)
}

fn drawn(brand: Brand, kind: Kind) -> &'static [u8] {
    let own = match brand {
        Brand::Amd => AMD,
        Brand::Intel => INTEL,
        Brand::Nvidia => NVIDIA,
        Brand::Other => OTHER,
    };
    match kind {
        Kind::Integrated => own[0],
        Kind::Discrete => own[1],
        Kind::External => own[2],
        Kind::Virtual => VIRTUAL,
    }
}

fn drawn_width(kind: Kind) -> f32 {
    match kind {
        Kind::Integrated => 500.0,
        Kind::Discrete => 752.0,
        Kind::External => 654.0,
        Kind::Virtual => 680.0,
    }
}

pub fn drawing(card: &Card, [width, height]: [f32; 2]) -> Image {
    Image::data(drawn(card.brand, card.kind)).frame(width, height)
}

fn fitted(kind: Kind, [width, height]: [f32; 2]) -> [f32; 2] {
    [width.min(drawn_width(kind) * height / DRAWN_HEIGHT), height]
}

pub fn kind(card: &Card) -> &'static str {
    match card.kind {
        Kind::Integrated => tr!("graphics-integrated"),
        Kind::Discrete => tr!("graphics-discrete"),
        Kind::External => tr!("graphics-external"),
        Kind::Virtual => tr!("graphics-virtual-machine"),
    }
}

pub fn heading(
    card: &Card,
    name: String,
    note: String,
    status: Option<(SystemColor, &'static str)>,
) -> HStack {
    HStack::new()
        .width(Size::fill())
        .spacing(SPACE_4)
        .padding(Gaps::new(0.0, SPACE_2, 0.0, 0.0))
        .cross_align(Alignment::Center)
        .child(drawing(card, fitted(card.kind, SETTINGS_GRAPHICS_DRAWING)))
        .child(
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Start)
                .spacing(SPACE_1)
                .child(Text::new(name).font(HEADLINE))
                .child(secondary(note)),
        )
        .maybe_child(status.map(|(tint, status)| {
            trailing(vec![
                dot(tint).into_element(),
                secondary(status).into_element(),
            ])
        }))
}

fn driver_row(card: &Card, libraries: Option<&Libraries>) -> Row {
    let row = Row::page(tr!("graphics-driver"), DRIVER);
    let Some(libraries) = libraries else {
        return row.detail(card.driver.clone());
    };
    let version = libraries
        .version
        .as_ref()
        .filter(|version| version.starts_with(|first: char| first.is_ascii_digit()));
    let mut parts = vec![match version {
        Some(version) => format!("{} {version}", card.driver),
        None => card.driver.clone(),
    }];
    for (library, support) in [("Vulkan", &libraries.vulkan), ("OpenGL", &libraries.opengl)] {
        if let Support::Found(version) | Support::InSoftware(version) = support {
            let version: Vec<&str> = version.split('.').take(2).collect();
            parts.push(format!("{library} {}", version.join(".")));
        }
    }
    row.detail(parts.join(", "))
        .with_value(match (libraries.is_broken(), libraries.missing()) {
            (true, _) => tr!("graphics-library-needed").to_owned(),
            (false, 0) => tr!("graphics-all-installed").to_owned(),
            (false, missing) => tr!("graphics-optional-missing", count = missing),
        })
}

#[derive(PartialEq)]
struct Overview(Shared);

impl Component for Overview {
    fn render(&self) -> impl IntoElement {
        let shared = self.0;
        let link = PageLink::current();
        let games = use_game_card();
        let Some(cards) = shared.use_cards() else {
            return looking().into_element();
        };
        let Some(card) = shared.chosen(&cards) else {
            return unavailable(tr!("graphics-none")).into_element();
        };
        if cards.len() > INLINE {
            let ids: Vec<&str> = cards.iter().map(|card| card.id.as_str()).collect();
            let many = rect().key(ids.join(" ")).width(Size::fill());
            return many
                .child(ManyCards {
                    shared,
                    cards,
                    open: Callback::new(move |card: Card| {
                        shared.choose(card);
                        if let Some(link) = link {
                            link.open(CARD);
                        }
                    }),
                })
                .into_element();
        }
        let live = live(shared, &cards, &card, &games.read());
        if cards.len() == 1 {
            return live;
        }
        let open = Callback::new(move |card| shared.choose(card));
        let list = card_list(shared, &cards, &[], &games.read(), open);
        VStack::new()
            .width(Size::fill())
            .spacing(FormStyle::tengen().section_spacing)
            .child(embedded(Form::new().section(list)))
            .child(WhichCard { shared, cards })
            .child(live)
            .into_element()
    }
}

#[derive(PartialEq)]
struct OneCard(Shared);

impl Component for OneCard {
    fn render(&self) -> impl IntoElement {
        let shared = self.0;
        let games = use_game_card();
        let Some(cards) = shared.use_cards() else {
            return looking().into_element();
        };
        match shared.chosen(&cards) {
            Some(card) if !shared.has_lost(&card) => live(shared, &cards, &card, &games.read()),
            _ => unavailable(tr!("graphics-gone")).into_element(),
        }
    }
}

fn looking() -> Form {
    let title = tr!("graphics-searching");
    embedded(Form::new().section(Section::new().row(Row::new(title).control(spinner(title)))))
}

fn live(shared: Shared, cards: &[Card], card: &Card, games: &GameMode) -> Element {
    let libraries = shared.libraries(card);
    let runs_games = for_games(cards, &games.graphics_card) == Some(card);
    rect()
        .key(card.id.clone())
        .width(Size::fill())
        .child(Live {
            name: name(card, libraries.as_ref()),
            driver: driver_row(card, libraries.as_ref()),
            in_software: matches!(
                libraries.as_ref().map(|libraries| &libraries.opengl),
                Some(Support::InSoftware(_))
            ),
            among_others: (cards.len() > 1).then_some(runs_games),
            card: card.clone(),
        })
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_drawing_is_as_wide_as_its_heading_takes_it_to_be() {
        let kinds = [
            Kind::Integrated,
            Kind::Discrete,
            Kind::External,
            Kind::Virtual,
        ];
        for brand in [Brand::Amd, Brand::Intel, Brand::Nvidia, Brand::Other] {
            for kind in kinds {
                let drawing = std::str::from_utf8(drawn(brand, kind)).unwrap();
                let (_, canvas) = drawing.split_once("viewBox=\"").unwrap();
                let canvas: Vec<f32> = canvas
                    .split('"')
                    .next()
                    .unwrap()
                    .split(' ')
                    .map(|number| number.parse().unwrap())
                    .collect();
                assert_eq!(canvas[2..], [drawn_width(kind), DRAWN_HEIGHT]);
            }
        }
    }

    #[test]
    fn a_heading_takes_its_drawing_without_empty_sides() {
        assert_eq!(fitted(Kind::Integrated, [400.0, 282.0]), [250.0, 282.0]);
        assert_eq!(fitted(Kind::Discrete, [300.0, 282.0]), [300.0, 282.0]);
    }
}
