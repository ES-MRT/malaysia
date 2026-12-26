use bk::patterns::settings::Pane;
use bk::prelude::*;
use design::{SETTINGS_GRAPHICS_DRAWING, SETTINGS_GRAPHICS_LIST_DRAWING};
use services::bus::run_while_shown;
use services::gpu::libraries::{self, Libraries, Support};
use services::gpu::{self, Brand, Card, Kind};

use crate::controls::{CYAN, embedded, pane_form, secondary, spinner, trailing, unavailable};
use crate::graphics_driver::Driver;
use crate::graphics_live::Live;
use crate::localize::tr;
use crate::storage::dot;

pub const DRIVER: &str = "graphics-driver";
const GLYPH: Symbol = Symbol::SquareStack3dUpFill;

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

pub fn pane() -> Pane {
    let shared = Shared {
        cards: use_state(|| None),
        chosen: use_state(|| 0),
        libraries: use_state(|| None),
    };
    Pane::new(
        "graphics",
        tr!("graphics"),
        GLYPH,
        CYAN,
        pane_form(Overview(shared)),
    )
    .topic(tr!("graphics-usage"))
    .topic(tr!("graphics-power-limit"))
    .topic(tr!("graphics-export"))
    .page(
        Pane::new(
            DRIVER,
            tr!("graphics-driver"),
            GLYPH,
            CYAN,
            pane_form(Driver(shared)),
        )
        .topic(tr!("graphics-libraries")),
    )
}

#[derive(Clone, Copy, PartialEq)]
pub struct Shared {
    cards: State<Option<Vec<Card>>>,
    chosen: State<usize>,
    libraries: State<Option<(String, Libraries)>>,
}

impl Shared {
    pub fn use_cards(mut self) -> Option<Vec<Card>> {
        use_hook(move || {
            run_while_shown(gpu::cards, move |cards| {
                let chosen = *self.chosen.peek();
                self.cards.set(Some(cards));
                self.choose(chosen);
            });
        });
        self.cards.read().clone()
    }

    fn choose(mut self, index: usize) {
        let card = self
            .cards
            .peek()
            .as_ref()
            .and_then(|cards| cards.get(index).cloned());
        self.chosen.set(index);
        if let Some(card) = card {
            run_while_shown(
                move || (card.id.clone(), libraries::read(&card)),
                move |read| self.libraries.set(Some(read)),
            );
        }
    }

    pub fn chosen(self, cards: &[Card]) -> Option<Card> {
        cards.get(*self.chosen.read()).or(cards.first()).cloned()
    }

    pub fn libraries(self, card: &Card) -> Option<Libraries> {
        let libraries = self.libraries.read();
        let (id, libraries) = libraries.as_ref()?;
        (*id == card.id).then(|| libraries.clone())
    }
}

pub fn name(card: &Card, libraries: Option<&Libraries>) -> String {
    if card.kind == Kind::Virtual {
        return tr!("graphics-virtual").to_owned();
    }
    libraries
        .and_then(|libraries| libraries.renderer.clone())
        .or(card.name.clone())
        .unwrap_or_else(|| match card.brand.name() {
            Some(brand) => tr!("graphics-of-brand", brand = brand),
            None => tr!("graphics-unknown").to_owned(),
        })
}

pub fn drawing(card: &Card, [width, height]: [f32; 2]) -> Image {
    let own = match card.brand {
        Brand::Amd => AMD,
        Brand::Intel => INTEL,
        Brand::Nvidia => NVIDIA,
        Brand::Other => OTHER,
    };
    let drawing = match card.kind {
        Kind::Integrated => own[0],
        Kind::Discrete => own[1],
        Kind::External => own[2],
        Kind::Virtual => VIRTUAL,
    };
    Image::data(drawing).frame(width, height)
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
        .cross_align(Alignment::Center)
        .child(drawing(card, SETTINGS_GRAPHICS_DRAWING))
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
        .badge(match (libraries.is_broken(), libraries.missing()) {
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
        let Some(cards) = shared.use_cards() else {
            let row = Row::new(tr!("graphics-searching"));
            return embedded(
                Form::new()
                    .section(Section::new().row(row.control(spinner(tr!("graphics-searching"))))),
            )
            .into_element();
        };
        let Some(card) = shared.chosen(&cards) else {
            return unavailable(tr!("graphics-none")).into_element();
        };
        let libraries = shared.libraries(&card);
        let list = (cards.len() > 1)
            .then(|| embedded(Form::new().section(card_list(shared, &cards, &card))));
        VStack::new()
            .width(Size::fill())
            .spacing(FormStyle::tengen().section_spacing)
            .maybe_child(list)
            .child(rect().key(card.id.clone()).width(Size::fill()).child(Live {
                name: name(&card, libraries.as_ref()),
                driver: driver_row(&card, libraries.as_ref()),
                in_software: matches!(
                    libraries.as_ref().map(|libraries| &libraries.opengl),
                    Some(Support::InSoftware(_))
                ),
                card,
            }))
            .into_element()
    }
}

fn card_list(shared: Shared, cards: &[Card], chosen: &Card) -> Section {
    let mut any_asleep = false;
    let section = cards
        .iter()
        .enumerate()
        .fold(Section::new(), |section, (index, card)| {
            let asleep = card.is_asleep();
            any_asleep |= asleep;
            let own = (card.id == chosen.id)
                .then(|| shared.libraries(card))
                .flatten();
            let detail = match card.draws_desktop {
                true => format!("{}. {}", kind(card), tr!("graphics-draws-desktop")),
                false => kind(card).to_owned(),
            };
            let status = match (asleep, card.draws_desktop) {
                (true, _) => tr!("graphics-at-rest"),
                (false, true) => tr!("graphics-in-use"),
                (false, false) => tr!("graphics-awake"),
            };
            section.row(
                Row::navigation(name(card, own.as_ref()), move |()| shared.choose(index))
                    .icon(drawing(card, SETTINGS_GRAPHICS_LIST_DRAWING))
                    .detail(detail)
                    .badge(status),
            )
        });
    section.footer(match any_asleep {
        true => tr!("graphics-list-asleep-note"),
        false => tr!("graphics-list-note"),
    })
}
