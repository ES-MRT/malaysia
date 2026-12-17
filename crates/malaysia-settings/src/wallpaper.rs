use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::buttons::{LabelStyle, MenuButton};
use bk::choices::ChoiceCards;
use bk::color_picker::ColorPanel;
use bk::gesture::{DragGesture, DragValue};
use bk::menu::MenuItem;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::symbol::pixel_size;
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use malaysia_config::{
    FOLDER_POOL, ShuffleEvery, WALLPAPER_COLORS, Wallpaper, WallpaperAppearance, WallpaperScale,
    crop_window, current_desktop, current_desktop_path, domain_path, frame_path, is_shader,
    is_video, system_wallpapers, thumbnail_path, thumbnails_made_path, wallpapers_in,
};

use torin::prelude::{Content, Position};

use crate::collection::{CollectionEditor, Draft};
use crate::controls::{CYAN, saved, symbol, use_synced};
use crate::localize::tr;

const TILE: (f32, f32) = (112.0, 70.0);
const PREVIEW: (f32, f32) = (160.0, 100.0);
const ROW_TILES: usize = 4;
const NOT_IN_ROW: usize = usize::MAX;
const BADGE: f32 = 11.0;
const BADGE_INSET: f32 = 5.0;
const BADGE_INK: Rgba = Rgba::rgba8(255, 255, 255, 1.0);
const ADD_SYMBOL: f32 = 22.0;
const SCALES: [(WallpaperScale, &str); 5] = [
    (WallpaperScale::Fill, "fill"),
    (WallpaperScale::Fit, "fit"),
    (WallpaperScale::Stretch, "stretch"),
    (WallpaperScale::Center, "center"),
    (WallpaperScale::Custom, "custom"),
];
const FRAME: (u32, u32) = (320, 200);
const ZOOM: std::ops::RangeInclusive<f32> = 1.0..=4.0;
const SHUFFLE_EVERY: [(ShuffleEvery, &str); 3] = [
    (ShuffleEvery::Login, "login"),
    (ShuffleEvery::Hourly, "hourly"),
    (ShuffleEvery::Daily, "daily"),
];
const APPEARANCES: [(WallpaperAppearance, &str); 3] = [
    (WallpaperAppearance::Automatic, "automatic"),
    (WallpaperAppearance::Light, "light"),
    (WallpaperAppearance::Dark, "dark"),
];

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Still,
    Dynamic,
    Video,
    Animated,
}

