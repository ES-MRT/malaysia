use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use ctdesign::{LIST_GROUP, Rgba, SETTINGS};
use freya_engine::prelude::{SkData, SkImage, raster_n32_premul};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use malaysia_config::{BLACK_HOLE, Behind, BlackHole, StoredValue, Wallpaper};
use shaders::BlackHoleStage;
use torin::prelude::Gaps;

use crate::camera::{Still, pixels};
use crate::controls::{BLACK, WHITE, done_sheet, saved, use_synced};
use crate::localize::tr;
use crate::shaders::{DOCK, ground, over};
use crate::wallpaper::{INK_SHEET_PREVIEW, Tile, edited_desktop, rgba, swatch};

const BEHINDS: [(Behind, &str); 4] = [
    (Behind::Wallpaper, "wallpaper"),
    (Behind::Stars, "stars"),
    (Behind::Vortex, "vortex"),
    (Behind::Black, "black"),
];
const LIGHTS: [[u8; 3]; 5] = [
    [0xff, 0xcc, 0x99],
    [0xff, 0x73, 0x2e],
    [0x5c, 0xad, 0xff],
    [0xad, 0x66, 0xff],
    [0x4d, 0xff, 0xa8],
];
const LIGHT_SWATCH: f32 = 18.0;
const SHEET_HEIGHT: f32 = 555.0;
const PIXELS_PER_POINT: f32 = 2.0;
const FRAME: Duration = Duration::from_millis(33);
const LONGEST_STEP: Duration = Duration::from_millis(50);
const KEY_STEP: f32 = 0.02;
const HINT_SHADE: f32 = 0.55;
const ABOVE_THE_PICTURE: i16 = 8;

#[derive(Clone, PartialEq)]
pub struct BlackHoleView {
    pub options: BlackHole,
    pub moving: bool,
    pub size: (f32, f32),
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl BlackHoleView {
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

impl Component for BlackHoleView {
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
            let (asking, asks) = channel::<BlackHoleView>();
            let (sender, mut pictures) = unbounded();
            std::thread::spawn(move || {
                let Still {
                    width,
                    height,
                    pixels,
                } = view.wallpaper();
                let made =
                    BlackHoleStage::new(&view.options, view.pixels(), &pixels, (width, height));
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
                        stage.hole.options.clone_from(&newest.options);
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
struct BlackHolePreview {
    options: BlackHole,
    ground: Option<Tile>,
    dark: bool,
}

impl Component for BlackHolePreview {
    fn render(&self) -> impl IntoElement {
        let mut place = use_synced(self.options.place, |place: [f32; 2]| {
            store("place", place.map(f64::from).to_vec())
        });
        let mut dragged_from = use_state(|| None::<[f32; 2]>);
        let mut moved = use_state(|| false);
        let mut put = move |[across, down]: [f32; 2], by: [f32; 2]| {
            moved.set_if_modified(true);
            place.set([across + by[0], down + by[1]].map(|side| side.clamp(0.0, 1.0)));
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
                                Text::new(tr!("black-hole-drag"))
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
            .child(over(BlackHoleView {
                options: BlackHole {
                    place: *place.read(),
                    ..self.options.clone()
                },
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
            .a11y_alt(tr!("black-hole-drag"))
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

fn store(key: &str, value: impl Into<StoredValue>) -> std::io::Result<()> {
    saved(
        "the black hole",
        Wallpaper::store_shader_option(edited_desktop(), BLACK_HOLE, key, value),
    )
}

fn lights(mut light: State<Rgba>) -> Element {
    let names = [
        tr!("light-gargantua"),
        tr!("light-ember"),
        tr!("light-ice"),
        tr!("light-violet"),
        tr!("light-aurora"),
    ];
    let shown = light.read().to_rgba8();
    let swatches = LIGHTS.into_iter().zip(names).map(|(preset, name)| {
        let preset = rgba(preset);
        let chosen = preset.to_rgba8() == shown;
        swatch(LIGHT_SWATCH, ShapeStyle::Color(preset), None, chosen)
            .a11y_role(AccessibilityRole::RadioButton)
            .a11y_alt(name)
            .on_press(move |_| light.set(preset))
            .into_element()
    });
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .children(swatches.collect::<Vec<_>>())
        .child(ColorPicker::new(tr!("black-hole-light"), light))
        .into_element()
}

#[derive(PartialEq)]
pub struct BlackHoleSheet {
    pub options: BlackHole,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub presented: State<bool>,
}

impl Component for BlackHoleSheet {
    fn render(&self) -> impl IntoElement {
        let behind = use_synced(
            BEHINDS
                .iter()
                .position(|(behind, _)| *behind == self.options.behind)
                .unwrap_or_default(),
            |index: usize| store("behind", BEHINDS[index].1),
        );
        let light = use_synced(rgba(self.options.light), |light: Rgba| {
            let [red, green, blue, _] = light.to_rgba8();
            store("light", [red, green, blue].map(i64::from).to_vec())
        });
        let part = |key: &'static str, value: f32| {
            use_synced(value, move |value: f32| store(key, f64::from(value)))
        };
        let size = part("size", self.options.size);
        let bend = part("bend", self.options.bend);
        let tilt = part("tilt", self.options.tilt);
        let disc = part("disc", self.options.disc);
        let brightness = part("brightness", self.options.brightness);
        let beamed = use_synced(self.options.beamed, |on: bool| store("beamed", on));
        let bends = matches!(self.options.behind, Behind::Wallpaper | Behind::Stars);
        let slider = |title: &'static str, value, enabled: bool| {
            Row::new(title).control(Slider::new(title, value).disabled(!enabled))
        };
        let section = Section::new()
            .illustration(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(BlackHolePreview {
                        options: self.options.clone(),
                        ground: self.ground.clone(),
                        dark: self.dark,
                    }),
            )
            .row(
                Row::new(tr!("black-hole-behind")).control(
                    PopUpButton::new(tr!("black-hole-behind"), behind)
                        .item(tr!("behind-wallpaper"))
                        .item(tr!("behind-stars"))
                        .item(tr!("behind-vortex"))
                        .item(tr!("behind-black")),
                ),
            )
            .row(Row::new(tr!("black-hole-light")).control(lights(light)))
            .row(slider(tr!("black-hole-size"), size, true))
            .row(slider(tr!("black-hole-bend"), bend, bends))
            .row(slider(tr!("black-hole-tilt"), tilt, true))
            .row(slider(tr!("black-hole-disc"), disc, true))
            .row(slider(tr!("black-hole-brightness"), brightness, true))
            .row(
                Row::new(tr!("black-hole-beamed"))
                    .control(Switch::new(tr!("black-hole-beamed"), beamed).size(ControlSize::Mini)),
            );
        rect()
            .height(Size::px(SHEET_HEIGHT))
            .child(done_sheet(Form::new().section(section), self.presented))
    }
}
