use std::path::{Path, PathBuf};

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use malaysia_config::{
    Wallpaper, WallpaperAppearance, WallpaperScale, domain_path, is_video, system_wallpapers,
    thumbnail_path, thumbnails_made_path,
};

use torin::prelude::{Content, Position};

use crate::controls::{BLUE, use_synced};
use crate::localize::tr;

const TILE: (f32, f32) = (112.0, 70.0);
const PREVIEW: (f32, f32) = (160.0, 100.0);
const ROW_TILES: usize = 5;
const NOT_IN_ROW: usize = usize::MAX;
const BADGE: f32 = 11.0;
const BADGE_INSET: f32 = 5.0;
const BADGE_INK: Rgba = Rgba::rgba8(255, 255, 255, 1.0);
const ADD_SYMBOL: f32 = 22.0;
const SCALES: [(WallpaperScale, &str); 4] = [
    (WallpaperScale::Fill, "fill"),
    (WallpaperScale::Fit, "fit"),
    (WallpaperScale::Stretch, "stretch"),
    (WallpaperScale::Center, "center"),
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
}

#[derive(Clone, PartialEq)]
struct Tile {
    file: PathBuf,
    look: Look,
    thumbnail: Option<PathBuf>,
    dark_thumbnail: Option<PathBuf>,
}

impl Tile {
    fn of(file: &Path) -> Tile {
        let existing = |dark| thumbnail_path(file, dark).filter(|path| path.exists());
        let dark_thumbnail = existing(true);
        let look = match (is_video(file), dark_thumbnail.is_some()) {
            (true, _) => Look::Video,
            (false, true) => Look::Dynamic,
            (false, false) => Look::Still,
        };
        Tile {
            file: file.to_owned(),
            look,
            thumbnail: existing(false),
            dark_thumbnail,
        }
    }

    fn name(&self) -> String {
        self.file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn picture(&self, dark: bool, (width, height): (f32, f32)) -> Rect {
        let shown = match dark {
            true => self.dark_thumbnail.as_ref().or(self.thumbnail.as_ref()),
            false => self.thumbnail.as_ref(),
        };
        rect()
            .width(Size::px(width))
            .height(Size::px(height))
            .background_style(ShapeStyle::Role(Role::Separator))
            .maybe_child(shown.map(|path| Image::contents_of_file(path).frame(width, height)))
    }
}

#[derive(Clone, PartialEq)]
struct Gallery {
    selection: Wallpaper,
    dynamic: Vec<Tile>,
    pictures: Vec<Tile>,
    videos: Vec<Tile>,
    photos: Vec<Tile>,
}

impl Gallery {
    fn load() -> Gallery {
        let selection = Wallpaper::load();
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
            pictures: of_look(Look::Still),
            videos: of_look(Look::Video),
            photos: selection.photos.iter().map(|file| Tile::of(file)).collect(),
            selection,
        }
    }

    fn chosen(&self) -> Option<&Tile> {
        let picture = self.selection.picture.as_ref()?;
        [&self.dynamic, &self.photos, &self.pictures, &self.videos]
            .into_iter()
            .flatten()
            .find(|tile| tile.file == *picture)
    }
}

pub fn pane() -> Pane {
    let gallery = use_watched(
        || {
            std::iter::once(domain_path("wallpaper"))
                .chain(thumbnails_made_path())
                .collect()
        },
        Gallery::load,
    );
    let gallery = gallery.read().clone();
    let dark = malaysia_config::appearance().scheme.is_dark();
    let shown_dark = gallery.selection.dark(dark);
    let header = Header {
        chosen: gallery.chosen().cloned(),
        appearance: gallery.selection.appearance,
        scale: gallery.selection.scale,
        dark: shown_dark,
    };
    let picture = gallery.selection.picture.clone();
    let row = |title: &'static str, tiles: &Vec<Tile>, adds_photos: bool| {
        (adds_photos || !tiles.is_empty()).then(|| {
            Section::new().header(GalleryRow {
                title,
                tiles: tiles.clone(),
                picture: picture.clone(),
                adds_photos,
                dark,
            })
        })
    };
    let rows = [
        row(tr!("wallpaper-dynamic"), &gallery.dynamic, false),
        row(tr!("wallpaper-your-photos"), &gallery.photos, true),
        row(tr!("wallpaper-pictures"), &gallery.pictures, false),
        row(tr!("wallpaper-videos"), &gallery.videos, false),
    ];
    let form = rows.into_iter().flatten().fold(
        Form::new()
            .style(|style| FormStyle {
                header_padding: [0.0; 4],
                ..style
            })
            .section(Section::new().header(header)),
        Form::section,
    );
    Pane::new("wallpaper", tr!("wallpaper"), Symbol::Flower, BLUE, form)
}

