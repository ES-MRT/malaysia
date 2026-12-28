use bk::animation::use_reduced_motion;
use bk::prelude::*;
use config::{RAIN, Rain, RainWeather};
use ctdesign::LIST_GROUP;
use shaders::RainStage;

use crate::black_hole::{ABOVE_THE_PICTURE, ground_key, ground_still};
use crate::controls::{previewed_sheet, use_synced};
use crate::live::{Live, Stage};
use crate::localize::tr;
use crate::shaders::{
    DETAILS, Place, SHEET_HEIGHT, ground, over, places, store_option, use_choice,
};
use crate::spots::edits_lock;
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile};
use people::Still;

const WEATHERS: [(RainWeather, &str); 4] = [
    (RainWeather::Changing, "changing"),
    (RainWeather::Drizzle, "drizzle"),
    (RainWeather::Steady, "steady"),
    (RainWeather::Downpour, "downpour"),
];

#[derive(Clone, PartialEq)]
pub struct RainView {
    pub options: Rain,
    pub places: &'static [Place],
    pub moving: bool,
    pub size: (f32, f32),
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl Stage for RainView {
    type Drawing = RainStage;

    fn open(&self) -> Option<RainStage> {
        let Still {
            width,
            height,
            pixels,
        } = ground_still(self.ground.as_ref(), self.dark);
        let frames = self.places.iter().map(Place::frame).collect();
        let shown = (width, height);
        RainStage::new(&self.options, frames, self.pixels(), &pixels, shown)
    }

    fn follow(&self, stage: &mut RainStage) {
        stage.glass.options.clone_from(&self.options);
    }

    fn picture(stage: &mut RainStage, delta: f32) -> Option<Vec<u8>> {
        stage.picture(delta).ok()
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        self.size
    }

    fn key(&self) -> DiffKey {
        ground_key(self.ground.as_ref(), self.dark)
    }
}

#[derive(PartialEq)]
pub struct RainSheet {
    pub options: Rain,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl RainSheet {
    fn preview(&self) -> Rect {
        let weather = match self.options.weather {
            RainWeather::Changing => RainWeather::Steady,
            weather => weather,
        };
        ground(self.ground.as_ref(), self.dark, INK_SHEET_PREVIEW)
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .child(over(Live(RainView {
                options: Rain {
                    weather,
                    ..self.options.clone()
                },
                places: places(),
                moving: !*use_reduced_motion().read(),
                size: INK_SHEET_PREVIEW,
                ground: self.ground.clone(),
                dark: self.dark,
            })))
            .children(places().iter().map(|place| {
                let shape = place.shape().layer(ABOVE_THE_PICTURE);
                shape.into_element()
            }))
    }
}

impl Component for RainSheet {
    fn render(&self) -> impl IntoElement {
        let detail = use_choice(RAIN, "detail", &DETAILS, &self.options.detail);
        let weather = use_choice(RAIN, "weather", &WEATHERS, &self.options.weather);
        let slider = |title: &'static str, key: &'static str, value: f32| {
            let value = use_synced(value, move |value: f32| {
                store_option(RAIN, key, f64::from(value))
            });
            Row::new(title).control(Slider::new(title, value))
        };
        let switch = |title: &'static str, key: &'static str, on: bool, disabled: bool| {
            let on = use_synced(on, move |on: bool| store_option(RAIN, key, on));
            let switch = Switch::new(title, on).size(ControlSize::Mini);
            Row::new(title).control(switch.disabled(disabled))
        };
        let section = Section::new()
            .row(
                Row::new(tr!("snow-detail")).control(
                    PopUpButton::new(tr!("snow-detail"), detail)
                        .item(tr!("automatic"))
                        .item(tr!("snow-detail-low"))
                        .item(tr!("snow-detail-medium"))
                        .item(tr!("snow-detail-high")),
                ),
            )
            .row(
                Row::new(tr!("snow-weather")).control(
                    PopUpButton::new(tr!("snow-weather"), weather)
                        .item(tr!("snow-changing"))
                        .item(tr!("rain-drizzle"))
                        .item(tr!("rain-steady"))
                        .item(tr!("rain-downpour")),
                ),
            )
            .row(slider(tr!("rain-amount"), "amount", self.options.amount))
            .row(slider(tr!("rain-size"), "size", self.options.size))
            .row(slider(tr!("rain-fog"), "fog", self.options.fog))
            .row(slider(tr!("rain-fall"), "fall", self.options.fall))
            .row(slider(tr!("snow-wind"), "wind", self.options.wind))
            .row(slider(tr!("rain-drying"), "drying", self.options.drying));
        let around_windows = [
            switch(tr!("rain-settles"), "settles", self.options.settles, false),
            switch(
                tr!("rain-runs-down-sides"),
                "runs-down-sides",
                self.options.runs_down_sides,
                !self.options.settles,
            ),
            switch(
                tr!("rain-over-windows"),
                "over-windows",
                self.options.over_windows,
                false,
            ),
        ];
        let section = around_windows
            .into_iter()
            .filter(|_| !edits_lock())
            .fold(section, Section::row)
            .row(switch(
                tr!("rain-follows-pointer"),
                "follows-pointer",
                self.options.follows_pointer,
                false,
            ));
        let form = Form::new().section(section);
        previewed_sheet(SHEET_HEIGHT, self.preview(), form, self.presented)
    }
}
