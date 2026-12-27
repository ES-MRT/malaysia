use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::color_picker::{ColorPanel, ColorPicker};
use bk::menu::MenuItem;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use config::{
    COLLECTION_POOL, FOLDER_POOL, FluidInk, InkPalette, MOST_INKS, ShaderOptions, ShuffleEvery,
    SolarSystem, WALLPAPER_COLORS, Wallpaper, WallpaperAppearance, WallpaperScale, WallpaperShader,
    WallpaperSpot, current_desktop, current_desktop_path, display_identity, domain_path,
    fluid_ink_thumbnail, frame_path, is_shader, is_video, offers, shaders, shaders_folder,
    solar_system_thumbnail, system_wallpapers, thumbnail_path, thumbnails_made_path, wallpapers_in,
};
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use design::{
    FLUID_INK_DUSK, FLUID_INK_EMBER, FLUID_INK_LAGOON, FLUID_INK_NIGHT, FLUID_INK_ORCHARD,
    FLUID_INK_PAPER,
};
use services::poll::{changes_in, use_awaited};

use torin::prelude::{Content, Gaps, Position};

use crate::collection::{CollectionEditor, Draft};
use crate::controls::{CYAN, done_sheet, saved, symbol, trailing, use_synced};
use crate::crop::CropSheet;
use crate::displays::display_name;
use crate::localize::tr;
use crate::shaders::ShaderRow;
use crate::solar_system::{CustomizeButton, PlacePopup};

const ROW_TILES: usize = 5;
pub const GAP: f32 = 10.0;
const ROW_WIDTH: f32 = (SETTINGS.window_width - SETTINGS.sidebar_width) as f32
    - LIST_GROUP.padding[1]
    - LIST_GROUP.padding[3];