#[derive(PartialEq)]
struct Header {
    chosen: Option<Tile>,
    appearance: WallpaperAppearance,
    scale: WallpaperScale,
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
                if let Err(error) = Wallpaper::store_appearance(APPEARANCES[index].1) {
                    eprintln!("the wallpaper appearance was not saved: {error}");
                }
            },
        );
        let scale = use_synced(
            SCALES
                .iter()
                .position(|(scale, _)| *scale == self.scale)
                .unwrap_or_default(),
            |index: usize| {
                if let Err(error) = Wallpaper::store_scale(SCALES[index].1) {
                    eprintln!("the wallpaper scale was not saved: {error}");
                }
            },
        );
        let name = self.chosen.as_ref().map(Tile::name).unwrap_or_default();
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
                .item(tr!("wallpaper-center")),
        };
        let row = match self.chosen {
            Some(_) => Row::new(name).control(popup),
            None => Row::new(name),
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
                            .section(Section::new().row(row)),
                    ),
            )
            .child(Divider::new())
    }
}

#[derive(PartialEq)]
struct GalleryRow {
    title: &'static str,
    tiles: Vec<Tile>,
    picture: Option<PathBuf>,
    adds_photos: bool,
    dark: bool,
}

impl Component for GalleryRow {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.title)
    }

    fn render(&self) -> impl IntoElement {
        let mut expanded = use_state(|| false);
        let tiles = self.tiles.clone();
        let current = tiles
            .iter()
            .position(|tile| Some(&tile.file) == self.picture.as_ref())
            .unwrap_or(NOT_IN_ROW);
        let choice = use_synced(current, move |index: usize| {
            if let Some(tile) = tiles.get(index)
                && let Err(error) = Wallpaper::store_picture(&tile.file)
            {
                eprintln!("the wallpaper was not saved: {error}");
            }
        });
        let room = ROW_TILES - usize::from(self.adds_photos);
        let shown = if *expanded.read() {
            self.tiles.len()
        } else {
            room
        };
        let cards = self.tiles.iter().take(shown).fold(
            ChoiceCards::new(self.title, choice)
                .style(|style| ChoiceCardsStyle {
                    card_size: TILE,
                    wraps: true,
                    ..style
                })
                .width(Size::flex(1.0)),
            |cards, tile| cards.option(tile.name(), badged(tile, self.dark)),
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
        let add = self.adds_photos.then_some(AddPhoto);
        VStack::new()
            .spacing(SETTINGS.card_gap as f32)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(Text::new(self.title).font(HEADLINE))
                    .child(rect().width(Size::flex(1.0)))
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

#[derive(PartialEq)]
struct AddPhoto;

impl Component for AddPhoto {
    fn render(&self) -> impl IntoElement {
        let mut adding = use_state(|| false);
        VStack::new()
            .spacing(SETTINGS.card_caption_gap as f32)
            .cross_align(Alignment::Center)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("wallpaper-add-photo"))
            .on_press(move |_| adding.set(true))
            .child(
                rect()
                    .width(Size::px(TILE.0))
                    .height(Size::px(TILE.1))
                    .corner_radius(SETTINGS.card_radius as f32)
                    .background_style(ShapeStyle::Role(Role::SystemFill))
                    .center()
                    .child(Image::system(Symbol::Photo).size(ADD_SYMBOL)),
            )
            .child(Text::new(tr!("wallpaper-add-photo")).font(SETTINGS.card_caption_font))
            .file_importer(adding, Vec::new(), true, |photos: Vec<PathBuf>| {
                if let Err(error) = Wallpaper::add_photos(&photos) {
                    eprintln!("the photos were not added: {error}");
                }
            })
    }
}

fn badged(tile: &Tile, dark: bool) -> Rect {
    let badge = match tile.look {
        Look::Still => None,
        Look::Dynamic => Some(Symbol::CircleHalf),
        Look::Video => Some(Symbol::Play),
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
