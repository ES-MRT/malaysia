use bk::prelude::*;
use config::{
    Behind, BlackHole, HoleStands, SEA, Sea, SeaSky, SeaWaves, SeaWeather, StoredValue, Wallpaper,
};
use ctdesign::SETTINGS;
use shaders::{Scene, gravity};
use torin::prelude::Content;

use crate::black_hole::use_hole_rows;
use crate::controls::{done, embedded, saved, time_label, use_synced};
use crate::localize::tr;
use crate::scene::{ScenePreview, presets, use_preset};
use crate::wallpaper::{Tile, edited_desktop};

const SKIES: [(SeaSky, &str); 5] = [
    (SeaSky::Wallpaper, "wallpaper"),
    (SeaSky::Natural, "natural"),
    (SeaSky::Stars, "stars"),
    (SeaSky::Black, "black"),
    (SeaSky::Vortex, "vortex"),
];
const WEATHERS: [(SeaWeather, &str); 4] = [
    (SeaWeather::Clear, "clear"),
    (SeaWeather::Clouds, "clouds"),
    (SeaWeather::Rain, "rain"),
    (SeaWeather::Storm, "storm"),
];
const WAVES: [(SeaWaves, &str); 3] = [
    (SeaWaves::Calm, "calm"),
    (SeaWaves::Giant, "giant"),
    (SeaWaves::Tsunami, "tsunami"),
];
const STANDS: [(HoleStands, &str); 3] = [
    (HoleStands::Placed, "placed"),
    (HoleStands::Sun, "sun"),
    (HoleStands::Moon, "moon"),
];
const LAST_MINUTE: f32 = 24.0 * 60.0 - 1.0;
const SHEET_HEIGHT: f32 = 580.0;

pub fn store(key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(
        "the sea",
        Wallpaper::store_shader_option(edited_desktop(), SEA, key, value),
    )
}

fn use_choice<T: PartialEq + 'static, const CHOICES: usize>(
    key: &'static str,
    choices: &'static [(T, &'static str); CHOICES],
    chosen: &T,
) -> State<usize> {
    let index = choices.iter().position(|(choice, _)| choice == chosen);
    use_synced(index.unwrap_or_default(), move |index: usize| {
        store(key, choices[index].1)
    })
}

fn switch(title: &'static str, on: State<bool>) -> Row {
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

fn popup(title: &'static str, chosen: State<usize>, items: &[&'static str]) -> Row {
    let button = PopUpButton::new(title, chosen);
    Row::new(title).control(items.iter().copied().fold(button, PopUpButton::item))
}

#[derive(PartialEq)]
pub struct SeaSheet {
    pub options: Sea,
    pub hole: BlackHole,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl Component for SeaSheet {
    fn render(&self) -> impl IntoElement {
        let hole_shown = use_state(|| false);
        let hint = match self.options.hole_moves() {
            true => tr!("sea-drag-both"),
            false => tr!("sea-drag"),
        };
        let on_hole = *hole_shown.read() && self.options.black_hole;
        let page = match on_hole {
            true => HolePage {
                options: self.hole.clone(),
                sky: self.options.sky,
                shown: hole_shown,
            }
            .into_element(),
            false => SeaPage {
                options: self.options.clone(),
                hole: self.hole.clone(),
                hole_shown,
            }
            .into_element(),
        };
        VStack::new()
            .height(Size::px(SHEET_HEIGHT))
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(ScenePreview {
                        scene: Scene::Sea(self.options.clone(), self.hole.clone()),
                        hint,
                        ground: self.ground.clone(),
                        dark: self.dark,
                    }),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().key(on_hole).expanded().child(page)),
            )
            .child(rect().padding(SPACE_2).child(done(self.presented)))
    }
}

#[derive(PartialEq)]
struct SeaPage {
    options: Sea,
    hole: BlackHole,
    hole_shown: State<bool>,
}

