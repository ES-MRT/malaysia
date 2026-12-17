use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::color_picker::ColorPanel;
use bk::menu::MenuItem;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use malaysia_config::{
    COLLECTION_POOL, FOLDER_POOL, ShuffleEvery, WALLPAPER_COLORS, Wallpaper, WallpaperAppearance,
    WallpaperScale, current_desktop, current_desktop_path, domain_path, frame_path, is_shader,
    is_video, system_wallpapers, thumbnail_path, thumbnails_made_path, wallpapers_in,
};

use torin::prelude::{Content, Gaps, Position};

use crate::collection::{CollectionEditor, Draft};
use crate::controls::{CYAN, saved, symbol, use_synced};
use crate::crop::CropSheet;
use crate::localize::tr;

const ROW_TILES: usize = 5;
const GAP: f32 = 10.0;
const ROW_WIDTH: f32 = (SETTINGS.window_width - SETTINGS.sidebar_width) as f32
    - LIST_GROUP.padding[1]
    - LIST_GROUP.padding[3];
const TILE_WIDTH: f32 = (ROW_WIDTH - GAP * (ROW_TILES - 1) as f32) / ROW_TILES as f32;
const TILE: (f32, f32) = (TILE_WIDTH, TILE_WIDTH * 70.0 / 108.0);
const PREVIEW: (f32, f32) = (160.0, 100.0);
const HEADER_BUTTONS_GAP: f32 = 8.0;
const HEADER_INSETS: (f32, f32) = (5.0, 10.0);
const HEADER_SPACING: f32 = 17.0;
const SWATCH: f32 = 38.0;
const SWATCH_GAP: f32 = 12.0;
const SWATCH_RING: f32 = 2.0;
const SWATCHES_PER_LINE: usize = ((ROW_WIDTH + SWATCH_GAP) / (SWATCH + SWATCH_GAP)) as usize;
const ROW_BOTTOM: f32 = 20.0;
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
        shuffle: gallery.selection.shuffle.clone(),
        paused: gallery.selection.paused,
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
    let editing = use_state(Draft::default);
    let presented = use_state(|| false);
    let row = |title: String, tiles: &Vec<Tile>, adds_photos: bool, action: Option<RowAction>| {
        (adds_photos || !tiles.is_empty()).then(|| {
            Section::new().header(GalleryRow {
                title,
                tiles: tiles.clone(),
                chosen: source.clone(),
                adds_photos,
                action,
                editing,
                presented,
                dark,
            })
        })
    };
    let folders = gallery.folders.iter().map(|(folder, tiles)| {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        row(
            name.to_string_lossy().into_owned(),
            tiles,
            false,
            Some(RowAction::RemoveFolder(folder.clone())),
        )
    });
    let collections = gallery.collections.iter().map(|(draft, tiles)| {
        row(
            draft.collection.name.clone(),
            tiles,
            false,
            Some(RowAction::Edit(draft.clone())),
        )
    });
    let titled = |key: &'static str| key.to_owned();
    let rows = [
        row(
            titled(tr!("wallpaper-dynamic")),
            &gallery.dynamic,
            false,
            None,
        ),
        row(
            titled(tr!("wallpaper-animated")),
            &gallery.animated,
            false,
            None,
        ),
        row(
            titled(tr!("wallpaper-your-photos")),
            &gallery.photos,
            true,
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
            false,
            None,
        ),
        row(
            titled(tr!("wallpaper-videos")),
            &gallery.videos,
            false,
            None,
        ),
        Some(Section::new().header(ColorRow {
            swatches: gallery.colors.clone(),
            chosen: source.clone(),
            initial_color,
        })),
    ]);
    let form = rows
        .flatten()
        .fold(
            Form::new()
                .style(|style| FormStyle {
                    header_padding: [0.0; 4],
                    ..style
                })
                .section(Section::new().header(header)),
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
    shuffle: Option<String>,
    paused: bool,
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
        let mut framing_shown = use_state(|| false);
        let scale = use_synced(
            SCALES
                .iter()
                .position(|(scale, _)| *scale == self.scale)
                .unwrap_or_default(),
            move |index: usize| {
                if SCALES[index].0 == WallpaperScale::Custom {
                    let mut presented = framing_shown;
                    presented.set(true);
                }
                saved(
                    "the wallpaper scale",
                    Wallpaper::store_scale(edited_desktop(), SCALES[index].1),
                )
            },
        );
        let playing = use_synced(!self.paused, |playing: bool| {
            saved(
                "whether the wallpaper plays",
                Wallpaper::store_paused(edited_desktop(), !playing),
            )
        });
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
        let name = match &self.shuffle {
            Some(pool) => shuffle_name(pool),
            None => self.chosen.as_ref().map(Tile::name).unwrap_or_default(),
        };
        let name_row = match self.shared {
            true => Row::new(name),
            false => Row::new(name).detail(
                tr!(
                    "wallpaper-only-on",
                    desktop = self.desktop.unwrap_or_default()
                )
                .to_owned(),
            ),
        };
        let file = match &self.chosen {
            Some(
                tile @ Tile {
                    source: Source::File(file),
                    ..
                },
            ) if self.shuffle.is_none() => Some((tile.look, file)),
            _ => None,
        };
        let framed = file.filter(|(look, _)| *look != Look::Animated);
        let scale_popup = || {
            let popup = PopUpButton::new(tr!("wallpaper-scale"), scale)
                .item(tr!("wallpaper-fill"))
                .item(tr!("wallpaper-fit"))
                .item(tr!("wallpaper-stretch"))
                .item(tr!("wallpaper-center"))
                .item(tr!("wallpaper-custom"));
            HStack::new()
                .spacing(HEADER_BUTTONS_GAP)
                .cross_align(Alignment::Center)
                .maybe_child((self.scale == WallpaperScale::Custom).then(|| {
                    Button::new(tr!("collection-edit"))
                        .style(ButtonStyle::borderless)
                        .on_press(move |_| framing_shown.set(true))
                }))
                .child(popup)
        };
        let rows = match framed {
            _ if self.shuffle.is_some() => vec![
                name_row.control(
                    PopUpButton::new(tr!("wallpaper-change"), every)
                        .item(tr!("wallpaper-at-login"))
                        .item(tr!("wallpaper-hourly"))
                        .item(tr!("wallpaper-daily")),
                ),
            ],
            Some((Look::Dynamic, _)) => vec![
                name_row.control(
                    PopUpButton::new(tr!("wallpaper-appearance"), appearance)
                        .item(tr!("wallpaper-automatic"))
                        .item(tr!("wallpaper-light"))
                        .item(tr!("wallpaper-dark")),
                ),
                Row::new(tr!("wallpaper-scale")).control(scale_popup()),
            ],
            Some(_) => vec![name_row.control(scale_popup())],
            None => vec![name_row],
        };
        let rows =
            match file {
                Some((Look::Video | Look::Animated, _)) => {
                    let mut rows = rows;
                    rows.push(Row::new(tr!("wallpaper-play")).control(
                        Switch::new(tr!("wallpaper-play"), playing).size(ControlSize::Mini),
                    ));
                    rows
                }
                _ => rows,
            };
        let existing = |file: &Path, dark| frame_path(file, dark).filter(|path| path.exists());
        let stills: Vec<(&'static str, PathBuf)> = match framed {
            Some((Look::Dynamic, file)) => [
                (tr!("crop-now"), self.dark),
                (tr!("crop-light"), false),
                (tr!("crop-dark"), true),
            ]
            .into_iter()
            .filter_map(|(label, dark)| Some((label, existing(file, dark)?)))
            .collect(),
            Some((_, file)) => existing(file, self.dark)
                .or_else(|| existing(file, false))
                .map(|frame| (tr!("crop-now"), frame))
                .into_iter()
                .collect(),
            None => Vec::new(),
        };
        let crop = self.crop;
        let framed_name = self.chosen.as_ref().map(Tile::name).unwrap_or_default();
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
            .spacing(HEADER_SPACING)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(GAP)
                    .cross_align(Alignment::Start)
                    .child(
                        rect()
                            .corner_radius(LIST_GROUP.radius)
                            .overflow(Overflow::Clip)
                            .child(preview),
                    )
                    .child(
                        VStack::new()
                            .width(Size::flex(1.0))
                            .spacing(HEADER_BUTTONS_GAP)
                            .child(
                                Form::new()
                                    .style(|style| FormStyle {
                                        padding: [0.0; 4],
                                        ..style
                                    })
                                    .section(
                                        rows.into_iter()
                                            .chain(self.desktop.map(|desktop| {
                                                Row::new(tr!("wallpaper-all-spaces")).control(
                                                    AllSpaces {
                                                        desktop,
                                                        shared: self.shared,
                                                    },
                                                )
                                            }))
                                            .fold(Section::new(), Section::row),
                                    ),
                            )
                            .child(HeaderButtons),
                    ),
            )
            .child(Divider::new())
            .padding(Gaps::new(HEADER_INSETS.0, 0.0, HEADER_INSETS.1, 0.0))
            .sheet(framing_shown, move || match stills.is_empty() {
                true => rect().into_element(),
                false => CropSheet {
                    name: framed_name.clone(),
                    stills: stills.clone(),
                    crop,
                    presented: framing_shown,
                }
                .into_element(),
            })
    }
}

