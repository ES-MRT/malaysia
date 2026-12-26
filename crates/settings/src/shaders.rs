use std::path::{Path, PathBuf};

use bk::animation::use_reduced_motion;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use bk::choices::ChoiceCards;
use bk::menu::MenuItem;
use bk::prelude::*;
use bk::trash::trash_item;
use config::{BlackHole, SNOW, Sea, Snow as Options, SnowWeather, Wallpaper, WallpaperShader};
use ctdesign::{BUTTON, LIST_GROUP, SETTINGS};
use design::{SNOW_SHADE, SNOW_WHITE};
use freya_engine::prelude::{Color4f, Paint, SkRect};
use shaders::Scene;
use shaders::{CELL, Ledge, Snow};
use torin::prelude::{Content, Gaps, Position};

use crate::black_hole::BlackHoleSheet;
use crate::controls::{done_sheet, saved, use_synced};
use crate::localize::tr;
use crate::scene::SceneView;
use crate::sea::SeaSheet;
use crate::wallpaper::{
    GAP, INK_SHEET_PREVIEW, NOT_IN_ROW, ROW_BOTTOM, TILE, Tile, add_tile, edited_desktop,
};

const WEATHERS: [(SnowWeather, &str); 4] = [
    (SnowWeather::Changing, "changing"),
    (SnowWeather::Flurries, "flurries"),
    (SnowWeather::Snowfall, "snowfall"),
    (SnowWeather::Storm, "storm"),
];
const SHEET_HEIGHT: f32 = 481.0;
const PREVIEW_REDUCTION: f32 = 0.5;
const TILE_REDUCTION: f32 = 0.35;
const PREVIEW_PACE: f32 = 8.0;
const SETTLED_STEPS: usize = 300;
const SETTLED_STEP: f32 = 1.0 / 20.0;
const HALO: f32 = 1.5;
const HALO_OPACITY: f32 = 0.4;
const WINDOW: Place = Place {
    id: 1,
    left: 84.0,
    top: 58.0,
    width: 152.0,
    height: 88.0,
    radius: 7.0,
};
pub const DOCK: Place = Place {
    id: 2,
    left: 104.0,
    top: 176.0,
    width: 112.0,
    height: 18.0,
    radius: 6.0,
};

pub struct Place {
    id: u32,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
}

impl Place {
    fn ledge(&self) -> Ledge {
        Ledge {
            id: self.id,
            left: self.left / PREVIEW_REDUCTION,
            top: self.top / PREVIEW_REDUCTION,
            width: self.width / PREVIEW_REDUCTION,
            height: self.height / PREVIEW_REDUCTION,
        }
    }

    pub fn shape(&self) -> Rect {
        rect()
            .position(Position::new_absolute().left(self.left).top(self.top))
            .width(Size::px(self.width))
            .height(Size::px(self.height))
            .corner_radius(self.radius)
            .interactive(false)
            .background_style(ShapeStyle::Role(Role::WindowBackground))
    }
}

struct SnowScene {
    snow: Snow,
    reduction: f32,
    options: Options,
}

impl SnowScene {
    fn new(
        (width, height): (f32, f32),
        reduction: f32,
        options: &Options,
        places: &[Place],
    ) -> SnowScene {
        let size = [width / reduction, height / reduction];
        let mut snow = Snow::new(size, options, PREVIEW_PACE, 1);
        snow.follow(1, places.iter().map(Place::ledge));
        for _ in 0..SETTLED_STEPS {
            snow.step(options, SETTLED_STEP);
        }
        SnowScene {
            snow,
            reduction,
            options: options.clone(),
        }
    }
}

impl Drawing for SnowScene {
    fn draw(&mut self, context: &mut CanvasContext, delta: f32) {
        self.snow.step(&self.options, delta);
        let paint = |[red, green, blue]: [f32; 3], opacity| {
            let mut paint = Paint::new(Color4f::new(red, green, blue, opacity), None);
            paint.set_anti_alias(true);
            paint
        };
        let canvas = context.canvas;
        canvas.scale((self.reduction, self.reduction));
        for mark in self.snow.marks() {
            let center = (mark.center[0], mark.center[1]);
            let halo = paint(SNOW_SHADE, mark.opacity * HALO_OPACITY);
            canvas.draw_circle(center, mark.radius * HALO, &halo);
            canvas.draw_circle(center, mark.radius, &paint(SNOW_WHITE, mark.opacity));
        }
        let mut body = paint(SNOW_WHITE, 1.0);
        body.set_anti_alias(false);
        for drift in self.snow.drifts() {
            for (cell, height) in drift.heights.iter().enumerate() {
                let left = drift.ledge.left + cell as f32 * CELL;
                let top = drift.ledge.top - drift.surface(cell);
                canvas.draw_rect(SkRect::from_xywh(left, top, CELL, *height), &body);
            }
        }
    }
}

#[derive(PartialEq)]
struct SnowTile {
    options: Options,
}

