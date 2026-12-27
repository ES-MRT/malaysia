use std::path::PathBuf;

use bk::color_picker::ColorPicker;
use bk::prelude::*;
use config::{ShaderOptions, StoredValue, Wallpaper};
use ctdesign::{Rgba, SPACE_2};
use shaders::{Control, ShaderOption, shown_options};
use torin::prelude::Content;

use crate::controls::{done, embedded, saved, use_synced};
use crate::spots::edit;

const SHEET_HEIGHT: f32 = 481.0;

#[derive(PartialEq)]
pub struct FileSheet {
    pub file: PathBuf,
    pub options: Vec<ShaderOption>,
    pub stored: ShaderOptions,
    pub presented: State<bool>,
}

impl Component for FileSheet {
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
                            file: self.file.clone(),
                            value: option.value(&self.stored),
                            option: (*option).clone(),
                        };
                        section.row(Row::new(option.title.clone()).control(control))
                    }))
                });
        VStack::new()
            .height(Size::px(SHEET_HEIGHT))
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().expanded().child(embedded(form))),
            )
            .child(rect().padding(SPACE_2).child(done(self.presented)))
    }
}

#[derive(PartialEq)]
struct OptionControl {
    file: PathBuf,
    option: ShaderOption,
    value: [f32; 3],
}

impl OptionControl {
    fn storing<T: 'static>(
        &self,
        value: impl Fn(T) -> StoredValue + 'static,
    ) -> impl Fn(T) -> std::io::Result<()> + 'static {
        let (file, name) = (self.file.clone(), self.option.name.clone());
        move |chosen| {
            let value = value(chosen);
            saved(
                "the shader's option",
                edit(|spot| Wallpaper::store_file_option(spot, &file, &name, value.clone())),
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
        DiffKey::from(&(self.file.clone(), self.option.name.clone()))
    }
}
