use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use config::{BlackHole, HORIZONS, Sea};
use ctdesign::{LIST_GROUP, Rgba};
use freya_engine::prelude::{Paint, SkData, SkImage, SkRect, raster_n32_premul};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use shaders::{Scene, Stage};
use torin::prelude::Gaps;

use crate::camera::pixels;
use crate::controls::{BLACK, WHITE, use_synced};
use crate::shaders::{DOCK, ground, over};
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile, rgba, swatch};

const PRESET_SWATCH: f32 = 18.0;
const PIXELS_PER_POINT: f32 = 2.0;
const FRAME: Duration = Duration::from_millis(33);
const LONGEST_STEP: Duration = Duration::from_millis(50);
const KEY_STEP: f32 = 0.02;
const GRAB: f32 = 0.12;
const GRAB_GROWS: f32 = 0.3;
const BELOW_THE_HORIZON: f32 = 0.05;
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

    fn wallpaper(&self) -> Vec<u8> {
        let tile = self.ground.as_ref();
        let size = self.pixels();
        tile.and_then(|tile| filled(&std::fs::read(tile.still(self.dark)?).ok()?, size))
            .unwrap_or_else(|| {
                let [red, green, blue] = tile.map(Tile::flat).unwrap_or_default();
                [red, green, blue, 255].repeat((size.0 * size.1) as usize)
            })
    }
}

fn filled(picture: &[u8], (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let picture = SkImage::from_encoded(SkData::new_copy(picture))?;
    let mut surface = raster_n32_premul((width as i32, height as i32))?;
    let (across, down) = (picture.width() as f32, picture.height() as f32);
    let scale = (width as f32 / across).max(height as f32 / down);
    let (across, down) = (across * scale, down * scale);
    let area = SkRect::from_xywh(
        (width as f32 - across) / 2.0,
        (height as f32 - down) / 2.0,
        across,
        down,
    );
    surface
        .canvas()
        .draw_image_rect(&picture, None, area, &Paint::default());
    Some(pixels(&mut surface)?.pixels.to_vec())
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
                let made = Stage::new(&view.scene, view.pixels(), view.wallpaper());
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
        let in_the_sea = matches!(self.scene, Scene::Sea(..));
        let mut horizon = use_synced(horizon_of(&self.scene), |horizon: f32| {
            crate::sea::store("horizon", f64::from(horizon))
        });
        let mut hole = use_synced(hole_of(&self.scene), move |place: [f32; 2]| {
            let place = place.map(f64::from).to_vec();
            match in_the_sea {
                true => crate::sea::store("hole-place", place),
                false => crate::black_hole::store("place", place),
            }
        });
        let scene = moved_to(&self.scene, *horizon.read(), *hole.read());
        let mut dragged_from = use_state(|| None::<[f32; 2]>);
        let mut moved = use_state(|| false);
        let mut on_hole = use_state(|| !in_the_sea);
        let place_of = move |on_hole: bool| match on_hole {
            true => *hole.peek(),
            false => [0.0, *horizon.peek()],
        };
        let mut put = move |on_hole: bool, [across, down]: [f32; 2], by: [f32; 2]| {
            moved.set_if_modified(true);
            let down = down + by[1];
            if !on_hole {
                horizon.set(down.clamp(*HORIZONS.start(), *HORIZONS.end()));
                return;
            }
            let lowest = match in_the_sea {
                true => *horizon.peek() + BELOW_THE_HORIZON,
                false => 1.0,
            };
            hole.set([(across + by[0]).clamp(0.0, 1.0), down.clamp(0.0, lowest)]);
        };
        let grabbed = scene.clone();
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
                        let (width, height) = INK_SHEET_PREVIEW;
                        let (x, y) = value.start_location;
                        if started.is_none() {
                            on_hole.set(grabs_hole(&grabbed, [x / width, y / height]));
                        }
                        let on_hole = *on_hole.peek();
                        let from = started.unwrap_or_else(|| place_of(on_hole));
                        dragged_from.set_if_modified(Some(from));
                        let (across, down) = value.translation;
                        put(on_hole, from, [across / width, down / height]);
                    })
                    .on_ended(move |_| dragged_from.set(None)),
            )
            .child(over(SceneView {
                scene: scene.clone(),
                moving: !*use_reduced_motion().read(),
                size: INK_SHEET_PREVIEW,
                ground: self.ground.clone(),
                dark: self.dark,
            }))
            .child(DOCK.shape().layer(ABOVE_THE_PICTURE))
            .maybe_child(hint);
        let keyed = self.scene.clone();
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
                let on_hole = match &keyed {
                    Scene::BlackHole(_) => true,
                    Scene::Sea(sea, _) => {
                        sea.hole_moves() && event.modifiers.contains(Modifiers::SHIFT)
                    }
                };
                put(on_hole, place_of(on_hole), by);
            })
            .child(stage);
        interaction.focus_ring(focusable, LIST_GROUP.radius)
    }
}

fn horizon_of(scene: &Scene) -> f32 {
    match scene {
        Scene::BlackHole(_) => 1.0,
        Scene::Sea(sea, _) => sea.horizon,
    }
}

fn hole_of(scene: &Scene) -> [f32; 2] {
    match scene {
        Scene::BlackHole(hole) => hole.place,
        Scene::Sea(sea, _) => sea.hole_place,
    }
}

fn grabs_hole(scene: &Scene, [across, down]: [f32; 2]) -> bool {
    let Scene::Sea(sea, hole) = scene else {
        return true;
    };
    let (width, height) = INK_SHEET_PREVIEW;
    let away = ((across - sea.hole_place[0]) * width / height).hypot(down - sea.hole_place[1]);
    sea.hole_moves() && down < sea.horizon && away < GRAB + GRAB_GROWS * hole.size
}

fn moved_to(scene: &Scene, horizon: f32, place: [f32; 2]) -> Scene {
    match scene {
        Scene::BlackHole(hole) => Scene::BlackHole(BlackHole {
            place,
            ..hole.clone()
        }),
        Scene::Sea(sea, hole) => Scene::Sea(
            Sea {
                horizon,
                hole_place: place,
                ..sea.clone()
            },
            hole.clone(),
        ),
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
