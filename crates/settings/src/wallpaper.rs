use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::color_picker::ColorPanel;
use bk::gesture::{DragGesture, DragValue};
use bk::menu::MenuItem;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use config::{
    COLLECTION_POOL, FOLDER_POOL, FluidInk, InkPalette, ShuffleEvery, SolarSystem,
    WALLPAPER_COLORS, Wallpaper, WallpaperAppearance, WallpaperScale, WallpaperShader,
    WallpaperSpot, current_desktop, current_desktop_path, domain_path, fluid_ink_thumbnail,
    frame_path, is_shader, is_video, shaders, shaders_folder, solar_system_thumbnail,
    system_wallpapers, thumbnail_path, thumbnails_made_path, wallpaper_miniature_path,
    wallpapers_in,
};
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use services::poll::{changes_in, use_awaited};
use torin::prelude::{Content, Gaps, Position};

use crate::arrange::{Arrangement, Screen, hint};
use crate::clock_appearance::ClockButton;
use crate::collection::{CollectionEditor, Draft};
use crate::controls::{CYAN, embedded, saved, trailing, use_synced};
use crate::crop::CropSheet;
use crate::fluid_ink::{InkButton, custom_palette};
use crate::localize::tr;
use crate::lock_screen::{DOMAIN as LOCK_SCREEN, show_wallpaper_chooser};
use crate::monitor::Picture;
use crate::shaders::Effects;
use crate::solar_system::SolarButton;
use crate::spots::{
    Chosen, choose_on, displays, distinct_spots, edit, edited, lock_chosen, only_display,
    seen_spot, seen_spots, use_lock_edited,
};

pub mod preview;

use preview::preview_on;

const ROW_TILES: usize = 5;
pub const GAP: f32 = 10.0;
pub const ROW_WIDTH: f32 = (SETTINGS.window_width - SETTINGS.sidebar_width) as f32
    - LIST_GROUP.padding[1]
    - LIST_GROUP.padding[3];
const TILE_WIDTH: f32 = (ROW_WIDTH - GAP * (ROW_TILES - 1) as f32) / ROW_TILES as f32;
pub const TILE: (f32, f32) = (TILE_WIDTH, TILE_WIDTH * 70.0 / 108.0);
pub const CARRIED_TILE: (f32, f32) = (TILE.0 * 0.6, TILE.1 * 0.6);
const HEADER_BUTTONS_GAP: f32 = 8.0;
const SWATCH: f32 = 38.0;
const SWATCH_GAP: f32 = 12.0;
const SWATCH_RING: f32 = 2.0;
const SWATCHES_PER_LINE: usize = ((ROW_WIDTH + SWATCH_GAP) / (SWATCH + SWATCH_GAP)) as usize;
pub const ROW_BOTTOM: f32 = 20.0;
pub const NOT_IN_ROW: usize = usize::MAX;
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
const INK_DOTS_PER_HEIGHT: f32 = 7.0;
pub const INK_SHEET_PREVIEW: (f32, f32) = (320.0, 200.0);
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
    Pile {
        pool: String,
        name: String,
        pictures: usize,
    },
    FluidInk,
    SolarSystem,
}

#[derive(Clone, PartialEq)]
pub struct Tile {
    source: Source,
    look: Look,
    thumbnail: Option<PathBuf>,
    dark_thumbnail: Option<PathBuf>,
    removable: bool,
    swatches: Option<(Vec<[u8; 3]>, [u8; 3])>,
}