impl Component for SnowTile {
    fn render(&self) -> impl IntoElement {
        let scene = use_drawing(|| SnowScene::new(TILE, TILE_REDUCTION, &self.options, &[]));
        AnimatedCanvas::new(scene).paused(true)
    }
}

#[derive(PartialEq)]
struct SnowPreview {
    options: Options,
    ground: Option<Tile>,
    dark: bool,
}

impl Component for SnowPreview {
    fn render(&self) -> impl IntoElement {
        let scene = use_drawing(|| {
            let places = [WINDOW, DOCK];
            SnowScene::new(INK_SHEET_PREVIEW, PREVIEW_REDUCTION, &self.options, &places)
        });
        scene.borrow_mut().options = self.options.clone();
        let (pointed, left) = (scene.clone(), scene.clone());
        ground(self.ground.as_ref(), self.dark, INK_SHEET_PREVIEW)
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .on_mouse_move(move |event: Event<MouseEventData>| {
                let at = event.element_location;
                let place = [at.x, at.y].map(|side| side as f32 / PREVIEW_REDUCTION);
                pointed.borrow_mut().snow.point_at(Some(place));
            })
            .on_pointer_leave(move |_| left.borrow_mut().snow.point_at(None))
            .child(over(
                AnimatedCanvas::new(scene).paused(*use_reduced_motion().read()),
            ))
            .child(WINDOW.shape())
            .child(DOCK.shape())
    }
}

pub fn ground(tile: Option<&Tile>, dark: bool, size: (f32, f32)) -> Rect {
    tile.map_or_else(
        || {
            rect()
                .width(Size::px(size.0))
                .height(Size::px(size.1))
                .background_style(ShapeStyle::Role(Role::Separator))
        },
        |tile| tile.picture(dark, size),
    )
}

pub fn over(drawn: impl IntoElement) -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::percent(100.0))
        .height(Size::percent(100.0))
        .interactive(false)
        .child(drawn)
}

fn choose(shader: &WallpaperShader) -> std::io::Result<()> {
    saved(
        "the wallpaper shader",
        Wallpaper::store_shader(edited_desktop(), shader),
    )
}

fn add(files: &[PathBuf]) {
    let added = files
        .iter()
        .map(|file| Wallpaper::add_shader(file))
        .collect::<std::io::Result<Vec<_>>>();
    let shown = added.and_then(|added| match added.first() {
        Some(first) => choose(&WallpaperShader::File(first.clone())),
        None => Ok(()),
    });
    if let Err(error) = shown {
        eprintln!("the shader was not added: {error}");
    }
}

fn remove(file: &Path, chosen: bool) {
    let removed = trash_item(file).and_then(|_| match chosen {
        true => choose(&WallpaperShader::None),
        false => Ok(()),
    });
    if let Err(error) = removed {
        eprintln!("the shader was not removed: {error}");
    }
}

