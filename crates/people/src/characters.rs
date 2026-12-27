use std::path::PathBuf;

use bk::prelude::*;
use bk::symbol::fit_png;
use ctdesign::{LABEL_GAP, LABEL_ICON_WIDTH, Rgba};
use design::{
    PICTURE_CELLS, PICTURE_FRAME, PICTURE_GRIDS, PICTURE_STYLES, PICTURE_TAB, PICTURE_TABS,
};
use freya_engine::prelude::{EncodedImageFormat, SkData, SkImage, raster_n32_premul};
use services::apps::data_dirs;
use services::bus::run_while_shown;
use torin::prelude::Content;

use crate::localize::tr;
use crate::picture::{Choices, Editor, Grid, SAVED_SIDE, gradient_names, plate, thumbnail_on};

const POSE: &[u8] = include_bytes!("symbols/pose.svg");
const STYLE: &[u8] = include_bytes!("symbols/style.svg");

pub fn installed() -> Option<PathBuf> {
    data_dirs()
        .map(|data| data.join("malaysia/characters"))
        .find(|folder| folder.is_dir())
}

#[derive(PartialEq)]
pub struct Characters {
    pub folder: PathBuf,
    pub editor: Editor,
}

impl Component for Characters {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let mut tab = use_state(|| 0);
        let character = use_state(Vec::<usize>::new);
        let pose = use_state(|| vec![0]);
        let style = use_state(|| vec![0]);
        let folder = self.folder.clone();
        let file = move |character: usize, pose: usize| {
            let (character, pose) = (characters()[character].0, poses()[pose].0);
            folder.join(format!("{character}-{pose}.webp"))
        };
        let chosen = move || {
            let first = |pick: State<Vec<usize>>| pick.read().first().copied();
            first(character).map(|character| {
                (
                    character,
                    first(pose).unwrap_or_default(),
                    first(style).unwrap_or_default(),
                )
            })
        };
        let picture = file.clone();
        use_side_effect(move || {
            let Some(shown) = chosen() else {
                return;
            };
            let file = picture(shown.0, shown.1);
            let background = PICTURE_STYLES[shown.2];
            run_while_shown(
                move || placed(&std::fs::read(file).ok()?, background),
                move |picture| {
                    if chosen() == Some(shown) {
                        editor.show(picture);
                    }
                },
            );
        });
        let tab_shown = *tab.read();
        let picked = chosen();
        let (title, names, selection) = match tab_shown {
            0 => (
                tr!("picture-characters"),
                characters().map(|(_, name)| name).to_vec(),
                character,
            ),
            1 => (
                tr!("picture-pose"),
                poses().map(|(_, name)| name).to_vec(),
                pose,
            ),
            _ => (tr!("picture-style"), gradient_names().to_vec(), style),
        };
        let draw = Callback::new(move |index| {
            let (character, pose, style) = picked.unwrap_or_default();
            let clear = [Rgba::TRANSPARENT; 2];
            let (background, file, chosen) = match tab_shown {
                0 => (clear, file(index, 0), character),
                1 => (clear, file(character, index), pose),
                _ => (PICTURE_STYLES[index], file(character, pose), style),
            };
            let [side, width, height] = PICTURE_CELLS[tab_shown];
            rect()
                .width(Size::px(width))
                .height(Size::px(height))
                .center()
                .maybe(picked.is_some() && index == chosen, |cell| {
                    let [line, radius] = PICTURE_FRAME;
                    let (ink, radius) = match tab_shown {
                        2 => (Palette::current().label, height / 2.0),
                        _ => (Palette::current().tertiary_label, radius),
                    };
                    cell.corner_radius(radius)
                        .border(Border::new().width(line).fill(color(ink)))
                })
                .child(thumbnail_on(background, side, file, index))
                .into_element()
        });
        let [above, gap] = PICTURE_TABS;
        let [left, top, width, height] = PICTURE_GRIDS[tab_shown];
        let margin = left.min(top);
        let tabs = [
            (
                tr!("picture-characters"),
                Image::system(Symbol::PersonCropCircle),
            ),
            (tr!("picture-pose"), Image::data(POSE)),
            (tr!("picture-style"), Image::data(STYLE)),
        ];
        let tabs = tabs.into_iter().enumerate().map(|(index, (name, image))| {
            let (active, disabled) = (tab_shown == index, index > 0 && picked.is_none());
            let ink = match (active, disabled) {
                (true, _) => Role::OnAccent,
                (_, true) => Role::TertiaryLabel,
                _ => Role::SecondaryLabel,
            };
            Button::new(name)
                .label(move || {
                    HStack::new()
                        .spacing(LABEL_GAP)
                        .child(
                            image
                                .clone()
                                .rendering_mode(TemplateRenderingMode::Template)
                                .style(move |style| ImageStyle {
                                    foreground: StateValue::new(ShapeStyle::Role(ink)),
                                    ..style
                                })
                                .size(LABEL_ICON_WIDTH),
                        )
                        .child(Text::new(name))
                })
                .style(move |style| {
                    let [height, padding_x] = PICTURE_TAB;
                    ButtonStyle {
                        height,
                        padding_x,
                        label: StateValue::new(ShapeStyle::Role(ink)),
                        ..style.borderless()
                    }
                })
                .toggled(active)
                .disabled(disabled)
                .on_press(move |_| tab.set(index))
                .into_element()
        });
        VStack::new()
            .height(Size::fill())
            .content(Content::flex())
            .spacing(0.0)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::Center)
                    .padding((above, 0.0, gap, 0.0))
                    .spacing(gap)
                    .children(tabs),
            )
            .child(Divider::new())
            .child(
                rect()
                    .key(tab_shown)
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .content(Content::flex())
                    .padding((top - margin, 0.0, 0.0, left - margin))
                    .child(Choices {
                        title,
                        names: names.into_iter().map(str::to_owned).collect(),
                        draw,
                        selection,
                        grid: Some(Grid {
                            tile: [width, height],
                            margin,
                        }),
                    }),
            )
    }
}