impl Tile {
    fn shown_by(selection: &Wallpaper, dark: bool) -> Option<Tile> {
        let solar = selection.solar().map(Tile::solar_system);
        solar
            .or_else(|| selection.ink().map(|ink| Tile::fluid_ink(ink, dark)))
            .or_else(|| selection.color.map(|color| Tile::color(color, false)))
            .or_else(|| selection.picture.as_deref().map(Tile::of))
    }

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
            swatches: None,
        }
    }

    fn fluid_ink(ink: &FluidInk, dark: bool) -> Tile {
        let existing = |dark| fluid_ink_thumbnail(ink, ink.dark(dark)).filter(|path| path.exists());
        Tile {
            source: Source::FluidInk,
            look: Look::Animated,
            thumbnail: existing(false),
            dark_thumbnail: existing(true),
            removable: false,
            swatches: (ink.palette == InkPalette::Custom && existing(dark).is_none())
                .then(|| custom_palette(ink, dark)),
        }
    }

    fn solar_system(solar: &SolarSystem) -> Tile {
        let existing =
            |dark| solar_system_thumbnail(solar, solar.dark(dark)).filter(|path| path.exists());
        Tile {
            source: Source::SolarSystem,
            look: Look::Animated,
            thumbnail: existing(false),
            dark_thumbnail: existing(true),
            removable: false,
            swatches: None,
        }
    }

    fn shuffle(pool: impl Into<String>) -> Tile {
        Tile {
            source: Source::Shuffle(pool.into()),
            look: Look::Still,
            thumbnail: None,
            dark_thumbnail: None,
            removable: false,
            swatches: None,
        }
    }

    fn pile(name: String, tiles: &[Tile]) -> Option<Tile> {
        let (first, pictures) = tiles.split_first()?;
        let Source::Shuffle(pool) = &first.source else {
            return None;
        };
        let front = pictures.first();
        Some(Tile {
            source: Source::Pile {
                pool: pool.clone(),
                name,
                pictures: pictures.len(),
            },
            look: Look::Still,
            thumbnail: front.and_then(|tile| tile.thumbnail.clone()),
            dark_thumbnail: front.and_then(|tile| tile.dark_thumbnail.clone()),
            removable: false,
            swatches: None,
        })
    }

    fn color(color: [u8; 3], removable: bool) -> Tile {
        Tile {
            source: Source::Color(color),
            look: Look::Still,
            thumbnail: None,
            dark_thumbnail: None,
            removable,
            swatches: None,
        }
    }

    fn remove(&self) {
        let removed = match &self.source {
            Source::Color(color) => Wallpaper::remove_custom_color(*color),
            Source::File(photo) => Wallpaper::remove_photo(photo),
            Source::Shuffle(_) | Source::Pile { .. } => Ok(()),
            Source::FluidInk | Source::SolarSystem => Ok(()),
        };
        if let Err(error) = removed {
            eprintln!("the wallpaper was not removed: {error}");
        }
    }

    pub fn name(&self) -> String {
        match &self.source {
            Source::File(file) => file
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Source::Color([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
            Source::Shuffle(_) => tr!("wallpaper-shuffle").to_owned(),
            Source::Pile { name, .. } => name.clone(),
            Source::FluidInk => tr!("wallpaper-fluid-ink").to_owned(),
            Source::SolarSystem => tr!("wallpaper-solar-system").to_owned(),
        }
    }

    fn store(&self, only: Option<String>) -> std::io::Result<()> {
        let stored = choose_on(only, |spot| match &self.source {
            Source::File(file) => Wallpaper::store_picture(spot, file),
            Source::Color(color) => Wallpaper::store_color(spot, *color, false),
            Source::Shuffle(pool) | Source::Pile { pool, .. } => {
                Wallpaper::store_shuffle(spot, pool)
            }
            Source::FluidInk => Wallpaper::store_fluid_ink(spot),
            Source::SolarSystem => Wallpaper::store_solar_system(spot),
        });
        saved("the wallpaper", stored)
    }

    fn glass(&self, dark: bool) -> Option<Picture> {
        match (self.still(dark), &self.source, &self.swatches) {
            (Some(still), ..) => Some(Picture::Png(std::fs::read(still).ok()?.into())),
            (_, Source::Color(_), _) | (_, _, Some(_)) => Some(Picture::Color(rgba(self.flat()))),
            _ => None,
        }
    }

    pub fn still(&self, dark: bool) -> Option<&PathBuf> {
        match dark {
            true => self.dark_thumbnail.as_ref().or(self.thumbnail.as_ref()),
            false => self.thumbnail.as_ref(),
        }
    }

    pub fn flat(&self) -> [u8; 3] {
        match (&self.source, &self.swatches) {
            (Source::Color(color), _) => *color,
            (_, Some((_, background))) => *background,
            _ => [0; 3],
        }
    }

    pub fn picture(&self, dark: bool, (width, height): (f32, f32)) -> Rect {
        let shown = self.still(dark);
        let tile = rect().width(Size::px(width)).height(Size::px(height));
        match self.source {
            Source::Color([red, green, blue]) => {
                tile.background(color(Rgba::rgba8(red, green, blue, 1.0)))
            }
            Source::Shuffle(_) => tile
                .background_style(ShapeStyle::Role(Role::SystemFill))
                .center()
                .child(Image::system(Symbol::Shuffle).size(ADD_SYMBOL)),
            _ => match &self.swatches {
                Some((inks, background)) => {
                    let dot = height / INK_DOTS_PER_HEIGHT;
                    let dots = inks.iter().map(|ink| {
                        rect()
                            .width(Size::px(dot))
                            .height(Size::px(dot))
                            .corner_radius(dot / 2.0)
                            .background(color(rgba(*ink)))
                            .into_element()
                    });
                    tile.background(color(rgba(*background))).center().child(
                        HStack::new()
                            .spacing(dot / 2.0)
                            .children(dots.collect::<Vec<Element>>()),
                    )
                }
                None => tile
                    .background_style(ShapeStyle::Role(Role::Separator))
                    .maybe_child(
                        shown.map(|path| Image::contents_of_file(path).frame(width, height)),
                    ),
            },
        }
    }
}

pub fn rgba([red, green, blue]: [u8; 3]) -> Rgba {
    Rgba::rgba8(red, green, blue, 1.0)
}

fn shown_name(shuffle: Option<&str>, tile: Option<&Tile>) -> String {
    shuffle
        .map(shuffle_name)
        .or(tile.map(Tile::name))
        .unwrap_or_default()
}

#[derive(Clone, PartialEq)]
pub struct Gallery {
    pub glasses: BTreeMap<String, Picture>,
    only: Option<String>,
    varied: bool,
    on_all_desktops: Option<bool>,
    same_on_lock: bool,
    selection: Wallpaper,
    chosen: Option<Tile>,
    animated: Vec<Tile>,
    pictures: Vec<Tile>,
    photos: Vec<Tile>,
    folders: Vec<(PathBuf, Vec<Tile>)>,
    collections: Vec<(Draft, Vec<Tile>)>,
    colors: Vec<Tile>,
    shaders: Vec<(PathBuf, Tile)>,
}

impl Gallery {
    fn load() -> Gallery {
        let spot = seen_spot();
        let selection = Wallpaper::load_on(&spot);
        let scheme_dark = config::appearance().scheme.is_dark();
        let dark = selection.dark(scheme_dark);
        let only = only_display();
        let chosen_spots = distinct_spots(only.as_deref());
        let glass = |spot: &WallpaperSpot| Some((spot.display.clone()?, preview_on(spot).glass?));
        let system: Vec<Tile> = system_wallpapers()
            .iter()
            .map(|file| Tile::of(file))
            .collect();
        let of_look = |look| -> Vec<Tile> {
            system
                .iter()
                .filter(|tile| tile.look == look)
                .cloned()
                .collect()
        };
        let mut animated: Vec<Tile> = [
            Tile::fluid_ink(&selection.fluid_ink, scheme_dark),
            Tile::solar_system(&selection.solar_system),
        ]
        .into_iter()
        .chain(of_look(Look::Animated))
        .chain(of_look(Look::Dynamic))
        .collect();
        let default = config::default_wallpaper().map(Source::File);
        animated.sort_by_key(|tile| Some(&tile.source) != default.as_ref());
        Gallery {
            glasses: seen_spots(None).iter().filter_map(glass).collect(),
            varied: chosen_spots.len() > 1,
            on_all_desktops: spot
                .desktop
                .map(|_| chosen_spots.iter().all(|spot| spot.desktop.is_none())),
            same_on_lock: !Wallpaper::has_own_on_lock(),
            only,
            chosen: Tile::shown_by(&selection, dark),
            animated,
            pictures: of_look(Look::Still)
                .into_iter()
                .chain(of_look(Look::Video))
                .collect(),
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
            shaders: shaders()
                .into_iter()
                .map(|file| (file.clone(), Tile::of(&file)))
                .collect(),
            selection,
        }
    }
}

pub fn use_gallery(chosen: Chosen) -> Gallery {
    use_shown(chosen, Gallery::load)
}

pub fn use_shown<T: PartialEq + Clone + 'static>(
    chosen: Chosen,
    load: impl Fn() -> T + 'static,
) -> T {
    let modified = |path: Option<PathBuf>| std::fs::metadata(path?).ok()?.modified().ok();
    let seen = move || {
        (
            modified(thumbnails_made_path()),
            modified(shaders_folder()),
            modified(wallpaper_miniature_path()),
            current_desktop(),
            displays(),
        )
    };
    let changes = || {
        let above = |path: Option<PathBuf>| Some(path?.parent()?.to_owned());
        let folders = [
            above(thumbnails_made_path()),
            shaders_folder(),
            above(current_desktop_path()),
        ];
        changes_in(folders.into_iter().flatten().collect())
    };
    let seen = use_awaited(changes, seen, seen);
    let shown = use_watched(
        || vec![domain_path("wallpaper"), domain_path("appearance")],
        move || {
            seen.read();
            chosen.only.read();
            chosen.display.read();
            chosen.aimed(&load)
        },
    );
    shown.read().clone()
}

