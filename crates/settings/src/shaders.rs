use std::path::{Path, PathBuf};

use bk::animation::use_reduced_motion;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use bk::choices::ChoiceCards;
use bk::menu::MenuItem;
use bk::prelude::*;
use bk::trash::trash_item;
use config::{
    BlackHole, Rain, RainWeather, SNOW, ShaderOptions, Snow as Options, SnowChanges, SnowDetail,
    SnowKind, SnowMelting, SnowWeather, Wallpaper, WallpaperShader,
};
use ctdesign::{BUTTON, LIST_GROUP, SETTINGS, SPACE_3, SPACE_4};
use design::{SNOW_SHADE, SNOW_WHITE};
use freya_engine::prelude::{Color4f, Paint, SkRect};
use shaders::{CELL, Frame, Snow, read_options};
use torin::prelude::{Content, Position};

use crate::black_hole::{BlackHoleSheet, BlackHoleView};
use crate::controls::{previewed_sheet, saved, use_synced};
use crate::live::Live;
use crate::localize::tr;
use crate::rain::{RainSheet, RainView};
use crate::shader_options::FileSheet;
use crate::spots::edit;
use crate::wallpaper::{GAP, INK_SHEET_PREVIEW, NOT_IN_ROW, ROW_WIDTH, TILE, Tile, add_tile};