pub fn character_name(wanted: &str) -> &'static str {
    characters()
        .into_iter()
        .find(|(id, _)| *id == wanted)
        .map_or("", |(_, name)| name)
}

pub fn placed(character: &[u8], background: [Rgba; 2]) -> Option<Vec<u8>> {
    let plate = fit_png(plate(background).as_bytes(), SAVED_SIDE)?;
    let mut surface = raster_n32_premul((SAVED_SIDE as i32, SAVED_SIDE as i32))?;
    for layer in [&plate, character] {
        let layer = SkImage::from_encoded(SkData::new_copy(layer))?;
        surface.canvas().draw_image(&layer, (0, 0), None);
    }
    let png = surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)?;
    Some(png.as_bytes().to_vec())
}

fn characters() -> [(&'static str, &'static str); 27] {
    [
        ("mouse", tr!("character-mouse")),
        ("octopus", tr!("character-octopus")),
        ("cow", tr!("character-cow")),
        ("giraffe", tr!("character-giraffe")),
        ("shark", tr!("character-shark")),
        ("owl", tr!("character-owl")),
        ("boar", tr!("character-boar")),
        ("monkey", tr!("character-monkey")),
        ("robot", tr!("character-robot")),
        ("cat", tr!("character-cat")),
        ("dog", tr!("character-dog")),
        ("alien", tr!("character-alien")),
        ("fox", tr!("character-fox")),
        ("poop", tr!("character-poop")),
        ("pig", tr!("character-pig")),
        ("panda", tr!("character-panda")),
        ("rabbit", tr!("character-rabbit")),
        ("rooster", tr!("character-rooster")),
        ("unicorn", tr!("character-unicorn")),
        ("lion", tr!("character-lion")),
        ("dragon", tr!("character-dragon")),
        ("skull", tr!("character-skull")),
        ("bear", tr!("character-bear")),
        ("tiger", tr!("character-tiger")),
        ("koala", tr!("character-koala")),
        ("t-rex", tr!("character-t-rex")),
        ("ghost", tr!("character-ghost")),
    ]
}

fn poses() -> [(&'static str, &'static str); 12] {
    [
        ("calm", tr!("gesture-calm")),
        ("happy", tr!("gesture-happy")),
        ("very-happy", tr!("gesture-very-happy")),
        ("proud", tr!("gesture-proud")),
        ("wink", tr!("gesture-wink")),
        ("tongue-out", tr!("gesture-tongue-out")),
        ("surprise", tr!("gesture-surprise")),
        ("kiss", tr!("gesture-kiss")),
        ("pout", tr!("gesture-pout")),
        ("raised-brow", tr!("gesture-raised-brow")),
        ("annoyed", tr!("gesture-annoyed")),
        ("angry", tr!("gesture-angry")),
    ]
}

#[cfg(test)]
mod tests {
    use bk::symbol::pixel_size;

    use super::*;

    #[test]
    fn every_character_has_a_picture_of_every_pose_as_large_as_the_saved_one() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/characters");
        for (character, _) in characters() {
            for (pose, _) in poses() {
                let file = format!("{folder}/{character}-{pose}.webp");
                let drawn = std::fs::read(&file).unwrap();
                let size = SkImage::from_encoded(SkData::new_copy(&drawn))
                    .map(|image| (image.width() as u32, image.height() as u32));
                assert_eq!(size, Some((SAVED_SIDE, SAVED_SIDE)), "{file}");
            }
        }
        let fox = std::fs::read(format!("{folder}/fox-calm.webp")).unwrap();
        let placed = placed(&fox, PICTURE_STYLES[0]).unwrap();
        assert_eq!(pixel_size(&placed), Some((SAVED_SIDE, SAVED_SIDE)));
    }
}