impl Component for SeaPage {
    fn render(&self) -> impl IntoElement {
        let options = &self.options;
        let mut hole_shown = self.hole_shown;
        let shown_sky = match options.sky == SeaSky::Vortex && !options.black_hole {
            true => SeaSky::Stars,
            false => options.sky,
        };
        let sky = use_choice("sky", &SKIES, &shown_sky);
        let fixed = use_synced(usize::from(options.hour_fixed), |index: usize| {
            store("hour-fixed", index == 1)
        });
        let minute = use_synced((options.hour * 60.0).min(LAST_MINUTE), |minute: f32| {
            store("hour", f64::from(minute / 60.0))
        });
        let weather = use_choice("weather", &WEATHERS, &options.weather);
        let water = use_preset(options.water, |water| store("water", water));
        let clarity = use_synced(options.clarity, |clarity: f32| {
            store("clarity", f64::from(clarity))
        });
        let waves = use_choice("waves", &WAVES, &options.waves);
        let height = use_synced(options.height, |height: f32| {
            store("height", f64::from(height))
        });
        let black_hole = use_synced(options.black_hole, |on: bool| store("black-hole", on));
        let stands = use_choice("hole-stands", &STANDS, &options.hole_stands);
        let gravity_on = use_synced(options.gravity, |on: bool| store("gravity", on));
        let waters = [
            ([0x4f, 0xd3, 0xd6], tr!("water-lagoon")),
            ([0x1f, 0x5f, 0xc4], tr!("water-ocean")),
            ([0x2f, 0xae, 0x84], tr!("water-emerald")),
            ([0x16, 0x36, 0x5f], tr!("water-deep")),
        ];
        let natural = options.sky == SeaSky::Natural;
        let pulled = options.black_hole && options.gravity;

        let skies = [
            tr!("behind-wallpaper"),
            tr!("sky-natural"),
            tr!("behind-stars"),
            tr!("behind-black"),
            tr!("behind-vortex"),
        ];
        let offered = if options.black_hole { 5 } else { 4 };
        let mut above =
            Section::titled(tr!("sea-sky")).row(popup(tr!("sea-over"), sky, &skies[..offered]));
        if natural {
            above = above.row(popup(
                tr!("sea-hour"),
                fixed,
                &[tr!("hour-clock"), tr!("hour-fixed")],
            ));
            if options.hour_fixed {
                let label = time_label(*minute.read() as u16);
                above =
                    above
                        .row(Row::new(label).control(
                            Slider::new(tr!("sea-hour"), minute).range(0.0..=LAST_MINUTE),
                        ));
            }
            above = above.row(popup(
                tr!("sea-weather"),
                weather,
                &[
                    tr!("weather-clear"),
                    tr!("weather-clouds"),
                    tr!("weather-rain"),
                    tr!("weather-storm"),
                ],
            ));
        }
        if options.sky != SeaSky::Wallpaper {
            above = above.footer(tr!("sea-covers"));
        }

        let mut surface = Section::titled(tr!("sea-surface"))
            .row(Row::new(tr!("sea-water")).control(presets(tr!("sea-water"), waters, water)))
            .row(Row::new(tr!("sea-clarity")).control(Slider::new(tr!("sea-clarity"), clarity)))
            .row(match pulled {
                true => Row::value(tr!("sea-waves"), tr!("waves-hole")),
                false => popup(
                    tr!("sea-waves"),
                    waves,
                    &[tr!("waves-calm"), tr!("waves-giant"), tr!("waves-tsunami")],
                ),
            });
        if options.waves != SeaWaves::Calm && !pulled {
            surface = surface
                .row(Row::new(tr!("sea-height")).control(Slider::new(tr!("sea-height"), height)));
        }

        let mut hole = Section::titled(tr!("shader-black-hole"))
            .row(switch(tr!("sea-black-hole"), black_hole));
        if options.black_hole {
            if natural {
                hole = hole.row(popup(
                    tr!("hole-stands"),
                    stands,
                    &[tr!("hole-placed"), tr!("hole-sun"), tr!("hole-moon")],
                ));
            }
            hole = hole.row(switch(tr!("sea-gravity"), gravity_on)).row(
                Row::new(tr!("hole-look")).control(
                    Button::new(tr!("hole-options")).on_press(move |_| hole_shown.set(true)),
                ),
            );
        }
        if pulled {
            let pull = gravity(self.hole.size);
            hole = hole.footer(tr!(
                "gravity-tells",
                tide = (pull.tide.round() as i64),
                slower = (pull.slower.round() as i64)
            ));
        }
        embedded(Form::new().section(above).section(surface).section(hole))
    }
}

#[derive(PartialEq)]
struct HolePage {
    options: BlackHole,
    sky: SeaSky,
    shown: State<bool>,
}

impl Component for HolePage {
    fn render(&self) -> impl IntoElement {
        let mut shown = self.shown;
        let behind = match self.sky {
            SeaSky::Wallpaper | SeaSky::Natural => Behind::Wallpaper,
            SeaSky::Stars => Behind::Stars,
            SeaSky::Black => Behind::Black,
            SeaSky::Vortex => Behind::Vortex,
        };
        let back = HStack::new()
            .spacing(SPACE_1)
            .cross_align(Alignment::Center)
            .child(
                IconButton::new(Symbol::ChevronLeft, tr!("shader-sea"))
                    .on_press(move |_| shown.set(false)),
            )
            .child(Text::new(tr!("shader-black-hole")).font(HEADLINE));
        let rows = use_hole_rows(&self.options, behind);
        embedded(
            Form::new().section(
                rows.into_iter()
                    .fold(Section::new().header(back), Section::row)
                    .footer(tr!("hole-shared")),
            ),
        )
    }
}
