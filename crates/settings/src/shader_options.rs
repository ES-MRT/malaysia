use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use config::{ShaderOptions, StoredValue, Wallpaper, WallpaperShader, local_date};
use ctdesign::{LIST_GROUP, Rgba};
use people::Still;
use shaders::{Control, CustomStage, ShaderOption, read_options, shown_options};

use crate::black_hole::{ABOVE_THE_PICTURE, ground_still};
use crate::black_hole_desk::drag_hint;
use crate::controls::{previewed_sheet, saved, use_synced};
use crate::live::{Live, Stage};
use crate::localize::{LOADER, tr};
use crate::shaders::{Place, SHEET_HEIGHT, ground, over, places};
use crate::spots::edit;
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile};

const SUN_GROUND: f32 = 0.04;
const SUN_FIRST_DAWN: f32 = 5.0;
const SUN_SHORTEST_DAY: f32 = 12.0;
const SUN_MOST_LEAN: f32 = 0.97;
const SUN_FIXED_CLOCK: i64 = 2;

fn hour_and_height(value: impl Fn(&str) -> f32, now: f32, [across, up]: [f32; 2]) -> [f32; 2] {
    let dawn = SUN_FIRST_DAWN + value("DAWN");
    let day = SUN_SHORTEST_DAY + value("DUSK") - value("DAWN");
    let shown = match value("CLOCK") as i64 {
        0 => now,
        SUN_FIXED_CLOCK => value("HOUR"),
        _ => dawn,
    };
    let side = if value("SIDE") > 0.5 { 1.0 } else { -1.0 };
    let lean = side * (across - 0.5) / value("WIDTH");
    let turn = lean.clamp(-SUN_MOST_LEAN, SUN_MOST_LEAN).acos();
    let part = turn / std::f32::consts::PI;
    let since = match (shown - dawn).rem_euclid(24.0) >= day {
        true => day + part * (24.0 - day),
        false => part * day,
    };
    [
        (dawn + since).rem_euclid(24.0),
        (up - SUN_GROUND) / turn.sin(),
    ]
}

fn drop_sun(options: &[ShaderOption], stored: &ShaderOptions, at: [f32; 2]) {
    let option = |name: &str| options.iter().find(|option| option.name == name);
    let value = |name: &str| option(name).map_or(0.0, |option| option.value(stored)[0]);
    let within = |name: &str, part: f32| match option(name).map(|option| &option.control) {
        Some(Control::Slider(range)) => f64::from(part.clamp(*range.start(), *range.end())),
        _ => f64::from(part),
    };
    let [hour, height] = hour_and_height(value, local_date()[3] / 3600.0, at);
    let chosen = [
        ("CLOCK", SUN_FIXED_CLOCK.into()),
        ("HOUR", within("HOUR", hour).into()),
        ("HEIGHT", within("HEIGHT", height).into()),
    ];
    let sun = WallpaperShader::Sun;
    let _ = saved(
        "the sun's place",
        edit(|spot| Wallpaper::store_written_options(spot, &sun, &chosen)),
    );
}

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
        let mut hinted = use_state(|| true);
        let (options, stored) = (self.options.clone(), self.stored.clone());
        let drag = DragGesture::new()
            .minimum_distance(0.0)
            .on_changed(move |value: DragValue| {
                hinted.set_if_modified(false);
                let (across, down) = value.location;
                let (width, height) = INK_SHEET_PREVIEW;
                drop_sun(&options, &stored, [across / width, 1.0 - down / height]);
            });
        let preview = match self.shader {
            WallpaperShader::Sun => self
                .preview()
                .gesture(drag)
                .a11y_alt(tr!("sun-drag"))
                .maybe_child(hinted.read().then(|| drag_hint(tr!("sun-drag")))),
            _ => self.preview(),
        };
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
        previewed_sheet(SHEET_HEIGHT, preview, form, self.presented)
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
                edit(|spot| {
                    Wallpaper::store_written_options(spot, &shader, &[(&name, value.clone())])
                }),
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
    fn a_sun_or_a_moon_dropped_where_it_is_keeps_its_hour_and_its_height() {
        let value = |name: &str| match name {
            "CLOCK" => 2.0,
            "DAWN" => 1.0,
            "DUSK" => 2.0,
            "WIDTH" => 0.56,
            "SIDE" => 1.0,
            _ => 0.0,
        };
        let (dawn, day, height) = (6.0, 13.0, 0.84);
        for hour in [9.0_f32, 12.5, 17.0, 22.0, 3.0] {
            let since = (hour - dawn).rem_euclid(24.0);
            let turn = std::f32::consts::PI
                * match since >= day {
                    true => (since - day) / (24.0 - day),
                    false => since / day,
                };
            let at = [0.5 + 0.56 * turn.cos(), SUN_GROUND + height * turn.sin()];
            let fixed = |name: &str| if name == "HOUR" { hour } else { value(name) };
            let [found, high] = hour_and_height(fixed, 0.0, at);
            assert!((found - hour).abs() < 1e-3, "{found} for {hour}");
            assert!((high - height).abs() < 1e-3, "{high}");
        }
    }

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