#[derive(Clone, PartialEq)]
enum Source {
    File(PathBuf),
    Color([u8; 3]),
    Shuffle(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Adder {
    Photo,
    Color,
}

#[derive(Clone, PartialEq)]
struct Tile {
    source: Source,
    look: Look,
    thumbnail: Option<PathBuf>,
    dark_thumbnail: Option<PathBuf>,
    removable: bool,
}

impl Tile {
    fn of(file: &Path) -> Tile {
        let existing = |dark| thumbnail_path(file, dark).filter(|path| path.exists());
        let dark_thumbnail = existing(true);
        let look = match (is_video(file), dark_thumbnail.is_some()) {
            _ if is_shader(file) => Look::Animated,
            (true, _) => Look::Video,
            (false, true) => Look::Dynamic,
            (false, false) => Look::Still,
        };
        Tile {
            source: Source::File(file.to_owned()),
            look,
            thumbnail: existing(false),
            dark_thumbnail,
            removable: false,
        }
    }

    fn shuffle(pool: impl Into<String>) -> Tile {
        Tile {
            source: Source::Shuffle(pool.into()),
            look: Look::Still,
            thumbnail: None,
            dark_thumbnail: None,
            removable: false,
        }
    }

    fn color(color: [u8; 3], removable: bool) -> Tile {
        Tile {
            source: Source::Color(color),
            look: Look::Still,
            thumbnail: None,
            dark_thumbnail: None,
            removable,
        }
    }

    fn remove(&self) {
        let removed = match &self.source {
            Source::Color(color) => Wallpaper::remove_custom_color(*color),
            Source::File(photo) => Wallpaper::remove_photo(photo),
            Source::Shuffle(_) => Ok(()),
        };
        if let Err(error) = removed {
            eprintln!("the wallpaper was not removed: {error}");
        }
    }

    fn name(&self) -> String {
        match &self.source {
            Source::File(file) => file
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Source::Color([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
            Source::Shuffle(_) => tr!("wallpaper-shuffle").to_owned(),
        }
    }

    fn store(&self) -> std::io::Result<()> {
        let edited = edited_desktop();
        let stored = match &self.source {
            Source::File(file) => Wallpaper::store_picture(edited, file),
            Source::Color(color) => Wallpaper::store_color(edited, *color, false),
            Source::Shuffle(pool) => edited
                .map_or(Ok(()), Wallpaper::show_on_all_desktops)
                .and_then(|()| Wallpaper::store_shuffle(pool)),
        };
        saved("the wallpaper", stored)
    }

    fn picture(&self, dark: bool, (width, height): (f32, f32)) -> Rect {
        let shown = match dark {
            true => self.dark_thumbnail.as_ref().or(self.thumbnail.as_ref()),
            false => self.thumbnail.as_ref(),
        };
        let tile = rect().width(Size::px(width)).height(Size::px(height));
        match self.source {
            Source::Color([red, green, blue]) => {
                tile.background(color(Rgba::rgba8(red, green, blue, 1.0)))
            }
            Source::Shuffle(_) => tile
                .background_style(ShapeStyle::Role(Role::SystemFill))
                .center()
                .child(Image::system(Symbol::Shuffle).size(ADD_SYMBOL)),
            Source::File(_) => tile
                .background_style(ShapeStyle::Role(Role::Separator))
                .maybe_child(shown.map(|path| Image::contents_of_file(path).frame(width, height))),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Gallery {
    desktop: Option<u32>,
    shared: bool,
    selection: Wallpaper,
    dynamic: Vec<Tile>,
    animated: Vec<Tile>,
    pictures: Vec<Tile>,
    videos: Vec<Tile>,
    photos: Vec<Tile>,
    folders: Vec<(PathBuf, Vec<Tile>)>,
    collections: Vec<(Draft, Vec<Tile>)>,
    colors: Vec<Tile>,
}

impl Gallery {
    fn load() -> Gallery {
        let edited = edited_desktop();
        let selection = Wallpaper::load_on(edited);
        let system: Vec<Tile> = system_wallpapers()
            .iter()
            .map(|file| Tile::of(file))
            .collect();
        let of_look = |look| {
            system
                .iter()
                .filter(|tile| tile.look == look)
                .cloned()
                .collect()
        };
        Gallery {
            dynamic: of_look(Look::Dynamic),
            animated: of_look(Look::Animated),
            pictures: of_look(Look::Still),
            videos: of_look(Look::Video),
            photos: (!selection.photos.is_empty())
                .then(|| Tile::shuffle("photos"))
                .into_iter()
                .chain(selection.photos.iter().map(|file| Tile {
                    removable: true,
                    ..Tile::of(file)
                }))
                .collect(),
            folders: selection
                .folders
                .iter()
                .map(|folder| {
                    let pool = format!("{FOLDER_POOL}{}", folder.display());
                    let tiles = std::iter::once(Tile::shuffle(pool)).chain(
                        wallpapers_in(folder)
                            .into_iter()
                            .map(|file| Tile::of(&file)),
                    );
                    (folder.clone(), tiles.collect())
                })
                .collect(),
            collections: selection
                .collections
                .iter()
                .enumerate()
                .map(|(index, collection)| {
                    let tiles = std::iter::once(Tile::shuffle(collection.pool())).chain(
                        collection
                            .wallpapers()
                            .into_iter()
                            .map(|file| Tile::of(&file)),
                    );
                    let draft = Draft {
                        index: Some(index),
                        collection: collection.clone(),
                    };
                    (draft, tiles.collect())
                })
                .collect(),
            colors: std::iter::once(Tile::shuffle("colors"))
                .chain(
                    selection
                        .custom_colors
                        .iter()
                        .map(|&color| Tile::color(color, true)),
                )
                .chain(WALLPAPER_COLORS.map(|color| Tile::color(color, false)))
                .collect(),
            desktop: current_desktop(),
            shared: edited.is_none(),
            selection,
        }
    }

    fn source(&self) -> Option<Source> {
        let shuffle = self.selection.shuffle.clone().map(Source::Shuffle);
        shuffle.or_else(|| self.shown())
    }

    fn shown(&self) -> Option<Source> {
        let picture = self.selection.picture.clone().map(Source::File);
        self.selection.color.map(Source::Color).or(picture)
    }

    fn chosen(&self) -> Option<&Tile> {
        let source = self.shown()?;
        let folders = self.folders.iter().flat_map(|(_, tiles)| tiles);
        let collections = self.collections.iter().flat_map(|(_, tiles)| tiles);
        [
            &self.dynamic,
            &self.animated,
            &self.photos,
            &self.pictures,
            &self.videos,
            &self.colors,
        ]
        .into_iter()
        .flatten()
        .chain(folders)
        .chain(collections)
        .find(|tile| tile.source == source)
    }
}

pub fn pane() -> Pane {
    let gallery = use_watched(
        || {
            std::iter::once(domain_path("wallpaper"))
                .chain(thumbnails_made_path())
                .chain(current_desktop_path())
                .collect()
        },
        Gallery::load,
    );
    let gallery = gallery.read().clone();
    let dark = gallery
        .selection
        .dark(malaysia_config::appearance().scheme.is_dark());
    let header = Header {
        desktop: gallery.desktop,
        shared: gallery.shared,
        chosen: gallery.chosen().cloned(),
        shuffling: gallery.selection.shuffle.is_some(),
        shuffle_every: gallery.selection.shuffle_every,
        appearance: gallery.selection.appearance,
        scale: gallery.selection.scale,
        crop: gallery.selection.crop,
        dark,
    };
    let source = gallery.source();
    let initial_color = gallery
        .selection
        .custom_colors
        .first()
        .copied()
        .or(gallery.selection.color)
        .unwrap_or_default();
    let filter = use_state(String::new);
    let editing = use_state(Draft::default);
    let presented = use_state(|| false);
    let wanted = filter.read().to_lowercase();
    let row =
        |title: String, tiles: &Vec<Tile>, adder: Option<Adder>, action: Option<RowAction>| {
            let tiles: Vec<Tile> = tiles
                .iter()
                .filter(|tile| tile.name().to_lowercase().contains(&wanted))
                .cloned()
                .collect();
            let adder = adder.filter(|_| wanted.is_empty());
            (adder.is_some() || !tiles.is_empty()).then(|| {
                Section::new().header(GalleryRow {
                    title,
                    tiles,
                    chosen: source.clone(),
                    adder,
                    action,
                    editing,
                    presented,
                    initial_color,
                    dark,
                })
            })
        };
    let folders = gallery.folders.iter().map(|(folder, tiles)| {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        row(
            name.to_string_lossy().into_owned(),
            tiles,
            None,
            Some(RowAction::RemoveFolder(folder.clone())),
        )
    });
    let collections = gallery.collections.iter().map(|(draft, tiles)| {
        row(
            draft.collection.name.clone(),
            tiles,
            None,
            Some(RowAction::Edit(draft.clone())),
        )
    });
    let titled = |key: &'static str| key.to_owned();
    let rows = [
        row(
            titled(tr!("wallpaper-dynamic")),
            &gallery.dynamic,
            None,
            None,
        ),
        row(
            titled(tr!("wallpaper-animated")),
            &gallery.animated,
            None,
            None,
        ),
        row(
            titled(tr!("wallpaper-your-photos")),
            &gallery.photos,
            Some(Adder::Photo),
            None,
        ),
    ]
    .into_iter()
    .chain(folders)
    .chain(collections)
    .chain([
        row(
            titled(tr!("wallpaper-pictures")),
            &gallery.pictures,
            None,
            None,
        ),
        row(titled(tr!("wallpaper-videos")), &gallery.videos, None, None),
        row(
            titled(tr!("wallpaper-colors")),
            &gallery.colors,
            Some(Adder::Color),
            None,
        ),
    ]);
    let form = rows
        .flatten()
        .fold(
            Form::new()
                .style(|style| FormStyle {
                    header_padding: [0.0; 4],
                    ..style
                })
                .section(Section::new().header(header))
                .section(Section::new().header(Toolbar {
                    filter,
                    editing,
                    presented,
                })),
            Form::section,
        )
        .section(footer(&gallery.selection));
    Pane::new("wallpaper", tr!("wallpaper"), Symbol::Flower, CYAN, form)
}

#[derive(PartialEq)]
struct Header {
    desktop: Option<u32>,
    shared: bool,
    chosen: Option<Tile>,
    shuffling: bool,
    shuffle_every: ShuffleEvery,
    appearance: WallpaperAppearance,
    scale: WallpaperScale,
    crop: Option<[f32; 4]>,
    dark: bool,
}

impl Component for Header {
    fn render(&self) -> impl IntoElement {
        let appearance = use_synced(
            APPEARANCES
                .iter()
                .position(|(appearance, _)| *appearance == self.appearance)
                .unwrap_or_default(),
            |index: usize| {
                saved(
                    "the wallpaper appearance",
                    Wallpaper::store_appearance(edited_desktop(), APPEARANCES[index].1),
                )
            },
        );
        let scale = use_synced(
            SCALES
                .iter()
                .position(|(scale, _)| *scale == self.scale)
                .unwrap_or_default(),
            |index: usize| {
                saved(
                    "the wallpaper scale",
                    Wallpaper::store_scale(edited_desktop(), SCALES[index].1),
                )
            },
        );
        let every = use_synced(
            SHUFFLE_EVERY
                .iter()
                .position(|(every, _)| *every == self.shuffle_every)
                .unwrap_or_default(),
            |index: usize| {
                saved(
                    "how often the wallpaper changes",
                    Wallpaper::store_shuffle_every(SHUFFLE_EVERY[index].1),
                )
            },
        );
        let name = match self.shuffling {
            true => tr!("wallpaper-shuffle").to_owned(),
            false => self.chosen.as_ref().map(Tile::name).unwrap_or_default(),
        };
        let dynamic = self
            .chosen
            .as_ref()
            .is_some_and(|tile| tile.look == Look::Dynamic);
        let popup = match dynamic {
            true => PopUpButton::new(tr!("wallpaper-appearance"), appearance)
                .item(tr!("wallpaper-automatic"))
                .item(tr!("wallpaper-light"))
                .item(tr!("wallpaper-dark")),
            false => PopUpButton::new(tr!("wallpaper-scale"), scale)
                .item(tr!("wallpaper-fill"))
                .item(tr!("wallpaper-fit"))
                .item(tr!("wallpaper-stretch"))
                .item(tr!("wallpaper-center"))
                .item(tr!("wallpaper-custom")),
        };
        let framed_file = match &self.chosen {
            Some(Tile {
                source: Source::File(file),
                ..
            }) if self.scale == WallpaperScale::Custom && !self.shuffling && !is_shader(file) => {
                Some(file)
            }
            _ => None,
        };
        let framing = framed_file.and_then(|file| {
            let existing = |dark| frame_path(file, dark).filter(|path| path.exists());
            Some(Framing {
                crop: self.crop,
                frame: existing(self.dark).or_else(|| existing(false))?,
            })
        });
        let row = match &self.chosen {
            _ if self.shuffling => Row::new(name).control(
                PopUpButton::new(tr!("wallpaper-change"), every)
                    .item(tr!("wallpaper-at-login"))
                    .item(tr!("wallpaper-hourly"))
                    .item(tr!("wallpaper-daily")),
            ),
            Some(tile) if matches!(tile.source, Source::File(_)) && tile.look != Look::Animated => {
                Row::new(name).control(popup)
            }
            _ => Row::new(name),
        };
        let preview = self
            .chosen
            .as_ref()
            .map(|tile| tile.picture(self.dark, PREVIEW))
            .unwrap_or_else(|| {
                rect()
                    .width(Size::px(PREVIEW.0))
                    .height(Size::px(PREVIEW.1))
            });
        VStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .child(
                HStack::new()
                    .spacing(SETTINGS.card_gap as f32)
                    .cross_align(Alignment::Start)
                    .child(
                        rect()
                            .corner_radius(LIST_GROUP.radius)
                            .overflow(Overflow::Clip)
                            .child(preview),
                    )
                    .child(
                        Form::new()
                            .style(|style| FormStyle {
                                padding: [0.0; 4],
                                ..style
                            })
                            .section(match self.desktop {
                                Some(desktop) => Section::new().row(row).row(
                                    Row::new(tr!("wallpaper-all-spaces")).control(AllSpaces {
                                        desktop,
                                        shared: self.shared,
                                    }),
                                ),
                                None => Section::new().row(row),
                            }),
                    ),
            )
            .maybe_child(framing)
            .child(Divider::new())
    }
}

fn edited_desktop() -> Option<u32> {
    current_desktop().filter(|desktop| Wallpaper::own_desktops().contains(desktop))
}

#[derive(PartialEq)]
struct AllSpaces {
    desktop: u32,
    shared: bool,
}

impl Component for AllSpaces {
    fn render(&self) -> impl IntoElement {
        let desktop = self.desktop;
        let on = use_synced(self.shared, move |shared: bool| {
            let stored = match shared {
                true => Wallpaper::show_on_all_desktops(desktop),
                false => Wallpaper::make_own(desktop),
            };
            saved("the wallpaper's Spaces", stored)
        });
        Switch::new(tr!("wallpaper-all-spaces"), on).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct Framing {
    crop: Option<[f32; 4]>,
    frame: PathBuf,
}

impl Component for Framing {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.frame)
    }

    fn render(&self) -> impl IntoElement {
        let frame = self.frame.clone();
        let image = use_hook(move || {
            std::fs::read(&frame)
                .ok()
                .and_then(|picture| pixel_size(&picture))
                .unwrap_or(FRAME)
        });
        let [x, y, width, height] = self.crop.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let filled = crop_window(image, FRAME, 1.0, (0.5, 0.5));
        let initial = use_hook(|| {
            let zoom = (filled[2] / width).clamp(*ZOOM.start(), *ZOOM.end());
            (zoom, (x + width / 2.0, y + height / 2.0))
        });
        let zoom = use_state(|| initial.0);
        let mut centre = use_state(|| initial.1);
        let mut dragged_from = use_state(|| None::<(f32, f32)>);
        let [left, top, shown_width, shown_height] =
            crop_window(image, FRAME, *zoom.read(), *centre.read());
        let (frame_width, frame_height) = (FRAME.0 as f32, FRAME.1 as f32);
        let (picture_width, picture_height) =
            (frame_width / shown_width, frame_height / shown_height);
        let preview = rect()
            .width(Size::px(frame_width))
            .height(Size::px(frame_height))
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .child(
                rect()
                    .position(
                        Position::new_absolute()
                            .left(-left * picture_width)
                            .top(-top * picture_height),
                    )
                    .child(
                        Image::contents_of_file(&self.frame).frame(picture_width, picture_height),
                    ),
            )
            .gesture(
                DragGesture::new()
                    .on_changed(move |value: DragValue| {
                        let from = dragged_from.peek().unwrap_or(*centre.peek());
                        dragged_from.set(Some(from));
                        centre.set((
                            from.0 - value.translation.0 / picture_width,
                            from.1 - value.translation.1 / picture_height,
                        ));
                    })
                    .on_ended(move |_| dragged_from.set(None)),
            );
        use_side_effect(move || {
            let framed = (*zoom.read(), *centre.read());
            let crop = crop_window(image, FRAME, framed.0, framed.1);
            if dragged_from.read().is_none()
                && framed != initial
                && let Err(error) = Wallpaper::store_crop(edited_desktop(), crop)
            {
                eprintln!("the custom framing was not saved: {error}");
            }
        });
        HStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .cross_align(Alignment::Center)
            .child(preview)
            .child(
                Form::new()
                    .style(|style| FormStyle {
                        padding: [0.0; 4],
                        ..style
                    })
                    .section(
                        Section::new().row(
                            Row::new(tr!("wallpaper-zoom"))
                                .control(Slider::new(tr!("wallpaper-zoom"), zoom).range(ZOOM)),
                        ),
                    ),
            )
    }
}

#[derive(Clone, PartialEq)]
enum RowAction {
    RemoveFolder(PathBuf),
    Edit(Draft),
}

#[derive(PartialEq)]
struct GalleryRow {
    title: String,
    tiles: Vec<Tile>,
    chosen: Option<Source>,
    adder: Option<Adder>,
    action: Option<RowAction>,
    editing: State<Draft>,
    presented: State<bool>,
    initial_color: [u8; 3],
    dark: bool,
}

impl Component for GalleryRow {
    fn render_key(&self) -> DiffKey {
        let folder = match &self.action {
            Some(RowAction::RemoveFolder(folder)) => Some(folder),
            _ => None,
        };
        DiffKey::from(&(&self.title, folder))
    }

    fn render(&self) -> impl IntoElement {
        let mut expanded = use_state(|| false);
        let tiles = self.tiles.clone();
        let current = tiles
            .iter()
            .position(|tile| Some(&tile.source) == self.chosen.as_ref())
            .unwrap_or(NOT_IN_ROW);
        let choice = use_synced(current, move |index: usize| {
            tiles.get(index).map_or(Ok(()), Tile::store)
        });
        let room = ROW_TILES - self.adder.map_or(0, Adder::tiles);
        let shown = if *expanded.read() {
            self.tiles.len()
        } else {
            room
        };
        let cards = self.tiles.iter().take(shown).fold(
            ChoiceCards::new(self.title.clone(), choice)
                .style(|style| ChoiceCardsStyle {
                    card_size: TILE,
                    wraps: true,
                    ..style
                })
                .width(Size::flex(1.0)),
            |cards, tile| cards.option(tile.name(), removable(tile, badged(tile, self.dark))),
        );
        let show_all = (self.tiles.len() > room).then(|| {
            let label = match *expanded.read() {
                true => tr!("wallpaper-show-less").to_owned(),
                false => tr!("wallpaper-show-all", count = self.tiles.len()).to_owned(),
            };
            Button::new(label)
                .style(ButtonStyle::borderless)
                .on_press(move |_| {
                    let shown_all = *expanded.peek();
                    expanded.set(!shown_all);
                })
        });
        let initial = self.initial_color;
        let add = self.adder.map(|adder| match adder {
            Adder::Photo => HStack::new()
                .spacing(SETTINGS.card_gap as f32)
                .child(AddFiles { folders: false })
                .child(AddFiles { folders: true })
                .into_element(),
            Adder::Color => add_tile(tr!("wallpaper-custom-color"), Symbol::Plus)
                .on_press(move |_| {
                    let [red, green, blue] = initial;
                    ColorPanel::show(Rgba::rgba8(red, green, blue, 1.0), |chosen: Rgba| {
                        let [red, green, blue, _] = chosen.to_rgba8();
                        if let Err(error) =
                            Wallpaper::store_color(edited_desktop(), [red, green, blue], true)
                        {
                            eprintln!("the wallpaper color was not saved: {error}");
                        }
                    });
                })
                .into_element(),
        });
        VStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(Text::new(self.title.clone()).font(HEADLINE))
                    .child(rect().width(Size::flex(1.0)))
                    .maybe_child(self.action.clone().map(|action| {
                        let (mut editing, mut presented) = (self.editing, self.presented);
                        let label = match action {
                            RowAction::RemoveFolder(_) => tr!("wallpaper-remove-folder"),
                            RowAction::Edit(_) => tr!("collection-edit"),
                        };
                        Button::new(label)
                            .style(ButtonStyle::borderless)
                            .on_press(move |_| match &action {
                                RowAction::RemoveFolder(folder) => {
                                    if let Err(error) = Wallpaper::remove_folder(folder) {
                                        eprintln!("the folder was not removed: {error}");
                                    }
                                }
                                RowAction::Edit(draft) => {
                                    editing.set(draft.clone());
                                    presented.set(true);
                                }
                            })
                    }))
                    .maybe_child(show_all),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(SETTINGS.card_gap as f32)
                    .cross_align(Alignment::Start)
                    .maybe_child(add)
                    .child(cards),
            )
    }
}

impl Adder {
    fn tiles(self) -> usize {
        match self {
            Adder::Photo => 2,
            Adder::Color => 1,
        }
    }
}

#[derive(PartialEq)]
struct Toolbar {
    filter: State<String>,
    editing: State<Draft>,
    presented: State<bool>,
}

impl Component for Toolbar {
    fn render(&self) -> impl IntoElement {
        let mut adding_folders = use_state(|| false);
        let mut adding_photos = use_state(|| false);
        let (mut editing, mut presented) = (self.editing, self.presented);
        let add = MenuButton::system_image(
            tr!("wallpaper-add"),
            Symbol::Plus,
            vec![
                MenuItem::action("folder", tr!("wallpaper-menu-folder")),
                MenuItem::action("images", tr!("wallpaper-menu-images")),
                MenuItem::Separator,
                MenuItem::action("empty", tr!("wallpaper-add-empty")),
            ],
        )
        .label_style(LabelStyle::TitleAndIcon)
        .on_activate(move |action: String| match action.as_str() {
            "folder" => adding_folders.set(true),
            "images" => adding_photos.set(true),
            _ => {
                editing.set(Draft::default());
                presented.set(true);
            }
        });
        HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .child(add)
            .child(rect().width(Size::flex(1.0)))
            .child(ToolbarSearch::new(self.filter, tr!("wallpaper-filter")).collapsed(true))
            .file_importer(
                adding_folders,
                vec![ContentType::Folder],
                true,
                |chosen: Vec<PathBuf>| add_wallpapers(true, &chosen),
            )
            .file_importer(adding_photos, Vec::new(), true, |chosen: Vec<PathBuf>| {
                add_wallpapers(false, &chosen)
            })
            .sheet(presented, move || {
                CollectionEditor {
                    draft: editing.read().clone(),
                    presented,
                }
                .into_element()
            })
    }
}

fn footer(selection: &Wallpaper) -> Section {
    let collection_folders = selection
        .collections
        .iter()
        .map(|collection| collection.folders.len());
    let folders = selection.folders.len() + collection_folders.sum::<usize>();
    let collections = selection.collections.len();
    Section::new().header(
        HStack::new()
            .width(Size::fill())
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(SPACE_1)
            .child(symbol(Symbol::Folder))
            .child(Text::new(tr!("wallpaper-folders", count = folders)).font(CALLOUT))
            .child(rect().width(Size::flex(1.0)))
            .child(Text::new(tr!("wallpaper-collections", count = collections)).font(CALLOUT)),
    )
}

fn add_wallpapers(folders: bool, chosen: &[PathBuf]) {
    let added = match folders {
        true => Wallpaper::add_folders(chosen),
        false => Wallpaper::add_photos(chosen),
    };
    if let Err(error) = added {
        eprintln!("the wallpapers were not added: {error}");
    }
}

#[derive(PartialEq)]
struct AddFiles {
    folders: bool,
}

impl Component for AddFiles {
    fn render(&self) -> impl IntoElement {
        let mut adding = use_state(|| false);
        let folders = self.folders;
        let (title, symbol, kinds) = match folders {
            true => (
                tr!("wallpaper-add-folder"),
                Symbol::Folder,
                vec![ContentType::Folder],
            ),
            false => (tr!("wallpaper-add-photo"), Symbol::Photo, Vec::new()),
        };
        add_tile(title, symbol)
            .on_press(move |_| adding.set(true))
            .file_importer(adding, kinds, true, move |chosen: Vec<PathBuf>| {
                add_wallpapers(folders, &chosen)
            })
    }
}

fn add_tile(title: &'static str, symbol: Symbol) -> VStack {
    VStack::new()
        .spacing(SETTINGS.card_caption_gap as f32)
        .cross_align(Alignment::Center)
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(title)
        .child(
            rect()
                .width(Size::px(TILE.0))
                .height(Size::px(TILE.1))
                .corner_radius(SETTINGS.card_radius as f32)
                .background_style(ShapeStyle::Role(Role::SystemFill))
                .center()
                .child(Image::system(symbol).size(ADD_SYMBOL)),
        )
        .child(Text::new(title).font(SETTINGS.card_caption_font))
}

fn removable(tile: &Tile, picture: Rect) -> Rect {
    let label = match tile.source {
        Source::Color(_) => tr!("wallpaper-remove-color"),
        _ => tr!("wallpaper-remove-photo"),
    };
    match tile.removable {
        true => {
            let tile = tile.clone();
            picture.context_menu(vec![MenuItem::action("remove", label)], move |_: String| {
                tile.remove()
            })
        }
        false => picture,
    }
}

fn badged(tile: &Tile, dark: bool) -> Rect {
    let badge = match tile.look {
        Look::Still => None,
        Look::Dynamic => Some(Symbol::CircleHalf),
        Look::Video => Some(Symbol::Play),
        Look::Animated => Some(Symbol::ChevronLeftForwardSlashChevronRight),
    };
    tile.picture(dark, TILE).maybe_child(badge.map(|symbol| {
        rect()
            .position(
                Position::new_absolute()
                    .left(BADGE_INSET)
                    .top(TILE.1 - BADGE - BADGE_INSET),
            )
            .child(Image::system(symbol).size(BADGE).color(BADGE_INK))
    }))
}