#[derive(PartialEq)]
pub struct ShaderRow {
    pub shader: WallpaperShader,
    pub snow: Options,
    pub black_hole: BlackHole,
    pub sea: Sea,
    pub files: Vec<(PathBuf, Tile)>,
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl Component for ShaderRow {
    fn render(&self) -> impl IntoElement {
        let mut adding = use_state(|| false);
        let mut presented = use_state(|| false);
        let own = [
            WallpaperShader::None,
            WallpaperShader::Snow,
            WallpaperShader::BlackHole,
            WallpaperShader::Sea,
        ];
        let shaders: Vec<WallpaperShader> = own
            .into_iter()
            .chain(
                self.files
                    .iter()
                    .map(|(file, _)| WallpaperShader::File(file.clone())),
            )
            .collect();
        let current = shaders
            .iter()
            .position(|shader| *shader == self.shader)
            .unwrap_or(NOT_IN_ROW);
        let choice = use_synced(current, move |index: usize| {
            shaders.get(index).map_or(Ok(()), choose)
        });
        let snowing = SnowTile {
            options: Options {
                weather: SnowWeather::Snowfall,
                amount: 1.0,
                ..Options::default()
            },
        };
        let still = |scene| {
            over(SceneView {
                scene,
                moving: false,
                size: TILE,
                ground: self.ground.clone(),
                dark: self.dark,
            })
        };
        let plain = || ground(self.ground.as_ref(), self.dark, TILE);
        let cards = ChoiceCards::new(tr!("wallpaper-shaders"), choice)
            .style(|style| ChoiceCardsStyle {
                card_size: TILE,
                spacing: GAP,
                wraps: true,
                ..style
            })
            .width(Size::flex(1.0))
            .option(tr!("none"), plain())
            .option(tr!("shader-snow"), plain().child(over(snowing)))
            .option(
                tr!("shader-black-hole"),
                plain().child(still(Scene::BlackHole(self.black_hole.clone()))),
            )
            .option(
                tr!("shader-sea"),
                plain().child(still(Scene::Sea(self.sea.clone(), self.black_hole.clone()))),
            );
        let cards = self.files.iter().fold(cards, |cards, (file, tile)| {
            let chosen = self.shader == WallpaperShader::File(file.clone());
            let file = file.clone();
            let picture = tile.picture(self.dark, TILE).context_menu(
                vec![MenuItem::action("remove", tr!("shader-remove"))],
                move |_: String| remove(&file, chosen),
            );
            cards.option(tile.name(), picture)
        });
        let has_options = matches!(
            self.shader,
            WallpaperShader::Snow | WallpaperShader::BlackHole | WallpaperShader::Sea
        );
        let options = has_options.then(|| {
            Button::new(tr!("shader-options"))
                .style(ButtonStyle::borderless)
                .on_press(move |_| presented.set(true))
        });
        let (snow, black_hole, sea) =
            (self.snow.clone(), self.black_hole.clone(), self.sea.clone());
        let shader = self.shader.clone();
        let (tile, dark) = (self.ground.clone(), self.dark);
        VStack::new()
            .padding(Gaps::new(0.0, 0.0, ROW_BOTTOM, 0.0))
            .spacing(SETTINGS.card_gap as f32)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .height(Size::px(BUTTON.height))
                    .child(Text::new(tr!("wallpaper-shaders")).font(HEADLINE))
                    .child(rect().width(Size::flex(1.0)))
                    .maybe_child(options),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(GAP)
                    .cross_align(Alignment::Start)
                    .child(
                        add_tile(
                            tr!("shader-add"),
                            Symbol::ChevronLeftForwardSlashChevronRight,
                        )
                        .on_press(move |_| adding.set(true)),
                    )
                    .child(cards),
            )
            .file_importer(
                adding,
                vec![ContentType::extension("frag")],
                true,
                |chosen: Vec<PathBuf>| add(&chosen),
            )
            .sheet(presented, move || match shader {
                WallpaperShader::BlackHole => BlackHoleSheet {
                    options: black_hole.clone(),
                    ground: tile.clone(),
                    dark,
                    presented,
                }
                .into_element(),
                WallpaperShader::Sea => SeaSheet {
                    options: sea.clone(),
                    hole: black_hole.clone(),
                    ground: tile.clone(),
                    dark,
                    presented,
                }
                .into_element(),
                _ => SnowSheet {
                    options: snow.clone(),
                    ground: tile.clone(),
                    dark,
                    presented,
                }
                .into_element(),
            })
    }
}

#[derive(PartialEq)]
struct SnowSheet {
    options: Options,
    ground: Option<Tile>,
    dark: bool,
    presented: State<bool>,
}

fn store(key: &str, value: impl Into<config::StoredValue>) -> std::io::Result<()> {
    saved(
        "the snow",
        Wallpaper::store_shader_option(edited_desktop(), SNOW, key, value),
    )
}

impl Component for SnowSheet {
    fn render(&self) -> impl IntoElement {
        let weather = use_synced(
            WEATHERS
                .iter()
                .position(|(weather, _)| *weather == self.options.weather)
                .unwrap_or_default(),
            |index: usize| store("weather", WEATHERS[index].1),
        );
        let amount = use_synced(self.options.amount, |amount: f32| {
            store("amount", f64::from(amount))
        });
        let wind = use_synced(self.options.wind, |wind: f32| {
            store("wind", f64::from(wind))
        });
        let settles = use_synced(self.options.settles, |on: bool| store("settles", on));
        let with_windows = use_synced(self.options.with_windows, |on: bool| {
            store("with-windows", on)
        });
        let follows_pointer = use_synced(self.options.follows_pointer, |on: bool| {
            store("follows-pointer", on)
        });
        let slider =
            |title: &'static str, value| Row::new(title).control(Slider::new(title, value));
        let switch = |title: &'static str, value| {
            Row::new(title).control(Switch::new(title, value).size(ControlSize::Mini))
        };
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(SnowPreview {
                        options: self.options.clone(),
                        ground: self.ground.clone(),
                        dark: self.dark,
                    }),
            )
            .row(
                Row::new(tr!("snow-weather")).control(
                    PopUpButton::new(tr!("snow-weather"), weather)
                        .item(tr!("snow-changing"))
                        .item(tr!("snow-flurries"))
                        .item(tr!("snow-snowfall"))
                        .item(tr!("snow-storm")),
                ),
            )
            .row(slider(tr!("snow-amount"), amount))
            .row(slider(tr!("snow-wind"), wind))
            .row(switch(tr!("snow-settles"), settles))
            .row(
                Row::new(tr!("snow-with-windows")).control(
                    Switch::new(tr!("snow-with-windows"), with_windows)
                        .size(ControlSize::Mini)
                        .disabled(!*settles.read()),
                ),
            )
            .row(switch(tr!("snow-follows-pointer"), follows_pointer));
        rect()
            .height(Size::px(SHEET_HEIGHT))
            .child(done_sheet(Form::new().section(section), self.presented))
    }
}