#[derive(PartialEq)]
pub struct LockOptions;

impl Component for LockOptions {
    fn render(&self) -> impl IntoElement {
        use_lock_edited();
        let chosen = lock_chosen();
        let gallery = use_gallery(chosen);
        let form = options(&gallery, chosen, None, None);
        rect()
            .width(Size::fill())
            .maybe_child((!gallery.same_on_lock).then(|| embedded(form)))
    }
}

fn options(
    gallery: &Gallery,
    chosen: Chosen,
    carried: Option<Carried>,
    same_on_lock: Option<bool>,
) -> Form {
    let dark = gallery
        .selection
        .dark(config::appearance().scheme.is_dark());
    let header = Header {
        same_on_lock,
        varied: gallery.varied,
        on_all_desktops: gallery.on_all_desktops,
        chosen: gallery.chosen.clone(),
        display: chosen.display,
        shuffle: gallery.selection.shuffle.clone(),
        ink: gallery.selection.fluid_ink.clone(),
        solar: gallery.selection.solar_system.clone(),
        paused: gallery.selection.is_paused(),
        shuffle_every: gallery.selection.shuffle_every,
        appearance: gallery.selection.appearance,
        scale: gallery.selection.scale,
        crop: gallery.selection.crop,
        dark,
        effects: Effects {
            shader: gallery.selection.shader.clone(),
            weather: gallery.selection.weather().cloned().unwrap_or_default(),
            snow: gallery.selection.snow.clone(),
            rain: gallery.selection.rain.clone(),
            black_hole: gallery.selection.black_hole.clone(),
            options: gallery.selection.written_options(&gallery.selection.shader),
            files: gallery.shaders.clone(),
            ground: gallery.chosen.clone(),
            dark,
            display: chosen.display,
        },
    };
    let shuffle = gallery.selection.shuffle.clone().map(Source::Shuffle);
    let shown = gallery.chosen.as_ref().map(|tile| tile.source.clone());
    let source = shuffle.or(shown).filter(|_| !gallery.varied);
    let initial_color = gallery
        .selection
        .custom_colors
        .first()
        .copied()
        .or(gallery.selection.color)
        .unwrap_or_default();
    let editing = use_state(Draft::default);
    let presented = use_state(|| false);
    let opened = use_state(|| None::<String>);
    let row = |title: String, tiles: Vec<Tile>, adds_photos: bool, action: Option<RowAction>| {
        (adds_photos || !tiles.is_empty()).then(|| {
            Section::new().header(GalleryRow {
                title,
                tiles,
                chosen: source.clone(),
                adds_photos,
                action,
                editing,
                presented,
                opened,
                carried,
                dark,
            })
        })
    };
    let folders = gallery.folders.iter().map(|(folder, tiles)| {
        let name = folder.file_name().unwrap_or(folder.as_os_str());
        let action = RowAction::RemoveFolder(folder.clone());
        (name.to_string_lossy().into_owned(), tiles, action)
    });
    let collections = gallery.collections.iter().map(|(draft, tiles)| {
        let action = RowAction::Edit(draft.clone());
        (draft.collection.name.clone(), tiles, action)
    });
    let pools: Vec<_> = folders.chain(collections).collect();
    let piles = pools
        .iter()
        .filter_map(|(name, tiles, _)| Tile::pile(name.clone(), tiles));
    let (random, photos) = gallery
        .photos
        .split_at(usize::from(!gallery.photos.is_empty()));
    let photos = random.iter().cloned().chain(piles).chain(photos.to_vec());
    let photos = photos.collect();
    let open = pools
        .iter()
        .find(|(_, tiles, _)| match (tiles.first(), &*opened.read()) {
            (Some(first), Some(pool)) => first.source == Source::Shuffle(pool.clone()),
            _ => false,
        });
    let rows = [
        row(
            tr!("wallpaper-animated").to_owned(),
            gallery.animated.clone(),
            false,
            None,
        ),
        row(tr!("wallpaper-your-photos").to_owned(), photos, true, None),
        open.and_then(|(name, tiles, action)| {
            row(name.clone(), tiles.to_vec(), false, Some(action.clone()))
        }),
        row(
            tr!("wallpaper-pictures").to_owned(),
            gallery.pictures.clone(),
            false,
            None,
        ),
        Some(Section::new().header(ColorRow {
            swatches: gallery.colors.clone(),
            chosen: source.clone(),
            initial_color,
        })),
    ];
    rows.into_iter().flatten().fold(
        Form::new()
            .style(|style| FormStyle {
                header_padding: [0.0; 4],
                ..style
            })
            .section(Section::new().header(header)),
        Form::section,
    )
}