#[derive(PartialEq)]
struct HeaderButtons;

impl Component for HeaderButtons {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        let opening = move |pane: &'static str| {
            move |_| {
                if let Some(link) = link {
                    link.open(pane);
                }
            }
        };
        HStack::new()
            .width(Size::fill())
            .main_align(Alignment::End)
            .spacing(HEADER_BUTTONS_GAP)
            .child(Button::new(tr!("wallpaper-screen-saver")).on_press(opening("energy")))
            .child(Button::new(tr!("wallpaper-clock-appearance")).on_press(opening("menubar")))
    }
}

#[derive(PartialEq)]
struct ColorRow {
    swatches: Vec<Tile>,
    chosen: Option<Source>,
    initial_color: [u8; 3],
}

impl Component for ColorRow {
    fn render(&self) -> impl IntoElement {
        let mut expanded = use_state(|| false);
        let initial = self.initial_color;
        let add = swatch(
            ShapeStyle::Role(Role::SystemFill),
            Some(Symbol::Plus),
            false,
        )
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(tr!("wallpaper-custom-color"))
        .on_press(move |_| {
            let [red, green, blue] = initial;
            ColorPanel::show(Rgba::rgba8(red, green, blue, 1.0), |chosen: Rgba| {
                let [red, green, blue, _] = chosen.to_rgba8();
                let _ = saved(
                    "the wallpaper color",
                    Wallpaper::store_color(edited_desktop(), [red, green, blue], true),
                );
            });
        });
        let swatches = self.swatches.iter().map(|tile| {
            let chosen = Some(&tile.source) == self.chosen.as_ref();
            let picked = tile.clone();
            let circle = match tile.source {
                Source::Color([red, green, blue]) => swatch(
                    ShapeStyle::Color(Rgba::rgba8(red, green, blue, 1.0)),
                    None,
                    chosen,
                ),
                _ => swatch(
                    ShapeStyle::Role(Role::SystemFill),
                    Some(Symbol::Shuffle),
                    chosen,
                ),
            };
            removable(tile, circle)
                .a11y_role(AccessibilityRole::RadioButton)
                .a11y_alt(tile.name())
                .on_press(move |_| {
                    let _ = picked.store();
                })
                .into_element()
        });
        let mut items: Vec<Element> = swatches.collect();
        items.insert(1, add.into_element());
        let colors = self.swatches.len() - 1;
        let shown = match *expanded.read() {
            true => items.len(),
            false => SWATCHES_PER_LINE,
        };
        let show_all = (items.len() > SWATCHES_PER_LINE).then(|| {
            let label = match *expanded.read() {
                true => tr!("wallpaper-show-less").to_owned(),
                false => tr!("wallpaper-show-all", count = colors).to_owned(),
            };
            Button::new(label)
                .style(ButtonStyle::borderless)
                .on_press(move |_| {
                    let shown_all = *expanded.peek();
                    expanded.set(!shown_all);
                })
        });
        let lines = items
            .into_iter()
            .take(shown)
            .collect::<Vec<_>>()
            .chunks(SWATCHES_PER_LINE)
            .map(|line| {
                HStack::new()
                    .spacing(SWATCH_GAP)
                    .children(line.to_vec())
                    .into_element()
            })
            .collect::<Vec<_>>();
        VStack::new()
            .padding(Gaps::new(0.0, 0.0, ROW_BOTTOM, 0.0))
            .spacing(SETTINGS.card_gap as f32)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(Text::new(tr!("wallpaper-colors")).font(HEADLINE))
                    .child(rect().width(Size::flex(1.0)))
                    .maybe_child(show_all),
            )
            .children(lines)
    }
}

