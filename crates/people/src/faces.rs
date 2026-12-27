use std::path::PathBuf;

use bk::prelude::*;
use design::{PICTURE_FACE, PICTURE_FACE_PLUS, PICTURE_FACE_RING, PICTURE_STYLES};
use freya_core::prelude::BorderAlignment;
use services::portrait::portrait;

use crate::characters::{self, character_name, placed};
use crate::localize::tr;
use crate::picture::thumbnail_on;

const OFFERED: [(&str, usize); 5] = [
    ("owl", 2),
    ("cat", 7),
    ("bear", 5),
    ("cow", 3),
    ("octopus", 1),
];

#[derive(Clone, Default, PartialEq)]
pub enum Face {
    #[default]
    Unchanged,
    Character(usize),
    Own(Bytes),
}

fn file(folder: &std::path::Path, index: usize) -> PathBuf {
    folder.join(format!("{}-calm.webp", OFFERED[index].0))
}

impl Face {
    pub fn picture(&self) -> Option<Bytes> {
        match self {
            Face::Unchanged => None,
            Face::Character(index) => {
                let character = std::fs::read(file(&characters::installed()?, *index)).ok()?;
                placed(&character, PICTURE_STYLES[OFFERED[*index].1]).map(Bytes::from)
            }
            Face::Own(picture) => Some(picture.clone()),
        }
    }

    pub fn view(&self, before: Option<Bytes>, name: &str, side: f32) -> Element {
        match (self, characters::installed()) {
            (Face::Character(index), Some(folder)) => character(&folder, *index, side),
            (Face::Own(picture), _) => portrait(Some(picture.clone()), name, side),
            _ => portrait(before, name, side),
        }
    }
}

fn character(folder: &std::path::Path, index: usize, side: f32) -> Element {
    thumbnail_on(
        PICTURE_STYLES[OFFERED[index].1],
        side,
        file(folder, index),
        index,
    )
}

#[derive(PartialEq)]
pub struct Faces {
    pub face: State<Face>,
    pub name: String,
    pub picking: State<bool>,
}

impl Component for Faces {
    fn render(&self) -> impl IntoElement {
        let (mut face, mut picking) = (self.face, self.picking);
        let folder = use_hook(characters::installed);
        let shown = face.read().clone();
        let own = match &shown {
            Face::Own(picture) => Some(picture.clone()),
            _ => None,
        };
        let circle = |name: &'static str, active: bool, content: Element| {
            Button::new(name)
                .style(|style| ButtonStyle {
                    height: PICTURE_FACE,
                    ..style.plain()
                })
                .label(move || {
                    rect()
                        .width(Size::px(PICTURE_FACE))
                        .height(Size::px(PICTURE_FACE))
                        .corner_radius(PICTURE_FACE / 2.0)
                        .center()
                        .maybe(active, |circle| {
                            circle.border(
                                Border::new()
                                    .width(PICTURE_FACE_RING)
                                    .alignment(BorderAlignment::Outer)
                                    .fill(color(Palette::current().accent)),
                            )
                        })
                        .child(content.clone())
                })
                .a11y_builder(move |node| node.set_toggled(active.into()))
        };
        let first = match &own {
            Some(picture) => portrait(Some(picture.clone()), &self.name, PICTURE_FACE),
            None => rect()
                .width(Size::px(PICTURE_FACE))
                .height(Size::px(PICTURE_FACE))
                .corner_radius(PICTURE_FACE / 2.0)
                .center()
                .background(color(Palette::current().system_fill))
                .child(
                    Image::system(Symbol::Plus)
                        .size(PICTURE_FACE_PLUS)
                        .color(Palette::current().secondary_label),
                )
                .into_element(),
        };
        let characters = folder.into_iter().flat_map(|folder| {
            (0..OFFERED.len()).map(move |index| (index, character(&folder, index, PICTURE_FACE)))
        });
        HStack::new()
            .width(Size::fill())
            .main_align(Alignment::SpaceBetween)
            .child(
                circle(tr!("picture-create"), own.is_some(), first)
                    .on_press(move |_| picking.set(true)),
            )
            .children(characters.map(|(index, content)| {
                circle(
                    character_name(OFFERED[index].0),
                    shown == Face::Character(index),
                    content,
                )
                .on_press(move |_| face.set(Face::Character(index)))
                .into_element()
            }))
    }
}