pub fn pane(
    gallery: &Gallery,
    screens: Vec<Screen>,
    chosen: Chosen,
    adjusted: State<Option<String>>,
) -> Pane {
    let (tile, over) = (use_state(|| None), use_state(|| None::<String>));
    let carried = Carried { tile, over };
    let form = options(
        gallery,
        chosen,
        (screens.len() > 1).then_some(carried),
        Some(gallery.same_on_lock),
    );
    let stage = Arrangement {
        screens,
        chosen: gallery.only.clone(),
        choose: Callback::new(move |wanted| chosen.only_on(wanted)),
        hint: match (&gallery.only, gallery.varied) {
            (Some(_), _) => HStack::new()
                .spacing(SPACE_1)
                .cross_align(Alignment::Center)
                .child(hint(tr!("wallpaper-changes-this")))
                .child(
                    Button::new(tr!("wallpaper-change-all"))
                        .style(|style| ButtonStyle {
                            font: SETTINGS.card_caption_font,
                            height: SETTINGS.card_caption_font.line_height as f32,
                            ..style.link()
                        })
                        .on_press(move |_| chosen.only_on(None)),
                )
                .into_element(),
            (None, true) => hint(tr!("wallpaper-changes-varied")).into_element(),
            (None, false) => hint(tr!("wallpaper-changes-all")).into_element(),
        },
        carried: Some(carried),
    };
    let form = form.pinned(Section::new().header(stage));
    [
        tr!("wallpaper-fluid-ink"),
        tr!("wallpaper-solar-system"),
        tr!("wallpaper-animated"),
        tr!("wallpaper-effects"),
        tr!("shader-snow"),
        tr!("shader-rain"),
        tr!("shader-black-hole"),
        tr!("shader-sun"),
        tr!("wallpaper-your-photos"),
        tr!("wallpaper-pictures"),
        tr!("wallpaper-colors"),
        tr!("wallpaper-shuffle"),
        tr!("wallpaper-appearance"),
        tr!("wallpaper-scale"),
        tr!("wallpaper-same-on-lock"),
    ]
    .into_iter()
    .fold(
        Pane::new("wallpaper", tr!("wallpaper"), Symbol::Flower, CYAN, form).toolbar(
            ToolbarItem::new(
                ToolbarItemPlacement::PrimaryAction,
                AdjustInDisplays {
                    only: gallery.only.clone(),
                    adjusted,
                },
            ),
        ),
        Pane::topic,
    )
}