fn swatch(fill: ShapeStyle, symbol: Option<Symbol>, chosen: bool) -> Rect {
    let circle = rect()
        .width(Size::px(SWATCH))
        .height(Size::px(SWATCH))
        .corner_radius(SWATCH / 2.0)
        .background_style(fill)
        .center()
        .maybe_child(symbol.map(|symbol| Image::system(symbol).size(BADGE * 1.5)));
    match chosen {
        true => circle.border(
            Border::new()
                .width(SWATCH_RING)
                .alignment(BorderAlignment::Outer)
                .fill(color(Palette::current().accent)),
        ),
        false => circle,
    }
}

fn shuffle_name(pool: &str) -> String {
    let collection = match pool {
        "colors" => return tr!("wallpaper-random-colors").to_owned(),
        "photos" => tr!("wallpaper-your-photos").to_owned(),
        _ => pool
            .strip_prefix(FOLDER_POOL)
            .map(|folder| {
                let folder = Path::new(folder);
                folder
                    .file_name()
                    .unwrap_or(folder.as_os_str())
                    .to_string_lossy()
                    .into_owned()
            })
            .or_else(|| pool.strip_prefix(COLLECTION_POOL).map(str::to_owned))
            .unwrap_or_default(),
    };
    tr!("wallpaper-random", collection = collection).to_owned()
}

