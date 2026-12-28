use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::prelude::*;
use config::{ShaderOptions, StoredValue, Wallpaper, WallpaperShader};
use ctdesign::{LIST_GROUP, Rgba};
use people::Still;
use shaders::{Control, CustomStage, ShaderOption, read_options, shown_options};

use crate::black_hole::{ABOVE_THE_PICTURE, ground_still};
use crate::controls::{previewed_sheet, saved, use_synced};
use crate::live::{Live, Stage};
use crate::localize::LOADER;
use crate::shaders::{Place, SHEET_HEIGHT, ground, over, places};
use crate::spots::edit;
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile};

pub fn titled_options(shader: &WallpaperShader) -> Vec<ShaderOption> {
    let options = read_options(shader);
    match shader {
        WallpaperShader::Sun => options.into_iter().map(in_the_language).collect(),
        _ => options,
    }
}

fn sun_text(words: &str) -> String {
    format!("sun-{}", words.to_lowercase().replace([' ', '_'], "-"))
}

fn sun_group(option: &ShaderOption) -> String {
    sun_text(&format!("group {}", option.group))
}

fn in_the_language(mut option: ShaderOption) -> ShaderOption {
    let title = sun_text(&option.name);
    option.group = LOADER.get(&sun_group(&option));
    option.title = LOADER.get(&title);
    if let Control::Choice(items) = &mut option.control {
        for (index, item) in items.iter_mut().enumerate() {
            *item = LOADER.get(&format!("{title}-{index}"));
        }
    }
    option
}

#[derive(Clone, PartialEq)]
pub struct WrittenView {
    pub shader: WallpaperShader,
    pub options: ShaderOptions,
    pub places: &'static [Place],
    pub moving: bool,
    pub size: (f32, f32),
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl Stage for WrittenView {
    type Drawing = CustomStage;

    fn open(&self) -> Option<CustomStage> {
        let Still {
            width,
            height,
            pixels,
        } = ground_still(self.ground.as_ref(), self.dark);
        let frames = self.places.iter().map(Place::frame).collect();
        let shown = (width, height);
        CustomStage::new(
            &self.shader,
            &self.options,
            frames,
            self.pixels(),
            &pixels,
            shown,
        )
    }

    fn follow(&self, stage: &mut CustomStage) {
        stage.choose(&self.options);
    }

    fn picture(stage: &mut CustomStage, delta: f32) -> Option<Vec<u8>> {
        stage.picture(delta).ok()
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        self.size
    }

    fn key(&self) -> DiffKey {
        let ground = self.ground.as_ref();
        let still = ground.and_then(|tile| tile.still(self.dark));
        DiffKey::from(&(still, ground.map(Tile::flat), &self.shader))
    }
}

#[derive(PartialEq)]
pub struct WrittenSheet {
    pub shader: WallpaperShader,
    pub options: Vec<ShaderOption>,
    pub stored: ShaderOptions,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl WrittenSheet {
    fn preview(&self) -> Rect {
        ground(self.ground.as_ref(), self.dark, INK_SHEET_PREVIEW)
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .child(over(Live(WrittenView {
                shader: self.shader.clone(),
                options: self.stored.clone(),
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

impl Component for WrittenSheet {
    fn render(&self) -> impl IntoElement {
        let shown = shown_options(&self.options, &self.stored);
        let form =
            shown
                .chunk_by(|one, next| one.group == next.group)
                .fold(Form::new(), |form, group| {
                    let section = match group[0].group.as_str() {
                        "" => Section::new(),
                        title => Section::titled(title.to_owned()),
                    };
                    form.section(group.iter().fold(section, |section, option| {
                        let control = OptionControl {
                            shader: self.shader.clone(),
                            value: option.value(&self.stored),
                            option: (*option).clone(),
                        };
                        section.row(Row::new(option.title.clone()).control(control))
                    }))
                });
        previewed_sheet(SHEET_HEIGHT, self.preview(), form, self.presented)
    }
}

#[derive(PartialEq)]
struct OptionControl {
    shader: WallpaperShader,
    option: ShaderOption,
    value: [f32; 3],
}

impl OptionControl {
    fn storing<T: 'static>(
        &self,
        value: impl Fn(T) -> StoredValue + 'static,
    ) -> impl Fn(T) -> std::io::Result<()> + 'static {
        let (shader, name) = (self.shader.clone(), self.option.name.clone());
        move |chosen| {
            let value = value(chosen);
            saved(
                "the shader's option",
                edit(|spot| Wallpaper::store_written_option(spot, &shader, &name, value.clone())),
            )
        }
    }
}

impl Component for OptionControl {
    fn render(&self) -> impl IntoElement {
        let title = self.option.title.clone();
        let [first, second, third] = self.value;
        match &self.option.control {
            Control::Switch => {
                let on = use_synced(first > 0.5, self.storing(|on: bool| on.into()));
                Switch::new(title, on)
                    .size(ControlSize::Mini)
                    .into_element()
            }
            Control::Slider(range) => {
                let part = use_synced(first, self.storing(|part: f32| f64::from(part).into()));
                Slider::new(title, part).range(range.clone()).into_element()
            }
            Control::Choice(items) => {
                let index = self.storing(|index: usize| (index as i64).into());
                let chosen = use_synced(first as usize, index);
                items
                    .iter()
                    .cloned()
                    .fold(PopUpButton::new(title, chosen), PopUpButton::item)
                    .into_element()
            }
            Control::Color => {
                let color = Rgba {
                    r: first,
                    g: second,
                    b: third,
                    a: 1.0,
                };
                let color = use_synced(
                    color,
                    self.storing(|color: Rgba| {
                        let [red, green, blue, _] = color.to_rgba8();
                        [red, green, blue].map(i64::from).to_vec().into()
                    }),
                );
                ColorPicker::new(title, color).into_element()
            }
        }
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::from(&(self.shader.clone(), self.option.name.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_title_group_and_choice_of_the_sun_has_its_text() {
        for option in read_options(&WallpaperShader::Sun) {
            let title = sun_text(&option.name);
            let choices = match &option.control {
                Control::Choice(items) => items.len(),
                _ => 0,
            };
            let choices = (0..choices).map(|index| format!("{title}-{index}"));
            for text in [sun_group(&option), title.clone()]
                .into_iter()
                .chain(choices)
            {
                assert!(LOADER.has(&text), "{text}");
            }
        }
    }
}