#[derive(PartialEq)]
struct AdjustInDisplays {
    only: Option<String>,
    adjusted: State<Option<String>>,
}

impl Component for AdjustInDisplays {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        let (only, mut adjusted) = (self.only.clone(), self.adjusted);
        Button::new(tr!("wallpaper-adjust-displays")).on_press(move |_| {
            if only.is_some() {
                adjusted.set(only.clone());
            }
            if let Some(link) = link {
                link.open("displays");
            }
        })
    }
}

#[derive(PartialEq)]
struct Header {
    varied: bool,
    on_all_desktops: Option<bool>,
    same_on_lock: Option<bool>,
    display: State<Option<String>>,
    chosen: Option<Tile>,
    shuffle: Option<String>,
    ink: FluidInk,
    solar: SolarSystem,
    paused: bool,
    shuffle_every: ShuffleEvery,
    appearance: WallpaperAppearance,
    scale: WallpaperScale,
    crop: Option<[f32; 4]>,
    dark: bool,
    effects: Effects,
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
                    edit(|spot| Wallpaper::store_appearance(spot, APPEARANCES[index].1)),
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
                    edit(|spot| Wallpaper::store_scale(spot, SCALES[index].1)),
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
                    edit(|spot| Wallpaper::store_shuffle_every(spot, SHUFFLE_EVERY[index].1)),
                )
            },
        );
        let name = shown_name(self.shuffle.as_deref(), self.chosen.as_ref());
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
        if stills.is_empty() {
            framing_shown.set_if_modified(false);
        }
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
                        .disabled(stills.is_empty())
                        .on_press(move |_| framing_shown.set(true))
                }))
                .child(popup)
        };
        let shown = |source| {
            self.shuffle.is_none()
                && self
                    .chosen
                    .as_ref()
                    .is_some_and(|tile| tile.source == source)
        };
        let inked = shown(Source::FluidInk);
        let solar = shown(Source::SolarSystem);
        let moves = inked
            || solar
            || self.effects.shader != WallpaperShader::None
            || matches!(file, Some((Look::Video | Look::Animated, _)));
        let (paused, on_desktop) = (self.paused, self.same_on_lock.is_some());
        let name_row = |control: Option<Element>| {
            let (symbol, label) = match paused {
                true => (Symbol::Play, tr!("wallpaper-play")),
                false => (Symbol::Pause, tr!("wallpaper-pause")),
            };
            let play = IconButton::new(symbol, label).on_press(move |_| {
                let _ = saved(
                    "whether the wallpaper plays",
                    edit(|spot| Wallpaper::store_paused(spot, !paused)),
                );
            });
            Row::new(name.clone()).control(
                HStack::new()
                    .spacing(HEADER_BUTTONS_GAP)
                    .cross_align(Alignment::Center)
                    .maybe_child(moves.then_some(play))
                    .maybe_child((moves && on_desktop).then(|| {
                        IconButton::new(Symbol::SquareAndArrowDown, tr!("wallpaper-save"))
                            .on_press(|_| services::wallpaper::save_scene())
                    }))
                    .maybe_child(control),
            )
        };
        let rows = match framed {
            _ if self.varied => {
                vec![Row::new(tr!("wallpaper-varied")).detail(tr!("wallpaper-varied-detail"))]
            }
            _ if inked => vec![name_row(Some(
                InkButton {
                    options: self.ink.clone(),
                    display: self.display,
                }
                .into_element(),
            ))],
            _ if solar => vec![name_row(Some(
                SolarButton {
                    options: self.solar.clone(),
                    display: self.display,
                    dark: self.dark,
                }
                .into_element(),
            ))],
            _ if self.shuffle.is_some() => vec![name_row(Some(
                PopUpButton::new(tr!("wallpaper-change"), every)
                    .item(tr!("wallpaper-at-login"))
                    .item(tr!("wallpaper-hourly"))
                    .item(tr!("wallpaper-daily"))
                    .into_element(),
            ))],
            Some((Look::Dynamic, _)) => vec![
                name_row(Some(
                    PopUpButton::new(tr!("wallpaper-appearance"), appearance)
                        .item(tr!("wallpaper-automatic"))
                        .item(tr!("wallpaper-light"))
                        .item(tr!("wallpaper-dark"))
                        .into_element(),
                )),
                Row::new(tr!("wallpaper-scale")).control(scale_popup()),
            ],
            Some(_) => vec![name_row(Some(scale_popup().into_element()))],
            None => vec![name_row(None)],
        };
        let on_all_desktops = self
            .on_all_desktops
            .map(|on| Row::new(tr!("wallpaper-all-spaces")).control(AllDesktops { on }));
        let same_on_lock = self.same_on_lock.map(|same| {
            Row::new(tr!("wallpaper-same-on-lock"))
                .detail(match same {
                    true => tr!("wallpaper-same-on-lock-detail"),
                    false => tr!("wallpaper-own-on-lock-detail"),
                })
                .control(SameOnLock { same })
        });
        let crop = self.crop;
        let framed_name = self.chosen.as_ref().map(Tile::name).unwrap_or_default();
        VStack::new()
            .width(Size::fill())
            .spacing(HEADER_BUTTONS_GAP)
            .padding(Gaps::new(0.0, 0.0, ROW_BOTTOM, 0.0))
            .child(
                Form::new()
                    .style(|style| FormStyle {
                        padding: [0.0; 4],
                        ..style
                    })
                    .section(
                        rows.into_iter()
                            .chain(on_all_desktops)
                            .chain(same_on_lock)
                            .fold(Section::new(), Section::row),
                    ),
            )
            .child(HeaderButtons {
                effects: self.effects.clone(),
                on_desktop,
            })
            .sheet(framing_shown, move || {
                CropSheet {
                    name: framed_name.clone(),
                    stills: stills.clone(),
                    crop,
                    presented: framing_shown,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct HeaderButtons {
    effects: Effects,
    on_desktop: bool,
}

impl Component for HeaderButtons {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        HStack::new()
            .width(Size::fill())
            .main_align(Alignment::End)
            .spacing(HEADER_BUTTONS_GAP)
            .child(self.effects.clone())
            .maybe_child(self.on_desktop.then(|| {
                Button::new(tr!("wallpaper-screen-saver")).on_press(move |_| {
                    if let Some(link) = link {
                        link.open("energy");
                    }
                })
            }))
            .maybe_child(self.on_desktop.then_some(ClockButton))
    }
}

fn added(earlier: Option<[u8; 3]>, color: [u8; 3], kept: &[[u8; 3]]) -> Option<[u8; 3]> {
    (earlier == Some(color) || !kept.contains(&color)).then_some(color)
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
            SWATCH,
            ShapeStyle::Role(Role::SystemFill),
            Some(Symbol::Plus),
            false,
        )
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(tr!("wallpaper-custom-color"))
        .on_press(move |_| {
            let [red, green, blue] = initial;
            let added_by_panel = Cell::new(None);
            let target = edited();
            ColorPanel::show(Rgba::rgba8(red, green, blue, 1.0), move |chosen: Rgba| {
                if target.is_linked() {
                    return;
                }
                let [red, green, blue, _] = chosen.to_rgba8();
                let color = [red, green, blue];
                let kept = Wallpaper::load().custom_colors;
                let adds = added(added_by_panel.get(), color, &kept);
                if let Some(passed) = added_by_panel.replace(adds) {
                    let _ = Wallpaper::remove_custom_color(passed);
                }
                let _ = saved(
                    "the wallpaper color",
                    target.aimed(|| {
                        choose_on(only_display(), |spot| {
                            Wallpaper::store_color(spot, color, true)
                        })
                    }),
                );
            });
        });
        let swatches = self.swatches.iter().map(|tile| {
            let chosen = Some(&tile.source) == self.chosen.as_ref();
            let picked = tile.clone();
            let circle = match tile.source {
                Source::Color([red, green, blue]) => swatch(
                    SWATCH,
                    ShapeStyle::Color(Rgba::rgba8(red, green, blue, 1.0)),
                    None,
                    chosen,
                ),
                _ => swatch(
                    SWATCH,
                    ShapeStyle::Role(Role::SystemFill),
                    Some(Symbol::Shuffle),
                    chosen,
                ),
            };
            removable(tile, circle)
                .a11y_role(AccessibilityRole::RadioButton)
                .a11y_alt(tile.name())
                .on_press(move |_| {
                    let _ = picked.store(only_display());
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

pub fn swatch(size: f32, fill: ShapeStyle, symbol: Option<Symbol>, chosen: bool) -> Rect {
    let circle = rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(size / 2.0)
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

#[derive(Clone, Copy, PartialEq)]
pub struct Carried {
    pub tile: State<Option<(Tile, bool)>>,
    pub over: State<Option<String>>,
}

impl Carried {
    fn lifting(self, tile: &Tile, dark: bool, picture: Rect) -> Rect {
        let Carried {
            tile: mut held,
            mut over,
        } = self;
        let tile = tile.clone();
        picture.gesture(
            DragGesture::new()
                .on_changed(move |_: DragValue| {
                    if held.peek().is_none() {
                        held.set(Some((tile.clone(), dark)));
                    }
                })
                .on_ended(move |_: DragValue| {
                    let carried = held.take();
                    let display = over.take();
                    if let (Some((tile, _)), Some(display)) = (carried, display) {
                        let _ = tile.store(Some(display));
                    }
                }),
        )
    }
}

#[derive(PartialEq)]
struct AllDesktops {
    on: bool,
}

impl Component for AllDesktops {
    fn render(&self) -> impl IntoElement {
        let on = use_synced(self.on, |shared: bool| {
            let only = only_display();
            let spots = seen_spots(only.as_deref());
            let stored = spots.iter().try_for_each(|spot| match shared {
                true => Wallpaper::show_on_all_desktops(spot),
                false => Wallpaper::make_own(&WallpaperSpot {
                    desktop: spot.desktop,
                    display: spot.chosen().display.or(only.clone()),
                    on_lock: spot.on_lock,
                }),
            });
            saved("where the wallpaper shows", stored)
        });
        Switch::new(tr!("wallpaper-all-spaces"), on).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct SameOnLock {
    same: bool,
}

impl Component for SameOnLock {
    fn render(&self) -> impl IntoElement {
        let link = PageLink::current();
        let same = use_synced(self.same, |same: bool| {
            saved(
                "whether the lock screen has its own wallpaper",
                Wallpaper::store_own_on_lock(!same),
            )
        });
        let choose = (!self.same).then(|| {
            Button::new(tr!("wallpaper-choose-on-lock")).on_press(move |_| {
                show_wallpaper_chooser();
                if let Some(link) = link {
                    link.open(LOCK_SCREEN);
                }
            })
        });
        trailing(vec![
            rect().maybe_child(choose).into_element(),
            Switch::new(tr!("wallpaper-same-on-lock"), same)
                .size(ControlSize::Mini)
                .into_element(),
        ])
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
    opened: State<Option<String>>,
    carried: Option<Carried>,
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
        let opened = self.opened;
        let choice = use_synced(current, move |index: usize| match tiles.get(index) {
            Some(Tile {
                source: Source::Pile { pool, .. },
                ..
            }) => {
                let mut opened = opened;
                let closes = opened.peek().as_ref() == Some(pool);
                opened.set((!closes).then(|| pool.clone()));
                Err(std::io::ErrorKind::Interrupted.into())
            }
            Some(tile) => tile.store(only_display()),
            None => Ok(()),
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
            |cards, tile| {
                let picture = removable(tile, badged(tile, self.dark));
                let picture = match self.carried {
                    Some(carried) => carried.lifting(tile, self.dark, picture),
                    None => picture,
                };
                cards.option(tile.name(), picture)
            },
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

pub fn add_tile(title: &'static str, symbol: Symbol) -> VStack {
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
        _ if matches!(tile.source, Source::Pile { .. }) => Some(Symbol::Folder),
        Look::Still => None,
        Look::Dynamic => Some(Symbol::CircleHalf),
        Look::Video | Look::Animated => Some(Symbol::Play),
    };
    let count = match tile.source {
        Source::Pile { pictures, .. } => Some(pictures),
        _ => None,
    };
    tile.picture(dark, TILE).maybe_child(badge.map(|symbol| {
        HStack::new()
            .position(
                Position::new_absolute()
                    .left(BADGE_INSET)
                    .top(TILE.1 - BADGE - BADGE_INSET),
            )
            .width(Size::px(TILE.0 - 2.0 * BADGE_INSET))
            .height(Size::px(BADGE))
            .cross_align(Alignment::Center)
            .child(Image::system(symbol).size(BADGE).color(BADGE_INK))
            .child(Spacer::new())
            .maybe_child(count.map(|count| {
                Text::new(count.to_string())
                    .font(CAPTION)
                    .foreground_style(ShapeStyle::Color(BADGE_INK))
            }))
    }))
}

#[cfg(test)]
mod tests {
    use super::added;

    #[test]
    fn one_opening_of_the_color_panel_adds_one_color() {
        let mut kept = vec![[1, 1, 1]];
        let mut own = None;
        for color in [
            [2, 2, 2],
            [3, 3, 3],
            [3, 3, 3],
            [1, 1, 1],
            [4, 4, 4],
            [4, 4, 4],
            [5, 5, 5],
        ] {
            let adds = added(own, color, &kept);
            if let Some(passed) = std::mem::replace(&mut own, adds) {
                kept.retain(|kept| *kept != passed);
            }
            kept.retain(|kept| *kept != color);
            kept.insert(0, color);
        }
        assert_eq!(kept, [[5, 5, 5], [1, 1, 1]]);
    }
}