const TILE_WIDTH: f32 = (ROW_WIDTH - GAP * (ROW_TILES - 1) as f32) / ROW_TILES as f32;
pub const TILE: (f32, f32) = (TILE_WIDTH, TILE_WIDTH * 70.0 / 108.0);
const PREVIEW: (f32, f32) = (160.0, 100.0);
const HEADER_BUTTONS_GAP: f32 = 8.0;
const HEADER_INSETS: (f32, f32) = (5.0, 10.0);
const HEADER_SPACING: f32 = 17.0;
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
const INK_PALETTES: [(InkPalette, &str); 5] = [
    (InkPalette::Lagoon, "lagoon"),
    (InkPalette::Ember, "ember"),
    (InkPalette::Orchard, "orchard"),
    (InkPalette::Dusk, "dusk"),
    (InkPalette::Custom, "custom"),
];
const INK_DOTS_PER_HEIGHT: f32 = 7.0;
const INK_WELL_SHAPE: f32 = 1.5;
pub const INK_SHEET_PREVIEW: (f32, f32) = (PREVIEW.0 * 2.0, PREVIEW.1 * 2.0);
const INK_SHEET_HEIGHT: f32 = 384.0;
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
            Source::Shuffle(_) | Source::FluidInk | Source::SolarSystem => Ok(()),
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
            Source::FluidInk => tr!("wallpaper-fluid-ink").to_owned(),
            Source::SolarSystem => tr!("wallpaper-solar-system").to_owned(),
        }
    }

    fn store(&self) -> std::io::Result<()> {
        let edited = &edited_spot();
        let stored = match &self.source {
            Source::File(file) => Wallpaper::store_picture(edited, file),
            Source::Color(color) => Wallpaper::store_color(edited, *color, false),
            Source::Shuffle(pool) => Wallpaper::store_shuffle(edited, pool),
            Source::FluidInk => Wallpaper::store_fluid_ink(edited),
            Source::SolarSystem => Wallpaper::store_solar_system(edited),
        };
        saved("the wallpaper", stored)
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
            Source::File(_) | Source::FluidInk | Source::SolarSystem => match &self.swatches {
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

fn custom_palette(ink: &FluidInk, dark: bool) -> (Vec<[u8; 3]>, [u8; 3]) {
    let shown = |light: f32| (light.powf(1.0 / 2.2) * 255.0).round() as u8;
    let seed = match ink.palette {
        InkPalette::Lagoon | InkPalette::Custom => FLUID_INK_LAGOON,
        InkPalette::Ember => FLUID_INK_EMBER,
        InkPalette::Orchard => FLUID_INK_ORCHARD,
        InkPalette::Dusk => FLUID_INK_DUSK,
    };
    let inks = match ink.inks.is_empty() {
        true => seed
            .as_chunks()
            .0
            .iter()
            .map(|ink| ink.map(shown))
            .collect(),
        false => ink.inks.clone(),
    };
    let background = ink.background.unwrap_or_else(|| match dark {
        true => FLUID_INK_NIGHT.map(shown),
        false => FLUID_INK_PAPER.map(|part| (part * 255.0).round() as u8),
    });
    (inks, background)
}

fn store_custom(what: &str, inks: &[[u8; 3]], background: [u8; 3]) -> std::io::Result<()> {
    saved(
        what,
        Wallpaper::store_custom_inks(&edited_spot(), inks, background),
    )
}

#[derive(Clone, PartialEq)]
struct Gallery {
    spot: WallpaperSpot,
    chosen_spot: WallpaperSpot,
    displays: Vec<(String, String)>,
    selection: Wallpaper,
    dynamic: Vec<Tile>,
    animated: Vec<Tile>,
    pictures: Vec<Tile>,
    videos: Vec<Tile>,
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
        let dark = config::appearance().scheme.is_dark();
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
        Gallery {
            dynamic: of_look(Look::Dynamic),
            animated: [
                Tile::fluid_ink(&selection.fluid_ink, dark),
                Tile::solar_system(&selection.solar_system),
            ]
            .into_iter()
            .chain(of_look(Look::Animated))
            .collect(),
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
            shaders: shaders()
                .into_iter()
                .map(|file| (file.clone(), Tile::of(&file)))
                .collect(),
            chosen_spot: spot.chosen(),
            spot,
            displays: displays(),
            selection,
        }
    }

    fn source(&self) -> Option<Source> {
        let shuffle = self.selection.shuffle.clone().map(Source::Shuffle);
        shuffle.or_else(|| self.shown())
    }

    fn shown(&self) -> Option<Source> {
        let picture = self.selection.picture.clone().map(Source::File);
        let ink = self.selection.ink().map(|_| Source::FluidInk);
        let solar = self.selection.solar().map(|_| Source::SolarSystem);
        solar
            .or(ink)
            .or(self.selection.color.map(Source::Color))
            .or(picture)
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
    let modified = |path: Option<PathBuf>| std::fs::metadata(path?).ok()?.modified().ok();
    let seen = move || {
        (
            modified(thumbnails_made_path()),
            modified(shaders_folder()),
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
    let display = use_state(|| DISPLAY.with_borrow(Clone::clone));
    let gallery = use_watched(
        || {
            std::iter::once(domain_path("wallpaper"))
                .chain(current_desktop_path())
                .collect()
        },
        move || {
            seen.read();
            display.read();
            Gallery::load()
        },
    );
    let gallery = gallery.read().clone();
    let dark = gallery
        .selection
        .dark(config::appearance().scheme.is_dark());
    let header = Header {
        spot: gallery.spot.clone(),
        chosen_spot: gallery.chosen_spot.clone(),
        displays: gallery.displays.clone(),
        display,
        chosen: gallery.chosen().cloned(),
        shuffle: gallery.selection.shuffle.clone(),
        ink: gallery.selection.fluid_ink.clone(),
        solar: gallery.selection.solar_system.clone(),
        paused: gallery.selection.paused,
        overlaid: gallery.selection.shader != WallpaperShader::None,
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
        Some(Section::new().header(ShaderRow {
            shader: gallery.selection.shader.clone(),
            snow: gallery.selection.snow.clone(),
            rain: gallery.selection.rain.clone(),
            black_hole: gallery.selection.black_hole.clone(),
            options: match &gallery.selection.shader {
                WallpaperShader::File(file) => gallery.selection.file_options(file),
                _ => ShaderOptions::new(),
            },
            files: gallery.shaders.clone(),
            ground: gallery.chosen().cloned(),
            dark,
        })),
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
    [
        tr!("wallpaper-dynamic"),
        tr!("wallpaper-fluid-ink"),
        tr!("wallpaper-solar-system"),
        tr!("wallpaper-animated"),
        tr!("wallpaper-shaders"),
        tr!("shader-snow"),
        tr!("shader-rain"),
        tr!("shader-black-hole"),
        tr!("wallpaper-your-photos"),
        tr!("wallpaper-pictures"),
        tr!("wallpaper-videos"),
        tr!("wallpaper-colors"),
        tr!("wallpaper-shuffle"),
        tr!("wallpaper-appearance"),
        tr!("wallpaper-scale"),
    ]
    .into_iter()
    .fold(
        Pane::new("wallpaper", tr!("wallpaper"), Symbol::Flower, CYAN, form),
        Pane::topic,
    )
}

#[derive(PartialEq)]
struct Header {
    spot: WallpaperSpot,
    chosen_spot: WallpaperSpot,
    displays: Vec<(String, String)>,
    display: State<Option<String>>,
    chosen: Option<Tile>,
    shuffle: Option<String>,
    ink: FluidInk,
    solar: SolarSystem,
    paused: bool,
    overlaid: bool,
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
                    Wallpaper::store_appearance(&edited_spot(), APPEARANCES[index].1),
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
                    Wallpaper::store_scale(&edited_spot(), SCALES[index].1),
                )
            },
        );
        let playing = use_synced(!self.paused, |playing: bool| {
            saved(
                "whether the wallpaper plays",
                Wallpaper::store_paused(&edited_spot(), !playing),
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
                    Wallpaper::store_shuffle_every(&edited_spot(), SHUFFLE_EVERY[index].1),
                )
            },
        );
        let mut palette_shown = use_state(|| false);
        let (inks, background) = custom_palette(&self.ink, self.dark);
        let palette = use_synced(
            INK_PALETTES
                .iter()
                .position(|(palette, _)| *palette == self.ink.palette)
                .unwrap_or_default(),
            move |index: usize| match INK_PALETTES[index] {
                (InkPalette::Custom, _) => {
                    let mut presented = palette_shown;
                    presented.set(true);
                    store_custom("the ink palette", &inks, background)
                }
                (_, palette) => saved(
                    "the ink palette",
                    Wallpaper::store_ink_palette(&edited_spot(), palette),
                ),
            },
        );
        let swirl = use_synced(self.ink.swirl, |swirl: f32| {
            saved(
                "the ink swirl",
                Wallpaper::store_ink_swirl(&edited_spot(), swirl),
            )
        });
        let name = match &self.shuffle {
            Some(pool) => shuffle_name(pool),
            None => self.chosen.as_ref().map(Tile::name).unwrap_or_default(),
        };
        let only_on = |identity: &String| {
            let named = |(shown, _): &&(String, String)| shown == identity;
            let several = self.displays.len() > 1;
            let shown = self.displays.iter().find(named).filter(|_| several)?;
            Some(shown.1.clone())
        };
        let detail = match (
            self.chosen_spot.desktop,
            self.spot.display.as_ref().and_then(only_on),
        ) {
            (desktop, Some(display)) if self.chosen_spot.display.is_some() => match desktop {
                Some(desktop) => Some(tr!(
                    "wallpaper-only-on-both",
                    display = display,
                    desktop = desktop
                )),
                None => Some(tr!("wallpaper-only-on-display", display = display)),
            },
            (Some(desktop), _) => Some(tr!("wallpaper-only-on", desktop = desktop)),
            _ => None,
        };
        let name_row = match detail {
            Some(detail) => Row::new(name).detail(detail.to_owned()),
            None => Row::new(name),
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
        let shown = |source| {
            self.shuffle.is_none()
                && self
                    .chosen
                    .as_ref()
                    .is_some_and(|tile| tile.source == source)
        };
        let inked = shown(Source::FluidInk);
        let solar = shown(Source::SolarSystem);
        let mut rows = rows;
        if solar {
            let place = match following_display() {
                Some(display) => self.solar.on(&display).place,
                None => self.solar.place,
            };
            rows.extend([
                Row::new(tr!("solar-place")).control(PlacePopup(place)),
                Row::new(tr!("solar-options")).control(CustomizeButton {
                    options: self.solar.clone(),
                    display: self.display,
                    dark: self.dark,
                }),
            ]);
        }
        if inked {
            rows.push(
                Row::new(tr!("wallpaper-ink-palette")).control(
                    HStack::new()
                        .spacing(HEADER_BUTTONS_GAP)
                        .cross_align(Alignment::Center)
                        .maybe_child((self.ink.palette == InkPalette::Custom).then(|| {
                            Button::new(tr!("collection-edit"))
                                .style(ButtonStyle::borderless)
                                .on_press(move |_| palette_shown.set(true))
                        }))
                        .child(
                            PopUpButton::new(tr!("wallpaper-ink-palette"), palette)
                                .item(tr!("wallpaper-ink-lagoon"))
                                .item(tr!("wallpaper-ink-ember"))
                                .item(tr!("wallpaper-ink-orchard"))
                                .item(tr!("wallpaper-ink-dusk"))
                                .item(tr!("wallpaper-ink-custom")),
                        ),
                ),
            );
            rows.push(
                Row::new(tr!("wallpaper-ink-swirl"))
                    .control(Slider::new(tr!("wallpaper-ink-swirl"), swirl)),
            );
        }
        let moves = matches!(file, Some((Look::Video | Look::Animated, _)));
        if inked || solar || moves || self.overlaid {
            rows.push(
                Row::new(tr!("wallpaper-play"))
                    .control(Switch::new(tr!("wallpaper-play"), playing).size(ControlSize::Mini)),
            );
        }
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
        let (tile, ink, dark) = (self.chosen.clone(), self.ink.clone(), self.dark);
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
                                            .chain(self.sharing())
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
            .sheet(palette_shown, move || {
                InkSheet {
                    tile: tile.clone(),
                    ink: ink.clone(),
                    dark,
                    presented: palette_shown,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct InkSheet {
    tile: Option<Tile>,
    ink: FluidInk,
    dark: bool,
    presented: State<bool>,
}

impl Component for InkSheet {
    fn render(&self) -> impl IntoElement {
        let (inks, background) = custom_palette(&self.ink, self.dark);
        let ground = use_synced(rgba(background), {
            let inks = inks.clone();
            move |ground: Rgba| {
                let [red, green, blue, _] = ground.to_rgba8();
                store_custom("the ink background", &inks, [red, green, blue])
            }
        });
        let wells: [State<Rgba>; MOST_INKS] = std::array::from_fn(|index| {
            let inks = inks.clone();
            let shown = inks.get(index).or(inks.last()).copied().unwrap_or_default();
            use_synced(rgba(shown), move |ink: Rgba| {
                let [red, green, blue, _] = ink.to_rgba8();
                let mut inks = inks.clone();
                if let Some(changed) = inks.get_mut(index) {
                    *changed = [red, green, blue];
                }
                store_custom("the ink color", &inks, background)
            })
        });
        let preview = rect()
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .maybe_child(
                self.tile
                    .as_ref()
                    .map(|tile| tile.picture(self.dark, INK_SHEET_PREVIEW)),
            );
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(preview),
            )
            .row(
                Row::new(tr!("wallpaper-ink-background"))
                    .control(ColorPicker::new(tr!("wallpaper-ink-background"), ground)),
            )
            .row(
                Row::new(tr!("wallpaper-colors"))
                    .stacked()
                    .control(ink_wells(&inks, background, wells)),
            );
        rect()
            .height(Size::px(INK_SHEET_HEIGHT))
            .child(done_sheet(Form::new().section(section), self.presented))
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
            ColorPanel::show(Rgba::rgba8(red, green, blue, 1.0), move |chosen: Rgba| {
                let [red, green, blue, _] = chosen.to_rgba8();
                let color = [red, green, blue];
                let kept = Wallpaper::load().custom_colors;
                let adds = added(added_by_panel.get(), color, &kept);
                if let Some(passed) = added_by_panel.replace(adds) {
                    let _ = Wallpaper::remove_custom_color(passed);
                }
                let _ = saved(
                    "the wallpaper color",
                    Wallpaper::store_color(&edited_spot(), color, true),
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

thread_local! {
    static DISPLAY: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn displays() -> Vec<(String, String)> {
    let offered = offers();
    let mut named: Vec<(bool, String, String)> = offered
        .iter()
        .map(|(connector, offer)| {
            let name = display_name(&offered, connector);
            (!offer.main, display_identity(connector), name)
        })
        .collect();
    named.sort();
    let named = named.into_iter();
    named.map(|(_, identity, name)| (identity, name)).collect()
}

fn seen_spot() -> WallpaperSpot {
    let displays = displays();
    let wanted = DISPLAY.with_borrow(Clone::clone);
    let shown = displays
        .iter()
        .find(|(identity, _)| Some(identity) == wanted.as_ref())
        .or(displays.first());
    WallpaperSpot {
        desktop: current_desktop(),
        display: shown.map(|(identity, _)| identity.clone()),
    }
}

pub fn edited_spot() -> WallpaperSpot {
    seen_spot().chosen()
}

pub fn sharing_displays() -> Vec<(String, String)> {
    let seen = seen_spot();
    let edited = seen.chosen();
    let mut displays = displays();
    displays.retain(|(identity, _)| {
        let shown = WallpaperSpot {
            desktop: seen.desktop,
            display: Some(identity.clone()),
        };
        shown.chosen() == edited
    });
    displays
}

pub fn following_display() -> Option<String> {
    let first = sharing_displays().into_iter().next();
    let shown = seen_spot().display;
    shown.filter(|shown| first.is_some_and(|(first, _)| first != *shown))
}

impl Header {
    fn sharing(&self) -> Vec<Row> {
        let shared = |by, on| Shared {
            spot: self.spot.clone(),
            by,
            on,
        };
        let mut rows = Vec::new();
        if self.displays.len() > 1 {
            rows.push(Row::new(tr!("wallpaper-display")).control(DisplayPopup {
                displays: self.displays.clone(),
                shown: self.spot.display.clone(),
                display: self.display,
            }));
            let on = self.chosen_spot.display.is_none();
            rows.push(
                Row::new(tr!("wallpaper-all-displays")).control(shared(SharedBy::Displays, on)),
            );
        }
        if self.spot.desktop.is_some() {
            let on = self.chosen_spot.desktop.is_none();
            rows.push(
                Row::new(tr!("wallpaper-all-spaces")).control(shared(SharedBy::Desktops, on)),
            );
        }
        rows
    }
}

#[derive(PartialEq)]
pub struct DisplayPopup {
    pub displays: Vec<(String, String)>,
    pub shown: Option<String>,
    pub display: State<Option<String>>,
}

impl Component for DisplayPopup {
    fn render(&self) -> impl IntoElement {
        let shown = self
            .displays
            .iter()
            .position(|(identity, _)| Some(identity) == self.shown.as_ref())
            .unwrap_or_default();
        let (displays, display) = (self.displays.clone(), self.display);
        let shown = use_synced(shown, move |index: usize| {
            let wanted = displays.get(index).map(|(identity, _)| identity.clone());
            DISPLAY.replace(wanted.clone());
            let mut display = display;
            display.set(wanted);
            Ok(())
        });
        let popup = PopUpButton::new(tr!("wallpaper-display"), shown);
        let names = self.displays.iter().map(|(_, name)| name.clone());
        names.fold(popup, PopUpButton::item)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum SharedBy {
    Desktops,
    Displays,
}

#[derive(PartialEq)]
struct Shared {
    spot: WallpaperSpot,
    by: SharedBy,
    on: bool,
}

impl Component for Shared {
    fn render(&self) -> impl IntoElement {
        let (spot, by) = (self.spot.clone(), self.by);
        let on = use_synced(self.on, move |shared: bool| {
            let chosen = spot.chosen();
            let own = match by {
                SharedBy::Desktops => WallpaperSpot {
                    desktop: spot.desktop,
                    ..chosen
                },
                SharedBy::Displays => WallpaperSpot {
                    display: spot.display.clone(),
                    ..chosen
                },
            };
            let stored = match (shared, by) {
                (true, SharedBy::Desktops) => Wallpaper::show_on_all_desktops(&spot),
                (true, SharedBy::Displays) => Wallpaper::show_on_all_displays(&spot),
                (false, _) => Wallpaper::make_own(&own),
            };
            saved("where the wallpaper shows", stored)
        });
        let name = match self.by {
            SharedBy::Desktops => tr!("wallpaper-all-spaces"),
            SharedBy::Displays => tr!("wallpaper-all-displays"),
        };
        Switch::new(name, on).size(ControlSize::Mini)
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

fn ink_wells(inks: &[[u8; 3]], background: [u8; 3], wells: [State<Rgba>; MOST_INKS]) -> Element {
    let pickers = wells
        .into_iter()
        .take(inks.len())
        .enumerate()
        .map(|(index, well)| {
            let number = index + 1;
            ColorPicker::new(tr!("wallpaper-ink-color", number = number), well)
                .style(|style| ColorPickerStyle {
                    size: (style.size.1 * INK_WELL_SHAPE, style.size.1),
                    ..style
                })
                .into_element()
        });
    let resized = |symbol, label: &'static str, kept: Vec<[u8; 3]>| {
        IconButton::new(symbol, label)
            .on_press(move |_| {
                let _ = store_custom("the ink colors", &kept, background);
            })
            .into_element()
    };
    let more = (inks.len() < MOST_INKS).then(|| {
        let added = inks.iter().chain(inks.last()).copied().collect();
        resized(Symbol::Plus, tr!("wallpaper-ink-add-color"), added)
    });
    let fewer = (inks.len() > 1).then(|| {
        resized(
            Symbol::Minus,
            tr!("wallpaper-remove-color"),
            inks[..inks.len() - 1].to_vec(),
        )
    });
    trailing(pickers.chain(more).chain(fewer).collect()).into_element()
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