pub fn edited_desktop() -> Option<u32> {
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
    adds_photos: bool,
    action: Option<RowAction>,
    editing: State<Draft>,
    presented: State<bool>,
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
        let room = ROW_TILES - usize::from(self.adds_photos);
        let shown = if *expanded.read() {
            self.tiles.len()
        } else {
            room
        };
        let cards = self.tiles.iter().take(shown).fold(
            ChoiceCards::new(self.title.clone(), choice)
                .style(|style| ChoiceCardsStyle {
                    card_size: TILE,
                    spacing: GAP,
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
        let add = self.adds_photos.then_some(AddPhoto {
            editing: self.editing,
            presented: self.presented,
        });
        VStack::new()
            .padding(Gaps::new(0.0, 0.0, ROW_BOTTOM, 0.0))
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
                    .spacing(GAP)
                    .cross_align(Alignment::Start)
                    .maybe_child(add)
                    .child(cards),
            )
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
struct AddPhoto {
    editing: State<Draft>,
    presented: State<bool>,
}

impl Component for AddPhoto {
    fn render(&self) -> impl IntoElement {
        let mut adding_photos = use_state(|| false);
        let mut adding_folders = use_state(|| false);
        let (mut editing, presented) = (self.editing, self.presented);
        let mut presenting = presented;
        add_tile(tr!("wallpaper-add-photo"), Symbol::Photo)
            .on_press(move |_| adding_photos.set(true))
            .context_menu(
                vec![
                    MenuItem::action("folder", tr!("wallpaper-add-folder")),
                    MenuItem::action("empty", tr!("wallpaper-add-empty")),
                ],
                move |action: String| match action.as_str() {
                    "folder" => adding_folders.set(true),
                    _ => {
                        editing.set(Draft::default());
                        presenting.set(true);
                    }
                },
            )
            .file_importer(adding_photos, Vec::new(), true, |chosen: Vec<PathBuf>| {
                add_wallpapers(false, &chosen)
            })
            .file_importer(
                adding_folders,
                vec![ContentType::Folder],
                true,
                |chosen: Vec<PathBuf>| add_wallpapers(true, &chosen),
            )
            .sheet(presented, move || {
                CollectionEditor {
                    draft: editing.read().clone(),
                    presented,
                }
                .into_element()
            })
    }
}

fn add_tile(title: &'static str, symbol: Symbol) -> VStack {
    VStack::new()
        .width(Size::px(TILE.0))
        .height(Size::px(TILE.1))
        .spacing(SETTINGS.card_caption_gap as f32)
        .main_align(Alignment::Center)
        .cross_align(Alignment::Center)
        .corner_radius(SETTINGS.card_radius as f32)
        .background_style(ShapeStyle::Role(Role::SystemFill))
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(title)
        .child(Image::system(symbol).size(ADD_SYMBOL))
        .child(
            Text::new(title)
                .font(SETTINGS.card_caption_font)
                .width(Size::fill())
                .text_align(TextAlign::Center),
        )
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
