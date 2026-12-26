use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use config::{BlackHole, HORIZONS, Sea};
use ctdesign::{LIST_GROUP, Rgba};
use freya_engine::prelude::{SkData, SkImage, raster_n32_premul};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use shaders::{Scene, Stage};
use torin::prelude::Gaps;

use crate::camera::{Still, pixels};
use crate::controls::{BLACK, WHITE, use_synced};
use crate::shaders::{DOCK, ground, over};
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile, rgba, swatch};

const PRESET_SWATCH: f32 = 18.0;
const PIXELS_PER_POINT: f32 = 2.0;
const FRAME: Duration = Duration::from_millis(33);
const LONGEST_STEP: Duration = Duration::from_millis(50);
const KEY_STEP: f32 = 0.02;
const HINT_SHADE: f32 = 0.55;
const ABOVE_THE_PICTURE: i16 = 8;

#[derive(Clone, PartialEq)]
pub struct SceneView {
    pub scene: Scene,
    pub moving: bool,
    pub size: (f32, f32),
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl SceneView {
    fn pixels(&self) -> (u32, u32) {
        let (width, height) = self.size;
        (
            (width * PIXELS_PER_POINT) as u32,
            (height * PIXELS_PER_POINT) as u32,
        )
    }

    fn wallpaper(&self) -> Still {
        let tile = self.ground.as_ref();
        tile.and_then(|tile| decoded(&std::fs::read(tile.still(self.dark)?).ok()?))
            .unwrap_or_else(|| {
                let [red, green, blue] = tile.map(Tile::flat).unwrap_or_default();
                Still {
                    width: 1,
                    height: 1,
                    pixels: vec![red, green, blue, 255].into(),
                }
            })
    }
}

fn decoded(picture: &[u8]) -> Option<Still> {
    let picture = SkImage::from_encoded(SkData::new_copy(picture))?;
    let mut surface = raster_n32_premul((picture.width(), picture.height()))?;
    surface.canvas().draw_image(&picture, (0.0, 0.0), None);
    pixels(&mut surface)
}

impl Component for SceneView {
    fn render_key(&self) -> DiffKey {
        let tile = self.ground.as_ref();
        DiffKey::from(&(
            tile.and_then(|tile| tile.still(self.dark)),
            tile.map(Tile::flat),
        ))
    }

