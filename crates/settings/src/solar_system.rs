use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use config::{
    SOLAR_LOOK, SOLAR_SPEEDS, SOLAR_SYSTEM, SOLAR_VIEW, SOLAR_ZOOM, SolarCamera, SolarEvent,
    SolarEventOptions, SolarLasting, SolarNames, SolarOften, SolarOrbits, SolarPalette, SolarPlace,
    SolarScenes, SolarSystem, Wallpaper,
};
use ctdesign::{LIST_GROUP, Rgba};
use design::{SOLAR_SYSTEM_BONE, SOLAR_SYSTEM_ORBITS};
use serde::Serialize;
use shaders::{SolarDisplay, SolarStage};

use crate::animated::{
    DESK, Desk, aimed_sheet, animated_sheet, desk_displays, display_row, menu_bar_row, page,
    pixel_areas, section,
};
use crate::controls::{choice_popup, saved, trailing, use_synced};
use crate::live::{Live, Stage};
use crate::localize::tr;
use crate::screen_time::{MINUTE, duration};
use crate::spots::{edited_spot, edits_lock, following_display, sharing_displays};
use crate::wallpaper::rgba;

const ZOOM_WIDTH: f32 = 130.0;
const PLANETS: usize = 8;
const TURN_PER_POINT: f32 = 0.012;
const TILT_PER_POINT: f32 = -0.01;
const KEY_POINTS: f32 = 8.0;
const FARTHEST_TURN: f32 = 3.2;
const FARTHEST_TILT: f32 = 1.0;
const SHOWN_IN_SECONDS: u64 = 90;

const IN_THE_SKY: &[SolarEvent] = &[
    SolarEvent::Constellation,
    SolarEvent::Comet,
    SolarEvent::Probe,
    SolarEvent::Nova,
    SolarEvent::StarOfBethlehem,
    SolarEvent::Magi,
    SolarEvent::Wormhole,
];
const ON_THE_WORLDS: &[SolarEvent] = &[
    SolarEvent::SolarEclipse,
    SolarEvent::LunarEclipse,
    SolarEvent::Lightning,
    SolarEvent::Flare,
    SolarEvent::LadyOfTheSun,
    SolarEvent::ManholeCover,
    SolarEvent::KryptonianShip,
    SolarEvent::SaiyanPod,
    SolarEvent::Mug,
];
const STRANGE: &[SolarEvent] = &[SolarEvent::Eye, SolarEvent::CosmicHorror];
const TAKE_THE_CAMERA: &[SolarEvent] = &[SolarEvent::Incursion, SolarEvent::MadeInHeaven];

type Launched = State<(u32, Option<SolarEvent>)>;

#[derive(Clone, PartialEq)]
struct SolarView {
    options: SolarSystem,
    displays: Vec<SolarDisplay>,
    launched: (u32, Option<SolarEvent>),
    dark: bool,
    moving: bool,
}

impl Stage for SolarView {
    type Drawing = (SolarStage, u32, Vec<([u32; 4], f32)>, (u32, u32));

    fn open(&self) -> Option<Self::Drawing> {
        let stage = SolarStage::preview(&self.options, self.displays.clone(), self.dark)?;
        let areas = pixel_areas(&self.displays, self.pixels());
        Some((stage, self.launched.0, areas, self.pixels()))
    }

    fn follow(&self, (stage, launches, areas, _): &mut Self::Drawing) {
        let universe = &mut stage.solar.universe;
        universe.set_displays(self.displays.clone());
        *areas = pixel_areas(&self.displays, self.pixels());
        stage.show(&self.options, self.dark);
        let (count, event) = self.launched;
        if let Some(event) = event.filter(|_| *launches != count) {
            *launches = count;
            stage.solar.universe.launch(event);
        }
    }

