use std::path::{Path, PathBuf};

use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{Wallpaper, WallpaperCollection, wallpapers_in};
use ctdesign::LIST_GROUP;

use crate::controls::{embedded, saved, symbol};
use crate::localize::tr;

const SHOWN_ROWS: f32 = 7.0;

#[derive(Clone, Default, PartialEq)]
pub struct Draft {
    pub index: Option<usize>,
    pub collection: WallpaperCollection,
}

#[derive(PartialEq)]
pub struct CollectionEditor {
    pub draft: Draft,
    pub presented: State<bool>,
}

impl Component for CollectionEditor {
    fn render_key(&self) -> DiffKey {
        let collection = &self.draft.collection;
        DiffKey::from(&(
            self.draft.index,
            &collection.name,
            &collection.folders,
            &collection.images,
        ))
    }

    fn render(&self) -> impl IntoElement {
        let name = use_state(|| self.draft.collection.name.clone());
        let mut contents = use_state(|| self.draft.collection.clone());
        let mut adding_folders = use_state(|| false);
        let mut adding_images = use_state(|| false);
        let mut presented = self.presented;
        let index = self.draft.index;
        let shown = contents.read().clone();
        let rows = shown
            .folders
            .iter()
            .map(|folder| source_row(folder, true, contents))
            .chain(
                shown
                    .images
                    .iter()
                    .map(|image| source_row(image, false, contents)),
            )
            .fold(Section::titled(tr!("collection-contents")), Section::row);
        let rows = match shown.folders.is_empty() && shown.images.is_empty() {
            true => rows.row(Row::new(tr!("collection-contents-help"))),
            false => rows,
        };
        let buttons = SheetButtons::new(
            tr!("cancel"),
            move |_| presented.set(false),
            match index {
                Some(_) => tr!("collection-save"),
                None => tr!("collection-create"),
            },
            move |_| {
                let collection = WallpaperCollection {
                    name: name.peek().clone(),
                    ..contents.peek().clone()
                };
                let _ = saved(
                    "the collection",
                    Wallpaper::store_collection(index, collection),
                );
                presented.set(false);
            },
        )
        .confirm_disabled(shown.folders.is_empty() && shown.images.is_empty());
        let buttons = match index {
            Some(index) => buttons.leading(
                Button::new(tr!("collection-delete"))
                    .style(ButtonStyle::borderless)
                    .on_press(move |_| {
                        let _ = saved("the collection", Wallpaper::remove_collection(index));
                        presented.set(false);
                    }),
            ),
            None => buttons,
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(
                Text::new(match index {
                    Some(_) => tr!("collection-edit-title"),
                    None => tr!("collection-new"),
                })
                .font(HEADLINE),
            )
            .child(
                ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(embedded(
                        Form::new()
                            .section(
                                Section::new().row(
                                    Row::new(tr!("collection-name")).control(
                                        TextField::new(name, tr!("collection-name"))
                                            .prompt(tr!("collection")),
                                    ),
                                ),
                            )
                            .section(rows),
                    )),
            )
            .child(
                HStack::new()
                    .spacing(SPACE_2)
                    .child(
                        Button::system_image(tr!("collection-add-folder"), Symbol::Folder)
                            .on_press(move |_| adding_folders.set(true)),
                    )
                    .child(
                        Button::system_image(tr!("collection-add-images"), Symbol::Photo)
                            .on_press(move |_| adding_images.set(true)),
                    ),
            )
            .child(buttons)
            .file_importer(
                adding_folders,
                vec![ContentType::Folder],
                true,
                move |chosen: Vec<PathBuf>| add(&mut contents.write().folders, chosen),
            )
            .file_importer(
                adding_images,
                Vec::new(),
                true,
                move |chosen: Vec<PathBuf>| add(&mut contents.write().images, chosen),
            )
    }
}

fn add(sources: &mut Vec<PathBuf>, chosen: Vec<PathBuf>) {
    for path in chosen {
        if !sources.contains(&path) {
            sources.push(path);
        }
    }
}

fn source_row(path: &Path, folder: bool, mut contents: State<WallpaperCollection>) -> Row {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let detail = match folder {
        true => tr!(
            "collection-folder-detail",
            path = path.display().to_string(),
            count = wallpapers_in(path).len()
        )
        .to_owned(),
        false => tr!("collection-image-detail").to_owned(),
    };
    let removed = path.to_owned();
    Row::new(name.to_string_lossy().into_owned())
        .icon(symbol(match folder {
            true => Symbol::Folder,
            false => Symbol::Photo,
        }))
        .detail(detail)
        .control(
            IconButton::new(Symbol::XMark, tr!("collection-remove")).on_press(move |_| {
                let mut contents = contents.write();
                contents.folders.retain(|kept| *kept != removed);
                contents.images.retain(|kept| *kept != removed);
            }),
        )
}
