use bk::prelude::*;
use config::{BLACK_HOLE, Behind, BlackHole, StoredValue, Wallpaper};
use ctdesign::SETTINGS;
use shaders::Scene;

use crate::controls::{done_sheet, saved, use_synced};
use crate::localize::tr;
use crate::scene::{ScenePreview, presets, use_preset};
use crate::wallpaper::{Tile, edited_desktop};

const BEHINDS: [(Behind, &str); 4] = [
    (Behind::Wallpaper, "wallpaper"),
    (Behind::Stars, "stars"),
    (Behind::Vortex, "vortex"),
    (Behind::Black, "black"),
];
const SHEET_HEIGHT: f32 = 555.0;

pub fn store(key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(
        "the black hole",
        Wallpaper::store_shader_option(edited_desktop(), BLACK_HOLE, key, value),
    )
}

#[derive(PartialEq)]
pub struct BlackHoleSheet {
    pub options: BlackHole,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl Component for BlackHoleSheet {
    fn render(&self) -> impl IntoElement {
        let behind = use_synced(
            BEHINDS
                .iter()
                .position(|(behind, _)| *behind == self.options.behind)
                .unwrap_or_default(),
            |index: usize| store("behind", BEHINDS[index].1),
        );
        let light = use_preset(self.options.light, |light| store("light", light));
        let part = |key: &'static str, value: f32| {
            use_synced(value, move |value: f32| store(key, f64::from(value)))
        };
        let size = part("size", self.options.size);
        let bend = part("bend", self.options.bend);
        let tilt = part("tilt", self.options.tilt);
        let disc = part("disc", self.options.disc);
        let brightness = part("brightness", self.options.brightness);
        let beamed = use_synced(self.options.beamed, |on: bool| store("beamed", on));
        let bends = matches!(self.options.behind, Behind::Wallpaper | Behind::Stars);
        let slider = |title: &'static str, value, enabled: bool| {
            Row::new(title).control(Slider::new(title, value).disabled(!enabled))
        };
        let lights = [
            ([0xff, 0xcc, 0x99], tr!("light-gargantua")),
            ([0xff, 0x73, 0x2e], tr!("light-ember")),
            ([0x5c, 0xad, 0xff], tr!("light-ice")),
            ([0xad, 0x66, 0xff], tr!("light-violet")),
            ([0x4d, 0xff, 0xa8], tr!("light-aurora")),
        ];
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(ScenePreview {
                        scene: Scene::BlackHole(self.options.clone()),
                        hint: tr!("black-hole-drag"),
                        ground: self.ground.clone(),
                        dark: self.dark,
                    }),
            )
            .row(
                Row::new(tr!("black-hole-behind")).control(
                    PopUpButton::new(tr!("black-hole-behind"), behind)
                        .item(tr!("behind-wallpaper"))
                        .item(tr!("behind-stars"))
                        .item(tr!("behind-vortex"))
                        .item(tr!("behind-black")),
                ),
            )
            .row(Row::new(tr!("black-hole-light")).control(presets(
                tr!("black-hole-light"),
                lights,
                light,
            )))
            .row(slider(tr!("black-hole-size"), size, true))
            .row(slider(tr!("black-hole-bend"), bend, bends))
            .row(slider(tr!("black-hole-tilt"), tilt, true))
            .row(slider(tr!("black-hole-disc"), disc, true))
            .row(slider(tr!("black-hole-brightness"), brightness, true))
            .row(
                Row::new(tr!("black-hole-beamed"))
                    .control(Switch::new(tr!("black-hole-beamed"), beamed).size(ControlSize::Mini)),
            );
        rect()
            .height(Size::px(SHEET_HEIGHT))
            .child(done_sheet(Form::new().section(section), self.presented))
    }
}