    fn picture((stage, _, areas, size): &mut Self::Drawing, delta: f32) -> Option<Vec<u8>> {
        stage.desk(delta.into(), *size, areas).ok()
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        DESK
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

fn event_name(event: SolarEvent) -> &'static str {
    match event {
        SolarEvent::Comet => tr!("solar-comet"),
        SolarEvent::Wormhole => tr!("solar-wormhole"),
        SolarEvent::Eye => tr!("solar-eye"),
        SolarEvent::CosmicHorror => tr!("solar-cosmic-horror"),
        SolarEvent::StarOfBethlehem => tr!("solar-star-of-bethlehem"),
        SolarEvent::Magi => tr!("solar-magi"),
        SolarEvent::LadyOfTheSun => tr!("solar-lady-of-the-sun"),
        SolarEvent::Nova => tr!("solar-nova"),
        SolarEvent::Lightning => tr!("solar-lightning"),
        SolarEvent::Flare => tr!("solar-flare"),
        SolarEvent::ManholeCover => tr!("solar-manhole-cover"),
        SolarEvent::Mug => tr!("solar-mug"),
        SolarEvent::Probe => tr!("solar-probe"),
        SolarEvent::KryptonianShip => tr!("solar-kryptonian-ship"),
        SolarEvent::SaiyanPod => tr!("solar-saiyan-pod"),
        SolarEvent::Incursion => tr!("solar-incursion"),
        SolarEvent::Constellation => tr!("solar-constellation"),
        SolarEvent::MadeInHeaven => tr!("solar-made-in-heaven"),
        SolarEvent::SolarEclipse => tr!("solar-solar-eclipse"),
        SolarEvent::LunarEclipse => tr!("solar-lunar-eclipse"),
    }
}

fn popup<T: Copy + PartialEq + Serialize + 'static>(
    title: &'static str,
    key: &'static str,
    choices: impl Into<Vec<(T, &'static str)>>,
    current: T,
) -> PopUpButton {
    choice_popup(title, choices, current, move |choice| store(key, choice))
}

fn switch(title: &'static str, key: &'static str, on: bool) -> Row {
    let on = use_synced(on, move |on: bool| store(key, on));
    Row::new(title).control(Switch::new(title, on).size(ControlSize::Mini))
}

#[derive(PartialEq)]
pub struct SolarButton {
    pub options: SolarSystem,
    pub display: State<Option<String>>,
    pub dark: bool,
}

impl Component for SolarButton {
    fn render(&self) -> impl IntoElement {
        let mut presented = use_state(|| false);
        let (options, display, dark) = (self.options.clone(), self.display, self.dark);
        HStack::new()
            .child(Button::new(tr!("solar-customize")).on_press(move |_| presented.set(true)))
            .sheet(presented, move || {
                aimed_sheet(SolarSheet {
                    options: options.clone(),
                    display,
                    dark,
                    presented,
                })
            })
    }
}

fn shown_on(options: &SolarSystem, display: Option<String>) -> SolarSystem {
    display.map_or_else(|| options.clone(), |display| options.on(&display))
}

#[derive(PartialEq)]
struct SolarDesk {
    options: SolarSystem,
    display: State<Option<String>>,
    launched: Launched,
    dark: bool,
}

impl Component for SolarDesk {
    fn render(&self) -> impl IntoElement {
        self.display.read();
        let shown = shown_on(&self.options, following_display());
        let mut aim = use_synced([shown.turn, shown.tilt], |[turn, tilt]: [f32; 2]| {
            store("turn", turn).and_then(|()| store("tilt", tilt))
        });
        let mut dragged_from = use_state(|| None::<[f32; 2]>);
        let looks_out = shown.camera == SolarCamera::Free || shown.place == SolarPlace::FromTheMoon;
        let grabbed = if looks_out { -1.0 } else { 1.0 };
        let mut move_by = move |[turn, tilt]: [f32; 2], (across, down): (f32, f32)| {
            aim.set([
                (turn + across * TURN_PER_POINT).clamp(-FARTHEST_TURN, FARTHEST_TURN),
                (tilt + down * TILT_PER_POINT).clamp(-FARTHEST_TILT, FARTHEST_TILT),
            ]);
        };
        let interaction = use_interaction();
        let displays = desk_displays();
        let desk = rect()
            .gesture(
                DragGesture::new()
                    .on_changed(move |value: DragValue| {
                        let started = *dragged_from.peek();
                        let from = started.unwrap_or(*aim.peek());
                        dragged_from.set_if_modified(Some(from));
                        let (across, down) = value.translation;
                        move_by(from, (across * grabbed, down * grabbed));
                    })
                    .on_ended(move |_| dragged_from.set(None)),
            )
            .child(Desk {
                live: Live(SolarView {
                    options: self.options.clone(),
                    displays: displays.clone(),
                    launched: *self.launched.read(),
                    dark: self.dark,
                    moving: !*use_reduced_motion().read(),
                })
                .into_element(),
                picks: displays.len() > 1,
                displays,
                display: self.display,
            });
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
            .child(desk);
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

fn bytes(color: &[f32]) -> [u8; 3] {
    std::array::from_fn(|part| (color[part] * 255.0).round() as u8)
}

fn sky_and_dots(options: &SolarSystem, dark: bool) -> [[u8; 3]; 2] {
    let (night, day) = SOLAR_SYSTEM_BONE.split_at(3);
    let (sky, dots) = match dark {
        true => (night, day),
        false => (day, night),
    };
    [
        options.sky.unwrap_or_else(|| bytes(sky)),
        options.dots.unwrap_or_else(|| bytes(dots)),
    ]
}

fn store_custom([sky, dots]: [[u8; 3]; 2]) -> std::io::Result<()> {
    store("sky", sky)?;
    store("dots", dots)?;
    store("palette", SolarPalette::Custom)
}

fn well(
    title: &'static str,
    shown: [u8; 3],
    store: impl Fn([u8; 3]) -> std::io::Result<()> + 'static,
) -> Element {
    let color = use_synced(rgba(shown), move |chosen: Rgba| {
        let [red, green, blue, _] = chosen.to_rgba8();
        store([red, green, blue])
    });
    ColorPicker::new(title, color)
        .style(|style| ColorPickerStyle {
            size: (style.size.1, style.size.1),
            ..style
        })
        .into_element()
}

fn orbit_wells(options: &SolarSystem) -> [Element; 2] {
    let colors: [[u8; 3]; PLANETS] = std::array::from_fn(|index| {
        let own = options.orbit_colors.get(index).copied();
        own.unwrap_or_else(|| bytes(&SOLAR_SYSTEM_ORBITS[(index + 1) * 3..]))
    });
    let mut wells = Vec::from_iter((0..PLANETS).map(|index| {
        well(places()[index + 2].1, colors[index], move |chosen| {
            let mut colors = colors;
            colors[index] = chosen;
            store("orbit-colors", colors)
        })
    }));
    let outer = wells.split_off(PLANETS / 2);
    [wells, outer].map(|wells| trailing(wells).into_element())
}

fn time(seconds: f64) -> String {
    match seconds.round() as u64 {
        seconds @ ..SHOWN_IN_SECONDS => tr!("solar-seconds", seconds = seconds),
        seconds => duration(seconds),
    }
}

fn store_event(
    options: &SolarSystem,
    event: SolarEvent,
    own: SolarEventOptions,
) -> std::io::Result<()> {
    let mut all = options.event_options.clone();
    all.insert(event, own);
    all.retain(|_, own| *own != SolarEventOptions::default());
    store("event-options", all)
}

#[derive(PartialEq)]
struct EventControls {
    event: SolarEvent,
    options: SolarSystem,
    launched: Launched,
    open: State<Option<SolarEvent>>,
}

impl Component for EventControls {
    fn render(&self) -> impl IntoElement {
        let (event, mut launched, mut open) = (self.event, self.launched, self.open);
        let own = self.options.own_options(event);
        let options = self.options.clone();
        let on = use_synced(own.on, move |on: bool| {
            store_event(&options, event, SolarEventOptions { on, ..own })
        });
        let opened = *open.read() == Some(event);
        let play = Button::new(tr!("solar-see-now"))
            .style(ButtonStyle::borderless)
            .on_press(move |_| {
                let (count, _) = *launched.peek();
                launched.set((count + 1, Some(event)));
                if !edits_lock() {
                    let _ = store("now", event);
                }
            });
        let more = match opened {
            true => Symbol::ChevronUp,
            false => Symbol::ChevronDown,
        };
        trailing(vec![
            play.into_element(),
            Switch::new(event_name(event), on)
                .size(ControlSize::Mini)
                .disabled(!self.options.events)
                .into_element(),
            IconButton::new(more, tr!("solar-event-options"))
                .on_press(move |_| open.set((!opened).then_some(event)))
                .into_element(),
        ])
    }
}

#[derive(PartialEq)]
struct EventOften {
    event: SolarEvent,
    options: SolarSystem,
}

impl Component for EventOften {
    fn render(&self) -> impl IntoElement {
        let (event, options) = (self.event, self.options.clone());
        let own = options.own_options(event);
        let mut choices = vec![(None, tr!("solar-like-the-others"))];
        choices.extend(oftens().map(|(often, name)| (Some(often), name)));
        choice_popup(tr!("solar-often"), choices, own.often, move |often| {
            store_event(&options, event, SolarEventOptions { often, ..own })
        })
    }
}

#[derive(PartialEq)]
struct EventLasting {
    event: SolarEvent,
    options: SolarSystem,
}

impl Component for EventLasting {
    fn render(&self) -> impl IntoElement {
        let (event, options) = (self.event, self.options.clone());
        let own = options.own_options(event);
        let mut choices = vec![(None, tr!("solar-like-the-others"))];
        choices.extend(lastings().map(|(lasting, name)| (Some(lasting), name)));
        choice_popup(
            tr!("solar-event-lasting"),
            choices,
            own.lasting,
            move |lasting| store_event(&options, event, SolarEventOptions { lasting, ..own }),
        )
    }
}

fn oftens() -> [(SolarOften, &'static str); 3] {
    [
        (SolarOften::Few, tr!("solar-often-few")),
        (SolarOften::Normal, tr!("solar-often-normal")),
        (SolarOften::Many, tr!("solar-often-many")),
    ]
}

fn lastings() -> [(SolarLasting, &'static str); 4] {
    [
        (SolarLasting::Half, tr!("solar-lasting-half")),
        (SolarLasting::Normal, tr!("solar-lasting-normal")),
        (SolarLasting::Double, tr!("solar-lasting-double")),
        (SolarLasting::Quadruple, tr!("solar-lasting-quadruple")),
    ]
}

#[derive(PartialEq)]
struct SolarSheet {
    options: SolarSystem,
    display: State<Option<String>>,
    dark: bool,
    presented: State<bool>,
}

impl SolarSheet {
    fn display_rows(
        &self,
        following: &Option<String>,
        title: &'static str,
        options: &'static [&'static str],
    ) -> Vec<Row> {
        if sharing_displays().len() < 2 {
            return Vec::new();
        }
        let mut rows = vec![display_row(self.display, following.clone())];
        if let Some(display) = following {
            let shared = !self.options.owns(display, options);
            rows.push(Row::new(title).control(SharedOptions {
                title,
                options,
                shared,
            }));
        }
        rows
    }

    fn owns(&self, following: &Option<String>, options: &[&str]) -> bool {
        let owned = |display: &String| self.options.owns(display, options);
        following.as_ref().is_none_or(owned)
    }

    fn colors(&self, following: &Option<String>) -> Form {
        let options = &shown_on(&self.options, following.clone());
        let pair = sky_and_dots(options, options.dark(self.dark));
        let palette = choice_popup(
            tr!("solar-colors"),
            [
                (SolarPalette::Space, tr!("solar-colors-space")),
                (SolarPalette::Bone, tr!("solar-colors-bone")),
                (SolarPalette::Ember, tr!("solar-colors-ember")),
                (SolarPalette::Harbor, tr!("solar-colors-harbor")),
                (SolarPalette::Phosphor, tr!("solar-colors-phosphor")),
                (SolarPalette::Custom, tr!("wallpaper-ink-custom")),
            ],
            options.palette,
            move |palette| match palette {
                SolarPalette::Custom => store_custom(pair),
                palette => store("palette", palette),
            },
        );
        let [sky, dots] = pair;
        let sky_well = well(tr!("solar-sky"), sky, move |sky| store_custom([sky, dots]));
        let dots_well = well(tr!("solar-dots"), dots, move |dots| {
            store_custom([sky, dots])
        });
        let orbits = popup(
            tr!("solar-orbits"),
            "orbits",
            [
                (SolarOrbits::Hidden, tr!("solar-hidden")),
                (SolarOrbits::Multicolor, tr!("solar-orbits-multicolor")),
                (SolarOrbits::White, tr!("solar-orbits-white")),
                (SolarOrbits::Single, tr!("solar-orbits-single")),
                (SolarOrbits::Custom, tr!("solar-orbits-custom")),
            ],
            options.orbits,
        );
        let single = options.orbit_color.unwrap_or([u8::MAX; 3]);
        let single = well(tr!("solar-orbit-color"), single, |color| {
            store("orbit-color", color)
        });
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
        let form = match self.display_rows(following, tr!("solar-same-look"), &SOLAR_LOOK) {
            rows if rows.is_empty() => Form::new(),
            rows => Form::new().section(section(rows).footer(tr!("ink-pick-display"))),
        };
        if !self.owns(following, &SOLAR_LOOK) {
            return form;
        }
        let two_colors = options.palette != SolarPalette::Space;
        let mut rows = vec![Row::new(tr!("solar-colors")).control(palette)];
        if options.palette == SolarPalette::Custom {
            let wells = trailing(vec![sky_well, dots_well]);
            rows.push(Row::new(tr!("solar-sky-and-dots")).control(wells));
        }
        let orbits_row = Row::new(tr!("solar-orbits")).control(orbits);
        rows.push(match two_colors && options.orbits != SolarOrbits::Hidden {
            true => orbits_row.detail(tr!("solar-orbits-two-colors")),
            false => orbits_row,
        });
        match options.orbits {
            SolarOrbits::Single if !two_colors => {
                rows.push(Row::new(tr!("solar-orbit-color")).control(single));
            }
            SolarOrbits::Custom if !two_colors => rows.extend([
                Row::new(tr!("solar-inner-orbits")).control(inner),
                Row::new(tr!("solar-outer-orbits")).control(outer),
            ]),
            _ => {}
        }
        rows.extend([Row::new(tr!("solar-names")).control(names), craft]);
        form.section(section(rows))
    }

    fn motion(&self, following: &Option<String>) -> Form {
        let options = shown_on(&self.options, following.clone());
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
        let camera = popup(
            tr!("solar-camera"),
            "camera",
            [
                (SolarCamera::Still, tr!("solar-camera-still")),
                (SolarCamera::Drift, tr!("solar-camera-drift")),
                (SolarCamera::Orbit, tr!("solar-camera-orbit")),
                (SolarCamera::Free, tr!("solar-camera-free")),
            ],
            options.camera,
        );
        let displays = sharing_displays();
        let own = following
            .as_ref()
            .filter(|_| self.owns(following, &SOLAR_VIEW));
        let own = own.and_then(|own| displays.iter().find(|(it, _)| it == own));
        let camera = Row::new(tr!("solar-camera")).control(camera);
        let camera = match own {
            Some((_, name)) => camera.detail(tr!("solar-camera-own", display = name.clone())),
            None if options.camera == SolarCamera::Free => {
                camera.detail(tr!("solar-camera-free-detail"))
            }
            None => camera,
        };
        let rows = section(vec![Row::new(tr!("solar-speed")).control(speed), camera]);
        let explore = Button::new(tr!("solar-explore-button")).on_press(|_| {
            let _ = store("explore", true);
        });
        let form = Form::new().section(match displays.len() > 1 {
            true => rows.footer(tr!("solar-displays-footer")),
            false => rows,
        });
        match menu_bar_row() {
            Some(row) => form.section(section(vec![
                Row::new(tr!("solar-explore"))
                    .detail(tr!("solar-explore-detail"))
                    .control(explore),
                row,
            ])),
            None => form,
        }
    }

    fn displays(&self, following: &Option<String>) -> Form {
        let options = shown_on(&self.options, following.clone());
        let place = popup(tr!("solar-place"), "place", places(), options.place);
        let zoom = use_synced(options.zoom, |zoom: f32| store("zoom", zoom));
        let turned = [options.turn, options.tilt, options.zoom] != [0.0; 3];
        let centered = !turned && options.flown == [0.0; 3];
        let center = Button::new(tr!("solar-center"))
            .style(ButtonStyle::borderless)
            .disabled(centered)
            .on_press(|_| {
                for key in ["turn", "tilt", "zoom"] {
                    let _ = store(key, 0.0);
                }
                let _ = store("flown", [0.0; 3]);
            });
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
        let shared = self.display_rows(following, tr!("solar-same-space"), &SOLAR_VIEW);
        let several = !shared.is_empty();
        let mut form = Form::new();
        if several {
            form = form.section(section(shared).footer(match following {
                Some(_) => tr!("solar-same-space-detail"),
                None => tr!("ink-pick-display"),
            }));
        }
        if self.owns(following, &SOLAR_VIEW) {
            let zoom = trailing(vec![
                center.into_element(),
                Slider::new(tr!("solar-zoom"), zoom)
                    .range(SOLAR_ZOOM[0]..=SOLAR_ZOOM[1])
                    .style(|style| SliderStyle {
                        width: ZOOM_WIDTH,
                        ..style
                    })
                    .into_element(),
            ]);
            form = form.section(section(vec![
                Row::new(tr!("solar-place")).control(place),
                Row::new(tr!("solar-zoom"))
                    .detail(tr!("solar-zoom-detail"))
                    .control(zoom),
            ]));
        }
        let detail = match options.scenes {
            SolarScenes::Everywhere => tr!("solar-scenes-everywhere-detail"),
            SolarScenes::FromEachPlace => tr!("solar-scenes-each-detail"),
            SolarScenes::MainDisplay => tr!("solar-scenes-main-detail"),
        };
        match several && !options.natural {
            true => form.section(section(vec![
                Row::new(tr!("solar-scenes")).detail(detail).control(scenes),
            ])),
            false => form,
        }
    }

    fn event_rows(
        &self,
        event: SolarEvent,
        launched: Launched,
        open: State<Option<SolarEvent>>,
    ) -> Vec<Row> {
        let options = &self.options;
        let lasts = time(event.seconds() * options.times_longer(event));
        let rhythm = match options.happens_at_random(event) {
            true => tr!(
                "solar-event-every",
                time = time(options.minutes_between(event) * MINUTE as f64),
                lasts = lasts
            ),
            false => tr!("solar-event-asked", lasts = lasts),
        };
        let row = Row::new(event_name(event))
            .detail(rhythm)
            .control(EventControls {
                event,
                options: options.clone(),
                launched,
                open,
            });
        if *open.read() != Some(event) {
            return vec![row];
        }
        let options = options.clone();
        vec![
            row,
            Row::new(tr!("solar-often")).control(EventOften {
                event,
                options: options.clone(),
            }),
            Row::new(tr!("solar-event-lasting")).control(EventLasting { event, options }),
        ]
    }

    fn events(&self, launched: Launched, open: State<Option<SolarEvent>>) -> Form {
        let options = &self.options;
        let natural = switch(tr!("solar-natural"), "natural", options.natural)
            .detail(tr!("solar-natural-detail"));
        let random = switch(tr!("solar-events"), "events", options.events);
        let often = popup(tr!("solar-often"), "often", oftens(), options.often);
        let lasting = popup(tr!("solar-lasting"), "lasting", lastings(), options.lasting);
        let notices = switch(tr!("solar-notices"), "notices", options.notices);
        let mut general = vec![random];
        if options.events {
            general.push(Row::new(tr!("solar-often")).control(often));
        }
        general.push(Row::new(tr!("solar-lasting")).control(lasting));
        if !options.natural {
            general.push(notices);
        }
        let form = Form::new()
            .section(section(vec![natural]))
            .section(section(general));
        [
            (tr!("solar-in-the-sky"), IN_THE_SKY),
            (tr!("solar-on-the-worlds"), ON_THE_WORLDS),
            (tr!("solar-strange"), STRANGE),
            (tr!("solar-take-the-camera"), TAKE_THE_CAMERA),
        ]
        .into_iter()
        .fold(form, |form, (title, events)| {
            let offered = events.iter().filter(|event| options.offers(**event));
            let rows: Vec<Row> = offered
                .flat_map(|event| self.event_rows(*event, launched, open))
                .collect();
            let titled = || Section::titled(title);
            match rows.is_empty() {
                true => form,
                false => form.section(rows.into_iter().fold(titled(), Section::row)),
            }
        })
    }
}

impl Component for SolarSheet {
    fn render(&self) -> impl IntoElement {
        self.display.read();
        let following = &following_display();
        let launched = use_state(|| (0, None::<SolarEvent>));
        let open = use_state(|| None::<SolarEvent>);
        let tabs = TabView::new(tr!("solar-options"))
            .style(|_| TabViewStyle::tab_bar_only())
            .tab(
                Symbol::CircleHalf,
                tr!("wallpaper-colors"),
                page(tr!("wallpaper-colors"), self.colors(following)),
            )
            .tab(
                Symbol::PlayCircle,
                tr!("ink-motion"),
                page(tr!("ink-motion"), self.motion(following)),
            )
            .tab(
                Symbol::Display,
                tr!("ink-displays"),
                page(tr!("ink-displays"), self.displays(following)),
            )
            .tab(
                Symbol::Star,
                tr!("solar-events-tab"),
                page(tr!("solar-events-tab"), self.events(launched, open)),
            );
        let desk = SolarDesk {
            options: self.options.clone(),
            display: self.display,
            launched,
            dark: self.dark,
        };
        animated_sheet(desk, tabs, self.presented, || {
            Wallpaper::restore_animated(&edited_spot(), SOLAR_SYSTEM)
        })
    }
}