    fn render(&self) -> impl IntoElement {
        let mut shown = use_state(|| None::<Bytes>);
        let mut asked = use_state(|| self.clone());
        let asking = use_hook(|| {
            let mut view = self.clone();
            let (asking, asks) = channel::<SceneView>();
            let (sender, mut pictures) = unbounded();
            std::thread::spawn(move || {
                let Still {
                    width,
                    height,
                    pixels,
                } = view.wallpaper();
                let made = Stage::new(&view.scene, view.pixels(), &pixels, (width, height));
                let Some(mut stage) = made else {
                    return;
                };
                let mut drawn = Instant::now();
                let mut delta = Duration::ZERO;
                while let Ok(picture) = stage.picture(delta.as_secs_f32()) {
                    if sender.unbounded_send(Bytes::from(picture)).is_err() {
                        return;
                    }
                    let asked = match view.moving {
                        true => asks.recv_timeout(FRAME.saturating_sub(drawn.elapsed())),
                        false => asks.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    if asked == Err(RecvTimeoutError::Disconnected) {
                        return;
                    }
                    if let Some(newest) = asks.try_iter().last().or(asked.ok()) {
                        stage.show(&newest.scene);
                        view = newest;
                    }
                    delta = match view.moving {
                        true => drawn.elapsed().min(LONGEST_STEP),
                        false => Duration::ZERO,
                    };
                    drawn = Instant::now();
                }
            });
            spawn(async move {
                while let Some(picture) = pictures.next().await {
                    shown.set(Some(picture));
                }
            });
            asking
        });
        if *asked.peek() != *self {
            asked.set(self.clone());
            let _ = asking.send(self.clone());
        }
        let ((width, height), (across, down)) = (self.size, self.pixels());
        let picture = shown.read().clone();
        rect().maybe_child(
            picture.map(|picture| Image::rgba(across, down, picture).frame(width, height)),
        )
    }
}

#[derive(PartialEq)]
pub struct ScenePreview {
    pub scene: Scene,
    pub hint: &'static str,
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl Component for ScenePreview {
    fn render(&self) -> impl IntoElement {
        let (place, limits) = placed(&self.scene);
        let scene = self.scene.clone();
        let mut place = use_synced(place, move |place: [f32; 2]| {
            store_place(&moved_to(&scene, place))
        });
        let mut dragged_from = use_state(|| None::<[f32; 2]>);
        let mut moved = use_state(|| false);
        let mut put = move |[across, down]: [f32; 2], by: [f32; 2]| {
            moved.set_if_modified(true);
            let [least, most] = limits;
            place.set([
                (across + by[0]).clamp(0.0, 1.0),
                (down + by[1]).clamp(least, most),
            ]);
        };
        let interaction = use_interaction();
        let hint = (!*moved.read()).then(|| {
            over(
                rect()
                    .width(Size::fill())
                    .cross_align(Alignment::Center)
                    .padding(SPACE_2)
                    .child(
                        rect()
                            .padding(Gaps::new_symmetric(SPACE_1, SPACE_2))
                            .corner_radius(LIST_GROUP.radius)
                            .background(color(Rgba {
                                a: HINT_SHADE,
                                ..BLACK
                            }))
                            .child(
                                Text::new(self.hint)
                                    .font(CAPTION)
                                    .foreground_style(ShapeStyle::Color(WHITE)),
                            ),
                    ),
            )
            .layer(ABOVE_THE_PICTURE)
        });
        let stage = ground(self.ground.as_ref(), self.dark, INK_SHEET_PREVIEW)
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .gesture(
                DragGesture::new()
                    .on_changed(move |value: DragValue| {
                        let started = *dragged_from.peek();
                        let from = started.unwrap_or(*place.peek());
                        dragged_from.set_if_modified(Some(from));
                        let (width, height) = INK_SHEET_PREVIEW;
                        let (across, down) = value.translation;
                        put(from, [across / width, down / height]);
                    })
                    .on_ended(move |_| dragged_from.set(None)),
            )
            .child(over(SceneView {
                scene: moved_to(&self.scene, *place.read()),
                moving: !*use_reduced_motion().read(),
                size: INK_SHEET_PREVIEW,
                ground: self.ground.clone(),
                dark: self.dark,
            }))
            .child(DOCK.shape().layer(ABOVE_THE_PICTURE))
            .maybe_child(hint);
        let focusable = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Image)
            .a11y_alt(self.hint)
            .on_key_down(move |event: Event<KeyboardEventData>| {
                let by = match event.key {
                    Key::Named(NamedKey::ArrowLeft) => [-KEY_STEP, 0.0],
                    Key::Named(NamedKey::ArrowRight) => [KEY_STEP, 0.0],
                    Key::Named(NamedKey::ArrowUp) => [0.0, -KEY_STEP],
                    Key::Named(NamedKey::ArrowDown) => [0.0, KEY_STEP],
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                let from = *place.peek();
                put(from, by);
            })
            .child(stage);
        interaction.focus_ring(focusable, LIST_GROUP.radius)
    }
}

fn placed(scene: &Scene) -> ([f32; 2], [f32; 2]) {
    match scene {
        Scene::BlackHole(hole) => (hole.place, [0.0, 1.0]),
        Scene::Sea(sea) => ([0.0, sea.horizon], [*HORIZONS.start(), *HORIZONS.end()]),
    }
}

fn moved_to(scene: &Scene, place: [f32; 2]) -> Scene {
    match scene {
        Scene::BlackHole(hole) => Scene::BlackHole(BlackHole {
            place,
            ..hole.clone()
        }),
        Scene::Sea(sea) => Scene::Sea(Sea {
            horizon: place[1],
            ..sea.clone()
        }),
    }
}

fn store_place(scene: &Scene) -> std::io::Result<()> {
    match scene {
        Scene::BlackHole(hole) => {
            crate::black_hole::store("place", hole.place.map(f64::from).to_vec())
        }
        Scene::Sea(sea) => crate::sea::store("horizon", f64::from(sea.horizon)),
    }
}

pub fn presets<const PRESETS: usize>(
    title: &'static str,
    presets: [([u8; 3], &'static str); PRESETS],
    mut chosen: State<Rgba>,
) -> Element {
    let shown = chosen.read().to_rgba8();
    let swatches = presets.into_iter().map(|(preset, name)| {
        let preset = rgba(preset);
        let current = preset.to_rgba8() == shown;
        swatch(PRESET_SWATCH, ShapeStyle::Color(preset), None, current)
            .a11y_role(AccessibilityRole::RadioButton)
            .a11y_alt(name)
            .on_press(move |_| chosen.set(preset))
            .into_element()
    });
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .children(swatches.collect::<Vec<_>>())
        .child(ColorPicker::new(title, chosen))
        .into_element()
}

pub fn use_preset(
    color: [u8; 3],
    store: impl Fn(Vec<i64>) -> std::io::Result<()> + 'static,
) -> State<Rgba> {
    use_synced(rgba(color), move |color: Rgba| {
        let [red, green, blue, _] = color.to_rgba8();
        store([red, green, blue].map(i64::from).to_vec())
    })
}
