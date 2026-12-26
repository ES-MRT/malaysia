use bk::prelude::*;
use config::{SEA, Sea, StoredValue, Wallpaper};
use ctdesign::SETTINGS;
use shaders::Scene;

use crate::controls::{done_sheet, saved, use_synced};
use crate::localize::tr;
use crate::scene::{ScenePreview, presets, use_preset};
use crate::wallpaper::{Tile, edited_desktop};

const SHEET_HEIGHT: f32 = 345.0;

pub fn store(key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(
        "the sea",
        Wallpaper::store_shader_option(edited_desktop(), SEA, key, value),
    )
}

#[derive(PartialEq)]
pub struct SeaSheet {
    pub options: Sea,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl Component for SeaSheet {
    fn render(&self) -> impl IntoElement {
        let water = use_preset(self.options.water, |water| store("water", water));
        let clarity = use_synced(self.options.clarity, |clarity: f32| {
            store("clarity", f64::from(clarity))
        });
        let waters = [
            ([0x4f, 0xd3, 0xd6], tr!("water-lagoon")),
            ([0x1f, 0x5f, 0xc4], tr!("water-ocean")),
            ([0x2f, 0xae, 0x84], tr!("water-emerald")),
            ([0x16, 0x36, 0x5f], tr!("water-deep")),
        ];
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(ScenePreview {
                        scene: Scene::Sea(self.options.clone()),
                        hint: tr!("sea-drag"),
                        ground: self.ground.clone(),
                        dark: self.dark,
                    }),
            )
            .row(Row::new(tr!("sea-water")).control(presets(tr!("sea-water"), waters, water)))
            .row(Row::new(tr!("sea-clarity")).control(Slider::new(tr!("sea-clarity"), clarity)));
        rect()
            .height(Size::px(SHEET_HEIGHT))
            .child(done_sheet(Form::new().section(section), self.presented))
    }
}
