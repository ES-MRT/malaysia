use bk::animation::use_reduced_motion;
use bk::buttons::MenuButton;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::menu::MenuItem;
use bk::prelude::*;
use config::{
    SOLAR_LOOK, SOLAR_SPEEDS, SOLAR_VIEW, SOLAR_ZOOM, SolarCamera, SolarEvent, SolarNames,
    SolarOrbits, SolarPalette, SolarPlace, SolarScenes, SolarSystem, Wallpaper,
};
use ctdesign::{LIST_GROUP, Rgba, SETTINGS, SPACE_2};
use design::SOLAR_SYSTEM_ORBITS;
use serde::Serialize;
use shaders::SolarStage;
use torin::prelude::Content;

use crate::controls::{done, embedded, saved, trailing, use_synced};
use crate::live::{Live, Stage};
use crate::localize::tr;
use crate::wallpaper::{
    DisplayPopup, INK_SHEET_PREVIEW, edited_spot, following_display, rgba, sharing_displays,
};

const SHEET_HEIGHT: f32 = 600.0;
const ZOOM_WIDTH: f32 = 130.0;
const PLANETS: usize = 8;
const TURN_PER_POINT: f32 = 0.012;
const TILT_PER_POINT: f32 = -0.01;
const KEY_POINTS: f32 = 8.0;
const FARTHEST_TURN: f32 = 3.2;
const FARTHEST_TILT: f32 = 1.0;

#[derive(Clone, PartialEq)]
struct SolarView {
    options: SolarSystem,
    launched: (u32, Option<SolarEvent>),
    dark: bool,
    moving: bool,
}

impl Stage for SolarView {
    type Drawing = (SolarStage, u32);

    fn open(&self) -> Option<Self::Drawing> {
        let stage = SolarStage::preview(&self.options, self.dark, self.pixels())?;
        Some((stage, self.launched.0))
    }

    fn follow(&self, (stage, launches): &mut Self::Drawing) {
        stage.show(&self.options, self.dark);
        let (count, event) = self.launched;
        if let Some(event) = event.filter(|_| *launches != count) {
            *launches = count;
            stage.solar.universe.launch(event);
        }
    }

    fn picture((stage, _): &mut Self::Drawing, delta: f32) -> Option<Vec<u8>> {
        stage.solar.universe.set_still(delta == 0.0);
        stage.picture(delta.into()).ok()
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        INK_SHEET_PREVIEW
    }

    fn key(&self) -> DiffKey {
        DiffKey::None
    }
}

fn store(key: &str, value: impl Serialize) -> std::io::Result<()> {
    saved(
        "the Solar System",
        Wallpaper::store_solar_option(&edited_spot(), following_display().as_deref(), key, value),
    )
}