const WEATHERS: [(SnowWeather, &str); 4] = [
    (SnowWeather::Changing, "changing"),
    (SnowWeather::Flurries, "flurries"),
    (SnowWeather::Snowfall, "snowfall"),
    (SnowWeather::Storm, "storm"),
];
pub const DETAILS: [(SnowDetail, &str); 4] = [
    (SnowDetail::Automatic, "automatic"),
    (SnowDetail::Low, "low"),
    (SnowDetail::Medium, "medium"),
    (SnowDetail::High, "high"),
];
const CHANGES: [(SnowChanges, &str); 3] = [
    (SnowChanges::Calm, "calm"),
    (SnowChanges::Normal, "normal"),
    (SnowChanges::Quick, "quick"),
];
const KINDS: [(SnowKind, &str); 3] = [
    (SnowKind::Dry, "dry"),
    (SnowKind::Normal, "normal"),
    (SnowKind::Wet, "wet"),
];
const MELTINGS: [(SnowMelting, &str); 3] = [
    (SnowMelting::Fast, "fast"),
    (SnowMelting::Slow, "slow"),
    (SnowMelting::Never, "never"),
];
pub const SHEET_HEIGHT: f32 = 580.0;
const PREVIEW_REDUCTION: f32 = 0.5;
const TILE_REDUCTION: f32 = 0.35;
const OWN_SHADERS: usize = 4;
const CARDS_PER_LINE: usize = 4;
const PREVIEW_PACE: f32 = 8.0;
const SETTLED_STEPS: usize = 300;
const SETTLED_STEP: f32 = 1.0 / 20.0;
const HALO: f32 = 1.5;
const HALO_OPACITY: f32 = 0.4;
pub const WINDOW: Place = Place {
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

#[derive(PartialEq)]
pub struct Place {
    id: u32,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
}

impl Place {
    pub fn frame(&self) -> Frame {
        Frame {
            id: self.id,
            area: [self.left, self.top, self.width, self.height]
                .map(|side| side / PREVIEW_REDUCTION),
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
        snow.follow(1, places.iter().map(|place| place.frame().ledge()));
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
        edit(|spot| Wallpaper::store_shader(spot, shader)),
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

#[derive(Clone, PartialEq)]
pub struct Effects {
    pub shader: WallpaperShader,
    pub snow: Options,
    pub rain: Rain,
    pub black_hole: BlackHole,
    pub options: ShaderOptions,
    pub files: Vec<(PathBuf, Tile)>,
    pub ground: Option<Tile>,
    pub dark: bool,
}

fn shader_name(shader: &WallpaperShader) -> Option<String> {
    Some(match shader {
        WallpaperShader::None => return None,
        WallpaperShader::Snow => tr!("shader-snow").to_owned(),
        WallpaperShader::Rain => tr!("shader-rain").to_owned(),
        WallpaperShader::BlackHole => tr!("shader-black-hole").to_owned(),
        WallpaperShader::File(file) => file.file_stem()?.to_string_lossy().into_owned(),
    })
}

fn has_options(shader: &WallpaperShader) -> bool {
    match shader {
        WallpaperShader::None => false,
        WallpaperShader::Snow | WallpaperShader::Rain | WallpaperShader::BlackHole => true,
        WallpaperShader::File(file) => !read_options(file).is_empty(),
    }
}

impl Component for Effects {
    fn render(&self) -> impl IntoElement {
        let mut shown = use_state(|| false);
        let adding = use_state(|| false);
        let presented = use_state(|| false);
        let title = match shader_name(&self.shader) {
            Some(name) => tr!("wallpaper-effect", name = name).to_owned(),
            None => tr!("wallpaper-effects-choose").to_owned(),
        };
        let lines = (OWN_SHADERS + self.files.len()).div_ceil(CARDS_PER_LINE) as f32;
        let caption =
            SETTINGS.card_caption_gap as f32 + SETTINGS.card_caption_font.line_height as f32;
        let height = 2.0 * SPACE_4
            + lines * (TILE.1 + caption)
            + (lines - 1.0) * GAP
            + SPACE_3
            + BUTTON.height;
        let mut effects = use_state(|| self.clone());
        effects.set_if_modified(self.clone());
        let cards = EffectCards {
            effects,
            shown,
            adding,
            presented,
        };
        let (snow, rain) = (self.snow.clone(), self.rain.clone());
        let black_hole = self.black_hole.clone();
        let (shader, stored) = (self.shader.clone(), self.options.clone());
        let (tile, dark) = (self.ground.clone(), self.dark);
        rect()
            .child(Button::new(title).on_press(move |_| shown.toggle()))
            .popover(shown, (ROW_WIDTH + 2.0 * SPACE_4, height), move || {
                cards.clone().into_element()
            })
            .file_importer(
                adding,
                vec![ContentType::extension("frag")],
                true,
                |chosen: Vec<PathBuf>| add(&chosen),
            )
            .sheet(presented, move || match &shader {
                WallpaperShader::File(file) => FileSheet {
                    file: file.clone(),
                    options: read_options(file),
                    stored: stored.clone(),
                    presented,
                }
                .into_element(),
                WallpaperShader::Rain => RainSheet {
                    options: rain.clone(),
                    ground: tile.clone(),
                    dark,
                    presented,
                }
                .into_element(),
                WallpaperShader::BlackHole => BlackHoleSheet {
                    options: black_hole.clone(),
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

#[derive(Clone, PartialEq)]
struct EffectCards {
    effects: State<Effects>,
    shown: State<bool>,
    adding: State<bool>,
    presented: State<bool>,
}

impl Component for EffectCards {
    fn render(&self) -> impl IntoElement {
        let Effects {
            shader,
            black_hole,
            files,
            ground: under,
            dark,
            ..
        } = &*self.effects.read();
        let (mut shown, mut adding, mut presented) = (self.shown, self.adding, self.presented);
        let own = [
            WallpaperShader::None,
            WallpaperShader::Snow,
            WallpaperShader::Rain,
            WallpaperShader::BlackHole,
        ];
        let added = files
            .iter()
            .map(|(file, _)| WallpaperShader::File(file.clone()));
        let shaders: Vec<WallpaperShader> = own.into_iter().chain(added).collect();
        let current = shaders
            .iter()
            .position(|known| known == shader)
            .unwrap_or(NOT_IN_ROW);
        let known = shaders.clone();
        let choice = use_synced(current, move |index: usize| {
            known.get(index).map_or(Ok(()), choose)
        });
        let chosen = shaders.get(*choice.read()).cloned().unwrap_or_default();
        let snowing = SnowTile {
            options: Options {
                weather: SnowWeather::Snowfall,
                amount: 1.0,
                ..Options::default()
            },
        };
        let raining = RainView {
            options: Rain {
                weather: RainWeather::Downpour,
                ..Rain::default()
            },
            places: &[],
            moving: false,
            size: TILE,
            ground: under.clone(),
            dark: *dark,
        };
        let bending = BlackHoleView {
            options: black_hole.clone(),
            moving: false,
            size: TILE,
            ground: under.clone(),
            dark: *dark,
        };
        let plain = || ground(under.as_ref(), *dark, TILE);
        let cards = ChoiceCards::new(tr!("wallpaper-effects"), choice)
            .style(|style| ChoiceCardsStyle {
                card_size: TILE,
                spacing: GAP,
                wraps: true,
                ..style
            })
            .width(Size::flex(1.0))
            .option(tr!("none"), plain())
            .option(tr!("shader-snow"), plain().child(over(snowing)))
            .option(tr!("shader-rain"), plain().child(over(Live(raining))))
            .option(tr!("shader-black-hole"), plain().child(over(Live(bending))));
        let cards = files.iter().fold(cards, |cards, (file, tile)| {
            let shows = chosen == WallpaperShader::File(file.clone());
            let file = file.clone();
            let picture = tile.picture(*dark, TILE).context_menu(
                vec![MenuItem::action("remove", tr!("shader-remove"))],
                move |_: String| remove(&file, shows),
            );
            cards.option(tile.name(), picture)
        });
        let options = Button::new(tr!("shader-options"))
            .disabled(!has_options(&chosen))
            .on_press(move |_| {
                shown.set(false);
                presented.set(true);
            });
        VStack::new()
            .padding(SPACE_4)
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .content(Content::flex())
                    .spacing(GAP)
                    .cross_align(Alignment::Start)
                    .child(
                        add_tile(tr!("shader-add"), Symbol::Plus).on_press(move |_| {
                            shown.set(false);
                            adding.set(true);
                        }),
                    )
                    .child(cards),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::End)
                    .child(options),
            )
    }
}

#[derive(PartialEq)]
struct SnowSheet {
    options: Options,
    ground: Option<Tile>,
    dark: bool,
    presented: State<bool>,
}

pub fn store_option(
    shader: &str,
    key: &str,
    value: impl Into<config::StoredValue>,
) -> std::io::Result<()> {
    let value = value.into();
    saved(
        "the shader's options",
        edit(|spot| Wallpaper::store_shader_option(spot, shader, key, value.clone())),
    )
}

fn store(key: &str, value: impl Into<config::StoredValue>) -> std::io::Result<()> {
    store_option(SNOW, key, value)
}

pub fn use_choice<T: PartialEq + 'static, const CHOICES: usize>(
    shader: &'static str,
    key: &'static str,
    choices: &'static [(T, &'static str); CHOICES],
    chosen: &T,
) -> State<usize> {
    let index = choices.iter().position(|(choice, _)| choice == chosen);
    use_synced(index.unwrap_or_default(), move |index: usize| {
        store_option(shader, key, choices[index].1)
    })
}

impl Component for SnowSheet {
    fn render(&self) -> impl IntoElement {
        let detail = use_choice(SNOW, "detail", &DETAILS, &self.options.detail);
        let weather = use_choice(SNOW, "weather", &WEATHERS, &self.options.weather);
        let changes = use_choice(SNOW, "changes", &CHANGES, &self.options.changes);
        let kind = use_choice(SNOW, "kind", &KINDS, &self.options.kind);
        let melting = use_choice(SNOW, "melting", &MELTINGS, &self.options.melting);
        let (least, most) = (self.options.least_amount, self.options.amount);
        let least_amount = use_synced(least, move |least: f32| {
            if least > most {
                store("amount", f64::from(least))?;
            }
            store("least-amount", f64::from(least))
        });
        let amount = use_synced(most, move |most: f32| {
            if most < least {
                store("least-amount", f64::from(most))?;
            }
            store("amount", f64::from(most))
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
        let changing = self.options.weather == SnowWeather::Changing;
        let section = Section::new()
            .row(
                Row::new(tr!("snow-detail")).control(
                    PopUpButton::new(tr!("snow-detail"), detail)
                        .item(tr!("automatic"))
                        .item(tr!("snow-detail-low"))
                        .item(tr!("snow-detail-medium"))
                        .item(tr!("snow-detail-high")),
                ),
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
            .row(
                Row::new(tr!("snow-changes")).control(
                    PopUpButton::new(tr!("snow-changes"), changes)
                        .item(tr!("snow-changes-calm"))
                        .item(tr!("snow-changes-normal"))
                        .item(tr!("snow-changes-quick"))
                        .disabled(!changing),
                ),
            )
            .row(slider(tr!("snow-least"), least_amount))
            .row(slider(tr!("snow-most"), amount))
            .row(slider(tr!("snow-wind"), wind))
            .row(
                Row::new(tr!("snow-kind")).control(
                    PopUpButton::new(tr!("snow-kind"), kind)
                        .item(tr!("snow-kind-dry"))
                        .item(tr!("snow-kind-normal"))
                        .item(tr!("snow-kind-wet")),
                ),
            )
            .row(
                Row::new(tr!("snow-melting")).control(
                    PopUpButton::new(tr!("snow-melting"), melting)
                        .item(tr!("snow-melting-fast"))
                        .item(tr!("snow-melting-slow"))
                        .item(tr!("snow-melting-never")),
                ),
            )
            .row(switch(tr!("snow-settles"), settles))
            .row(
                Row::new(tr!("snow-with-windows")).control(
                    Switch::new(tr!("snow-with-windows"), with_windows)
                        .size(ControlSize::Mini)
                        .disabled(!*settles.read()),
                ),
            )
            .row(switch(tr!("snow-follows-pointer"), follows_pointer));
        let preview = SnowPreview {
            options: self.options.clone(),
            ground: self.ground.clone(),
            dark: self.dark,
        };
        let form = Form::new().section(section);
        previewed_sheet(SHEET_HEIGHT, preview, form, self.presented)
    }
}