fn places() -> [(SolarPlace, &'static str); 13] {
    [
        (SolarPlace::WholeSystem, tr!("solar-whole-system")),
        (SolarPlace::Sun, tr!("solar-sun")),
        (SolarPlace::Mercury, tr!("solar-mercury")),
        (SolarPlace::Venus, tr!("solar-venus")),
        (SolarPlace::Earth, tr!("solar-earth")),
        (SolarPlace::Mars, tr!("solar-mars")),
        (SolarPlace::Jupiter, tr!("solar-jupiter")),
        (SolarPlace::Saturn, tr!("solar-saturn")),
        (SolarPlace::Uranus, tr!("solar-uranus")),
        (SolarPlace::Neptune, tr!("solar-neptune")),
        (SolarPlace::Moon, tr!("solar-moon")),
        (SolarPlace::FromTheMoon, tr!("solar-from-the-moon")),
        (SolarPlace::AsteroidBelt, tr!("solar-asteroid-belt")),
    ]
}

fn events() -> [(SolarEvent, &'static str); 18] {
    [
        (SolarEvent::Comet, tr!("solar-comet")),
        (SolarEvent::Wormhole, tr!("solar-wormhole")),
        (SolarEvent::Eye, tr!("solar-eye")),
        (SolarEvent::CosmicHorror, tr!("solar-cosmic-horror")),
        (SolarEvent::StarOfBethlehem, tr!("solar-star-of-bethlehem")),
        (SolarEvent::Magi, tr!("solar-magi")),
        (SolarEvent::LadyOfTheSun, tr!("solar-lady-of-the-sun")),
        (SolarEvent::Nova, tr!("solar-nova")),
        (SolarEvent::Lightning, tr!("solar-lightning")),
        (SolarEvent::Flare, tr!("solar-flare")),
        (SolarEvent::ManholeCover, tr!("solar-manhole-cover")),
        (SolarEvent::Mug, tr!("solar-mug")),
        (SolarEvent::Probe, tr!("solar-probe")),
        (SolarEvent::KryptonianShip, tr!("solar-kryptonian-ship")),
        (SolarEvent::SaiyanPod, tr!("solar-saiyan-pod")),
        (SolarEvent::Constellation, tr!("solar-constellation")),
        (SolarEvent::Incursion, tr!("solar-incursion")),
        (SolarEvent::MadeInHeaven, tr!("solar-made-in-heaven")),
    ]
}

fn popup<T: Copy + PartialEq + Serialize + 'static>(
    title: &'static str,
    key: &'static str,
    choices: impl Into<Vec<(T, &'static str)>>,
    current: T,
) -> PopUpButton {
    let choices = choices.into();
    let names: Vec<&'static str> = choices.iter().map(|(_, name)| *name).collect();
    let chosen = choices
        .iter()
        .position(|(choice, _)| *choice == current)
        .unwrap_or_default();
    let chosen = use_synced(chosen, move |index: usize| store(key, choices[index].0));
    names
        .into_iter()
        .fold(PopUpButton::new(title, chosen), PopUpButton::item)
}

fn switch(title: &'static str, key: &'static str, on: bool) -> Row {
    let on = use_synced(on, move |on: bool| store(key, on));
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

#[derive(PartialEq)]
pub struct PlacePopup(pub SolarPlace);

impl Component for PlacePopup {
    fn render(&self) -> impl IntoElement {
        popup(tr!("solar-place"), "place", places(), self.0)
    }
}

#[derive(PartialEq)]
pub struct CustomizeButton {
    pub options: SolarSystem,
    pub display: State<Option<String>>,
    pub dark: bool,
}

impl Component for CustomizeButton {
    fn render(&self) -> impl IntoElement {
        let mut presented = use_state(|| false);
        let (options, display, dark) = (self.options.clone(), self.display, self.dark);
        HStack::new()
            .child(Button::new(tr!("solar-customize")).on_press(move |_| presented.set(true)))
            .sheet(presented, move || {
                SolarSheet {
                    options: options.clone(),
                    display,
                    dark,
                    presented,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct SolarPreview {
    options: SolarSystem,
    launched: State<(u32, Option<SolarEvent>)>,
    dark: bool,
}

impl Component for SolarPreview {
    fn render(&self) -> impl IntoElement {
        let mut aim = use_synced(
            [self.options.turn, self.options.tilt],
            |[turn, tilt]: [f32; 2]| store("turn", turn).and_then(|()| store("tilt", tilt)),
        );
        let mut dragged_from = use_state(|| None::<[f32; 2]>);
        let mut move_by = move |[turn, tilt]: [f32; 2], (across, down): (f32, f32)| {
            aim.set([
                (turn + across * TURN_PER_POINT).clamp(-FARTHEST_TURN, FARTHEST_TURN),
                (tilt + down * TILT_PER_POINT).clamp(-FARTHEST_TILT, FARTHEST_TILT),
            ]);
        };
        let interaction = use_interaction();
        let [turn, tilt] = *aim.read();
        let stage = rect()
            .width(Size::px(INK_SHEET_PREVIEW.0))
            .height(Size::px(INK_SHEET_PREVIEW.1))
            .corner_radius(LIST_GROUP.radius)
            .overflow(Overflow::Clip)
            .background_style(ShapeStyle::Role(Role::Separator))
            .gesture(
                DragGesture::new()
                    .on_changed(move |value: DragValue| {
                        let started = *dragged_from.peek();
                        let from = started.unwrap_or(*aim.peek());
                        dragged_from.set_if_modified(Some(from));
                        move_by(from, value.translation);
                    })
                    .on_ended(move |_| dragged_from.set(None)),
            )
            .child(Live(SolarView {
                options: SolarSystem {
                    turn,
                    tilt,
                    ..self.options.clone()
                },
                launched: *self.launched.read(),
                dark: self.dark,
                moving: !*use_reduced_motion().read(),
            }));
        let focusable = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Image)
            .a11y_alt(tr!("solar-drag"))
            .on_key_down(move |event: Event<KeyboardEventData>| {
                let by = match event.key {
                    Key::Named(NamedKey::ArrowLeft) => (-KEY_POINTS, 0.0),
                    Key::Named(NamedKey::ArrowRight) => (KEY_POINTS, 0.0),
                    Key::Named(NamedKey::ArrowUp) => (0.0, -KEY_POINTS),
                    Key::Named(NamedKey::ArrowDown) => (0.0, KEY_POINTS),
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                let from = *aim.peek();
                move_by(from, by);
            })
            .child(stage);
        interaction.focus_ring(focusable, LIST_GROUP.radius)
    }
}

#[derive(PartialEq)]
struct SharedOptions {
    title: &'static str,
    options: &'static [&'static str],
    shared: bool,
}

impl Component for SharedOptions {
    fn render(&self) -> impl IntoElement {
        let options = self.options;
        let shared = use_synced(self.shared, move |shared: bool| match following_display() {
            Some(display) => saved(
                "the Solar System of a display",
                Wallpaper::store_solar_own(&edited_spot(), &display, options, !shared),
            ),
            None => Ok(()),
        });
        Switch::new(self.title, shared).size(ControlSize::Mini)
    }
}

fn planet_colors(options: &SolarSystem) -> [[u8; 3]; PLANETS] {
    std::array::from_fn(|index| {
        let world = index + 1;
        options.orbit_color(world).unwrap_or_else(|| {
            std::array::from_fn(|part| {
                (SOLAR_SYSTEM_ORBITS[world * 3 + part] * 255.0).round() as u8
            })
        })
    })
}

fn orbit_wells(options: &SolarSystem) -> [Element; 2] {
    let colors = planet_colors(options);
    let mut wells: Vec<Element> = Vec::from_iter((0..PLANETS).map(|index| {
        let well = use_synced(rgba(colors[index]), move |chosen: Rgba| {
            let [red, green, blue, _] = chosen.to_rgba8();
            let mut colors = colors;
            colors[index] = [red, green, blue];
            store("orbit-colors", colors)
        });
        ColorPicker::new(places()[index + 2].1, well)
            .style(|style| ColorPickerStyle {
                size: (style.size.1, style.size.1),
                ..style
            })
            .into_element()
    }));
    let outer = wells.split_off(PLANETS / 2);
    [wells, outer].map(|wells| trailing(wells).into_element())
}

#[derive(PartialEq)]
struct SolarSheet {
    options: SolarSystem,
    display: State<Option<String>>,
    dark: bool,
    presented: State<bool>,
}

impl Component for SolarSheet {
    fn render(&self) -> impl IntoElement {
        self.display.read();
        let displays = sharing_displays();
        let following = following_display();
        let options = &match &following {
            Some(display) => self.options.on(display),
            None => self.options.clone(),
        };
        let owns = |keys: &[&str]| {
            let owned = |display: &String| self.options.owns(display, keys);
            following.as_ref().is_some_and(owned)
        };
        let (own_view, own_look) = (owns(&SOLAR_VIEW), owns(&SOLAR_LOOK));
        let follows = following.is_some();
        let mut launched = use_state(|| (0, None::<SolarEvent>));
        let zoom = use_synced(options.zoom, |zoom: f32| store("zoom", zoom));
        let palette = popup(
            tr!("solar-colors"),
            "palette",
            [
                (SolarPalette::Space, tr!("solar-colors-space")),
                (SolarPalette::Bone, tr!("solar-colors-bone")),
                (SolarPalette::Ember, tr!("solar-colors-ember")),
                (SolarPalette::Harbor, tr!("solar-colors-harbor")),
                (SolarPalette::Phosphor, tr!("solar-colors-phosphor")),
            ],
            options.palette,
        );
        let camera = popup(
            tr!("solar-camera"),
            "camera",
            [
                (SolarCamera::Still, tr!("solar-camera-still")),
                (SolarCamera::Drift, tr!("solar-camera-drift")),
                (SolarCamera::Orbit, tr!("solar-camera-orbit")),
            ],
            options.camera,
        );
        let speeds = ["0", "×0.25", "×0.5", "×1", "×2", "×5", "×10", "×20"];
        let speed = popup(
            tr!("solar-speed"),
            "speed",
            SOLAR_SPEEDS
                .into_iter()
                .zip(speeds)
                .map(|(speed, name)| match speed {
                    0.0 => (speed, tr!("solar-speed-stopped")),
                    _ => (speed, name),
                })
                .collect::<Vec<_>>(),
            options.speed,
        );
        let orbits = popup(
            tr!("solar-orbits"),
            "orbits",
            [
                (SolarOrbits::Multicolor, tr!("solar-orbits-multicolor")),
                (SolarOrbits::White, tr!("solar-orbits-white")),
                (SolarOrbits::Custom, tr!("solar-orbits-custom")),
                (SolarOrbits::Hidden, tr!("solar-hidden")),
            ],
            options.orbits,
        );
        let [inner, outer] = orbit_wells(options);
        let names = popup(
            tr!("solar-names"),
            "names",
            [
                (SolarNames::Always, tr!("solar-names-always")),
                (SolarNames::Hover, tr!("solar-names-hover")),
                (SolarNames::Hidden, tr!("solar-hidden")),
            ],
            options.names,
        );
        let craft = switch(tr!("solar-craft"), "craft", options.craft);
        let random = switch(tr!("solar-events"), "events", options.events);
        let notices = switch(tr!("solar-notices"), "notices", options.notices);
        let scenes = popup(
            tr!("solar-scenes"),
            "scenes",
            [
                (SolarScenes::Everywhere, tr!("solar-scenes-everywhere")),
                (SolarScenes::FromEachPlace, tr!("solar-scenes-each")),
                (SolarScenes::MainDisplay, tr!("solar-scenes-main")),
            ],
            options.scenes,
        );
        let items = events()
            .into_iter()
            .enumerate()
            .map(|(index, (_, name))| MenuItem::action(index.to_string(), name))
            .collect();
        let play =
            MenuButton::new(tr!("solar-play-choose"), items).on_activate(move |chosen: String| {
                let index: Option<usize> = chosen.parse().ok();
                if let Some((event, _)) = index.and_then(|index| events().get(index).copied()) {
                    let (count, _) = *launched.peek();
                    launched.set((count + 1, Some(event)));
                    let _ = store("now", event);
                }
            });
        let centered = [options.turn, options.tilt, options.zoom] == [0.0; 3];
        let center = Button::new(tr!("solar-center"))
            .style(ButtonStyle::borderless)
            .disabled(centered)
            .on_press(|_| {
                for key in ["turn", "tilt", "zoom"] {
                    let _ = store(key, 0.0);
                }
            });
        let row = |title: &'static str, control: PopUpButton| Row::new(title).control(control);
        let shared = |title, options, shared| {
            Row::new(title).control(SharedOptions {
                title,
                options,
                shared,
            })
        };
        let mut view = Vec::new();
        if displays.len() > 1 {
            view.push(
                Row::new(tr!("wallpaper-display")).control(DisplayPopup {
                    shown: following
                        .clone()
                        .or(displays.first().map(|(it, _)| it.clone())),
                    displays: displays.clone(),
                    display: self.display,
                }),
            );
        }
        if follows {
            view.push(shared(tr!("solar-same-space"), &SOLAR_VIEW, !own_view));
        }
        if !follows || own_view {
            view.extend([
                Row::new(tr!("solar-place")).control(PlacePopup(options.place)),
                Row::new(tr!("solar-zoom")).control(trailing(vec![
                    center.into_element(),
                    Slider::new(tr!("solar-zoom"), zoom)
                        .range(SOLAR_ZOOM[0]..=SOLAR_ZOOM[1])
                        .style(|style| SliderStyle {
                            width: ZOOM_WIDTH,
                            ..style
                        })
                        .into_element(),
                ])),
                row(tr!("solar-camera"), camera),
            ]);
        }
        let mut drawn = Vec::new();
        if follows {
            drawn.push(shared(tr!("solar-same-look"), &SOLAR_LOOK, !own_look));
        }
        if !follows || own_look {
            drawn.extend([
                row(tr!("solar-colors"), palette),
                row(tr!("solar-orbits"), orbits),
            ]);
            if options.orbits == SolarOrbits::Custom {
                drawn.extend([
                    Row::new(tr!("solar-inner-orbits")).control(inner),
                    Row::new(tr!("solar-outer-orbits")).control(outer),
                ]);
            }
            drawn.extend([row(tr!("solar-names"), names), craft]);
        }
        let mut happens = vec![
            row(tr!("solar-speed"), speed),
            random,
            notices,
            Row::new(tr!("solar-play")).control(play),
        ];
        if displays.len() > 1 {
            happens.push(row(tr!("solar-scenes"), scenes));
        }
        let section = |rows: Vec<Row>| rows.into_iter().fold(Section::new(), Section::row);
        let form = Form::new().section(section(view));
        let form = match follows {
            true => form.section(section(drawn).footer(tr!("solar-displays-footer"))),
            false => form.section(section(drawn)).section(section(happens)),
        };
        VStack::new()
            .height(Size::px(SHEET_HEIGHT))
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::fill())
                    .center()
                    .padding(SETTINGS.card_gap as f32)
                    .child(SolarPreview {
                        options: options.clone(),
                        launched,
                        dark: self.dark,
                    }),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().expanded().child(embedded(form))),
            )
            .child(rect().padding(SPACE_2).child(done(self.presented)))
    }
}
