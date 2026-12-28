use std::borrow::Cow;
use std::io::Result;
use std::time::SystemTime;

use bk::animation::use_reduced_motion;
use bk::color_picker::ColorPicker;
use bk::compact::Stepper;
use bk::prelude::*;
use bk::styles::StepperStyle;
use bk::views::feedback::Alert;
use config::{
    BLACK_HOLE, Behind, BlackHole, HoleEvent, HoleLook, HolePath, HoleScene, HoleSpread,
    MOST_HOLES, OneHole, Wallpaper, hole_light,
};
use ctdesign::{Rgba, SPACE_2};
use shaders::{HoleLayout, SolarDisplay, place_on, random, respread};

use crate::animated::{animated_sheet, desk_displays, display_row, page, section};
use crate::black_hole::{ground_key, ground_still};
use crate::black_hole_desk::HoleDesk;
use crate::controls::{saved, use_synced};
use crate::localize::tr;
use crate::notifications::Toggle;
use crate::spots::{edit, edits_lock, following_display, only_display, sharing_displays};
use crate::wallpaper::{Tile, rgba, swatch};

const LIGHTS: [[u8; 3]; 5] = [
    [0xff, 0xcc, 0x99],
    [0xff, 0x73, 0x2e],
    [0x5c, 0xad, 0xff],
    [0xad, 0x66, 0xff],
    [0x4d, 0xff, 0xa8],
];
const LIGHT_SWATCH: f32 = 18.0;
const MANY_HOLES: usize = 5;
const COUNT_FIELD: f32 = 44.0;
const BEHINDS: [Behind; 5] = [
    Behind::Wallpaper,
    Behind::Stars,
    Behind::FullSky,
    Behind::Vortex,
    Behind::Black,
];
const PATHS: [HolePath; 4] = [
    HolePath::Still,
    HolePath::Wander,
    HolePath::StayOnScreen,
    HolePath::Bounce,
];
const SPREADS: [HoleSpread; 3] = [HoleSpread::Same, HoleSpread::Together, HoleSpread::Own];

#[derive(Clone, Copy, PartialEq)]
struct Style {
    behind: Behind,
    look: HoleLook,
    place: [f32; 2],
}

fn styles() -> [Style; 5] {
    let classic = Style {
        behind: Behind::Wallpaper,
        look: HoleLook {
            living: 0.0,
            ..HoleLook::default()
        },
        place: HoleScene::default().place,
    };
    let with = |living, unstable| HoleLook {
        living,
        unstable,
        ..classic.look
    };
    [
        classic,
        Style {
            look: with(0.7, 0.0),
            ..classic
        },
        Style {
            look: with(0.7, 0.8),
            ..classic
        },
        Style {
            behind: Behind::FullSky,
            look: HoleLook {
                grain: 1.0,
                size: 1.0,
                disc: 0.95,
                brightness: 0.42,
                tilt: 0.55,
                ..with(0.5, 0.0)
            },
            place: [0.84, 0.4],
        },
        Style {
            behind: Behind::FullSky,
            look: HoleLook {
                disc_shown: false,
                size: 0.3,
                ..classic.look
            },
            ..classic
        },
    ]
}

fn styled(look: &HoleLook, style: &Style) -> HoleLook {
    HoleLook {
        light: look.light,
        path: look.path,
        speed: look.speed,
        ..style.look
    }
}

fn chance() -> u64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(1, |since| since.as_nanos() as u64 | 1)
}

fn varied(general: &HoleLook, chance: &mut u64) -> HoleLook {
    let mut any = |count: usize| ((random(chance) * count as f32) as usize).min(count - 1);
    let (style, light) = (any(styles().len() - 1), any(LIGHTS.len()));
    let side = [-1.0, 1.0][any(2)];
    HoleLook {
        light: Some(LIGHTS[light]),
        size: 0.25 + 0.5 * random(chance),
        density: random(chance),
        tilt: 0.5 + side * (0.02 + 0.2 * random(chance)),
        disc: 0.3 + 0.6 * random(chance),
        ..styled(general, &styles()[style])
    }
}

fn put(scene: &mut HoleScene, mut holes: Vec<OneHole>) {
    if let [alone] = &mut holes[..]
        && let Some(own) = alone.own.take()
    {
        scene.look = own;
    }
    scene.show(holes);
}

fn put_count(scene: &mut HoleScene, layout: &HoleLayout, count: usize, chance: &mut u64) {
    scene.holes = scene.shown();
    scene.holes.truncate(count);
    while scene.holes.len() < count {
        let last = scene.holes.iter().map(|hole| hole.id).max();
        let place = layout.free_place(scene, &scene.look, chance);
        scene.holes.push(OneHole {
            id: last.map_or(0, |last| last + 1),
            place,
            own: None,
        });
    }
    let holes = std::mem::take(&mut scene.holes);
    put(scene, holes);
}

fn edit_hole(change: impl Fn(&mut BlackHole)) -> Result<()> {
    saved(
        "the black hole",
        edit(|spot| Wallpaper::edit_black_hole(spot, &change)),
    )
}

pub fn move_hole(display: &str, id: u32, place: [f32; 2]) -> Result<()> {
    edit_hole(|hole| place_hole(hole.scene_mut(Some(display)), id, place))
}

pub fn place_hole(scene: &mut HoleScene, id: u32, place: [f32; 2]) {
    let hole = scene.holes.iter_mut().find(|hole| hole.id == id);
    match hole {
        Some(hole) => hole.place = place,
        None => scene.place = place,
    }
}

#[derive(Clone)]
struct Target {
    display: String,
    hole: Option<u32>,
}

impl Target {
    fn scene(&self, change: impl Fn(&mut HoleScene)) -> Result<()> {
        edit_hole(|hole| change(hole.scene_mut(Some(&self.display))))
    }

    fn look(&self, change: impl Fn(&mut HoleLook)) -> Result<()> {
        self.scene(|scene| {
            let own = scene.holes.iter_mut();
            let own = own.filter(|hole| Some(hole.id) == self.hole);
            let own = own.filter_map(|hole| hole.own.as_mut()).next();
            change(own.unwrap_or(&mut scene.look));
        })
    }
}

#[derive(PartialEq)]
struct Slide {
    title: &'static str,
    value: f32,
    disabled: bool,
    store: Callback<f32, Result<()>>,
}

impl Component for Slide {
    fn render(&self) -> impl IntoElement {
        let store = self.store.clone();
        let value = use_synced(self.value, move |value: f32| store.call(value));
        Slider::new(self.title, value).disabled(self.disabled)
    }
}

#[derive(PartialEq)]
struct Pick {
    title: &'static str,
    names: Vec<String>,
    chosen: usize,
    disabled: bool,
    store: Callback<usize, Result<()>>,
}

impl Component for Pick {
    fn render(&self) -> impl IntoElement {
        let store = self.store.clone();
        let chosen = use_synced(self.chosen, move |index: usize| store.call(index));
        let names = self.names.iter().cloned();
        names
            .fold(PopUpButton::new(self.title, chosen), PopUpButton::item)
            .disabled(self.disabled)
    }
}

#[derive(PartialEq)]
struct Light {
    light: Option<[u8; 3]>,
    behind: Behind,
    ground: Option<Tile>,
    dark: bool,
    store: Callback<Option<[u8; 3]>, Result<()>>,
}

impl Component for Light {
    fn render(&self) -> impl IntoElement {
        let wallpaper = use_hook(|| {
            let still = ground_still(self.ground.as_ref(), self.dark);
            hole_light(&still.pixels)
        });
        let scene = HoleScene {
            behind: self.behind,
            ..HoleScene::default()
        };
        let usual = scene.usual_light(wallpaper);
        let store = self.store.clone();
        let light = use_synced(rgba(self.light.unwrap_or(usual)), move |light: Rgba| {
            let [red, green, blue, _] = light.to_rgba8();
            store.call(Some([red, green, blue]))
        });
        let names = [
            tr!("light-gargantua"),
            tr!("light-ember"),
            tr!("light-ice"),
            tr!("light-violet"),
            tr!("light-aurora"),
        ];
        let lights = LIGHTS.map(Some).into_iter().zip(names);
        let lights = std::iter::once((None, tr!("light-wallpaper"))).chain(lights);
        let swatches = lights.map(|(preset, name)| {
            let fill = ShapeStyle::Color(rgba(preset.unwrap_or(usual)));
            let store = self.store.clone();
            swatch(LIGHT_SWATCH, fill, None, preset == self.light)
                .a11y_role(AccessibilityRole::RadioButton)
                .a11y_alt(name)
                .on_press(move |_| {
                    let _ = store.call(preset);
                })
                .into_element()
        });
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .children(swatches.collect::<Vec<_>>())
            .child(ColorPicker::new(tr!("black-hole-light"), light))
    }

    fn render_key(&self) -> DiffKey {
        ground_key(self.ground.as_ref(), self.dark)
    }
}

#[derive(PartialEq)]
struct Count {
    count: usize,
    most: usize,
    others: usize,
    store: Callback<usize, ()>,
}

impl Component for Count {
    fn render(&self) -> impl IntoElement {
        let asked = use_state(|| false);
        let wanted = use_state(|| self.count);
        let mut typed = use_state(|| self.count.to_string());
        let mut last = use_state(|| self.count);
        if *last.peek() != self.count {
            last.set(self.count);
            typed.set(self.count.to_string());
        }
        let (count, most, others) = (self.count, self.most, self.others);
        let store = self.store.clone();
        let change = move |count_wanted: usize| {
            let (mut asked, mut wanted, mut typed) = (asked, wanted, typed);
            let next = count_wanted.clamp(1, most);
            typed.set(count.to_string());
            match next + others > MANY_HOLES && count + others <= MANY_HOLES {
                true => {
                    wanted.set(next);
                    asked.set(true);
                }
                false => store.call(next),
            }
        };
        let stepped = change.clone();
        let steps = use_synced(count as i64, move |next: i64| {
            stepped(next as usize);
            Err(std::io::ErrorKind::WouldBlock.into())
        });
        let title = tr!("black-hole-count");
        let field = TextField::new(typed, "")
            .width(Size::px(COUNT_FIELD))
            .on_submit(move |text: String| change(text.trim().parse().unwrap_or(count)));
        let store = self.store.clone();
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(rect().a11y_alt(title).child(field))
            .child(
                Stepper::new(title, steps, 1, most as i64).style(|style| StepperStyle {
                    value_position: None,
                    ..style
                }),
            )
            .alert(asked, move || {
                let store = store.clone();
                let next = *wanted.peek();
                let total = next + others;
                Alert::new(
                    tr!("black-hole-many-question", count = total),
                    tr!("black-hole-many-message", many = MANY_HOLES),
                )
                .confirm(tr!("black-hole-many-confirm", count = next), move |_| {
                    store.call(next);
                })
            })
    }
}

fn action(
    title: impl Into<Cow<'static, str>>,
    detail: impl Into<Cow<'static, str>>,
    button: &'static str,
) -> (Row, Button) {
    (Row::new(title).detail(detail), Button::new(button))
}

fn behind_name(behind: Behind) -> &'static str {
    match behind {
        Behind::Wallpaper => tr!("behind-wallpaper"),
        Behind::Stars => tr!("behind-stars"),
        Behind::FullSky => tr!("behind-full-sky"),
        Behind::Vortex => tr!("behind-vortex"),
        Behind::Black => tr!("behind-black"),
    }
}

fn path_name(path: HolePath) -> (&'static str, &'static str) {
    match path {
        HolePath::Still => (tr!("hole-path-still"), tr!("hole-path-still-detail")),
        HolePath::Wander => (tr!("hole-path-wander"), tr!("hole-path-wander-detail")),
        HolePath::StayOnScreen => (tr!("hole-path-stay"), tr!("hole-path-stay-detail")),
        HolePath::Bounce => (tr!("hole-path-bounce"), tr!("hole-path-bounce-detail")),
    }
}

fn spread_name(spread: HoleSpread, several: bool) -> (&'static str, &'static str) {
    match (spread, several) {
        (HoleSpread::Same, false) => (tr!("hole-spread-same"), tr!("hole-spread-same-detail")),
        (HoleSpread::Together, false) => (
            tr!("hole-spread-together"),
            tr!("hole-spread-together-detail"),
        ),
        (HoleSpread::Own, false) => (tr!("hole-spread-own"), tr!("hole-spread-own-detail")),
        (HoleSpread::Same, true) => (tr!("holes-spread-same"), tr!("holes-spread-same-detail")),
        (HoleSpread::Together, true) => (
            tr!("holes-spread-together"),
            tr!("holes-spread-together-detail"),
        ),
        (HoleSpread::Own, true) => (tr!("holes-spread-own"), tr!("holes-spread-own-detail")),
    }
}

struct Shown {
    options: BlackHole,
    displays: Vec<SolarDisplay>,
    display: State<Option<String>>,
    names: Vec<(String, String)>,
    holes: Vec<OneHole>,
    chosen: State<Option<u32>>,
    target: Target,
    look: HoleLook,
    behind: Behind,
    follows: bool,
    ground: Option<Tile>,
    dark: bool,
}

impl Shown {
    fn own_displays(&self) -> bool {
        self.options.spread == HoleSpread::Own && self.displays.len() > 1
    }

    fn total(&self) -> usize {
        match self.own_displays() {
            true => {
                let scenes = self.displays.iter();
                let scenes = scenes.map(|display| self.options.on(&display.identity));
                scenes.map(|scene| scene.shown().len()).sum()
            }
            false => self.holes.len(),
        }
    }

    fn index(&self) -> usize {
        let mut displays = self.displays.iter();
        let shown = displays.position(|display| display.identity == self.target.display);
        shown.unwrap_or_default()
    }

    fn slide(&self, title: &'static str, part: fn(&mut HoleLook) -> &mut f32, works: bool) -> Row {
        let target = self.target.clone();
        Row::new(title).control(Slide {
            title,
            value: *part(&mut self.look.clone()),
            disabled: self.follows || !works,
            store: Callback::new(move |value: f32| target.look(|look| *part(look) = value)),
        })
    }

    fn toggle(
        &self,
        title: &'static str,
        part: fn(&mut HoleLook) -> &mut bool,
        works: bool,
    ) -> Row {
        let target = self.target.clone();
        Row::new(title).control(
            Toggle {
                label: title.into(),
                on: *part(&mut self.look.clone()),
                switch: Some(ControlSize::Mini),
                on_change: Callback::new(move |on: bool| target.look(|look| *part(look) = on)),
            }
            .disabled(self.follows || !works)
            .into_element(),
        )
    }

    fn form(&self) -> Form {
        let mut form = Form::new();
        if self.own_displays() {
            let shown = Some(self.target.display.clone());
            form = form.section(section(vec![display_row(self.display, shown)]));
        }
        form
    }

    fn with_target(&self, form: Form) -> Form {
        if self.holes.len() < 2 {
            return form;
        }
        let ids: Vec<u32> = self.holes.iter().map(|hole| hole.id).collect();
        let index = ids.iter().position(|id| Some(*id) == self.target.hole);
        let named = self.holes.iter().zip(1..).map(|(hole, number)| {
            let number: i32 = number;
            match hole.own {
                Some(_) => tr!("black-hole-numbered-own", number = number),
                None => tr!("black-hole-numbered", number = number),
            }
        });
        let general = std::iter::once(tr!("black-hole-general").to_owned());
        let mut chosen = self.chosen;
        let title = tr!("black-hole-configure");
        let row = Row::new(title).control(Pick {
            title,
            names: general.chain(named).collect(),
            chosen: index.map_or(0, |index| index + 1),
            disabled: false,
            store: Callback::new(move |index: usize| {
                chosen.set(
                    index
                        .checked_sub(1)
                        .and_then(|index| ids.get(index).copied()),
                );
                Ok(())
            }),
        });
        let Some(id) = self.target.hole else {
            let row = row.detail(tr!("black-hole-general-detail"));
            return form.section(section(vec![row]));
        };
        let target = self.target.clone();
        let title = tr!("black-hole-follows-general");
        let follows = Row::new(title).control(Toggle {
            label: title.into(),
            on: self.follows,
            switch: Some(ControlSize::Mini),
            on_change: Callback::new(move |follows: bool| {
                target.scene(|scene| {
                    let look = scene.look;
                    let holes = scene.holes.iter_mut();
                    for hole in holes.filter(|hole| hole.id == id) {
                        hole.own = (!follows).then_some(look);
                    }
                })
            }),
        });
        form.section(section(vec![row, follows]))
    }

    fn style_row(&self) -> Row {
        let mut names: Vec<String> = [
            tr!("hole-style-classic"),
            tr!("hole-style-living"),
            tr!("hole-style-unstable"),
            tr!("hole-style-film"),
            tr!("hole-style-curved-sky"),
        ]
        .map(str::to_owned)
        .into();
        let general = self.target.hole.is_none();
        let current = styles().iter().position(|style| {
            styled(&self.look, style) == self.look && (!general || style.behind == self.behind)
        });
        if current.is_none() {
            names.push(tr!("hole-style-custom").to_owned());
        }
        let title = tr!("black-hole-style");
        let target = self.target.clone();
        let alone = self.holes.first().filter(|_| self.holes.len() == 1);
        let alone = alone.map(|hole| hole.id);
        let (options, displays, index) =
            (self.options.clone(), self.displays.clone(), self.index());
        Row::new(title).control(Pick {
            title,
            chosen: current.unwrap_or(names.len() - 1),
            names,
            disabled: self.follows,
            store: Callback::new(move |chosen: usize| {
                let Some(style) = styles().get(chosen).copied() else {
                    return Ok(());
                };
                target.look(|look| *look = styled(look, &style))?;
                target.scene(|scene| {
                    if general {
                        scene.behind = style.behind;
                    }
                    if let Some(id) = alone {
                        place_hole(scene, id, place_on(&options, &displays, index, style.place));
                    }
                })
            }),
        })
    }

    fn colors(&self) -> Form {
        let mut first = vec![self.style_row()];
        if self.target.hole.is_none() {
            let title = match self.holes.len() {
                1 => tr!("black-hole-behind"),
                _ => tr!("black-holes-behind"),
            };
            let target = self.target.clone();
            first.push(
                Row::new(title).control(Pick {
                    title,
                    names: BEHINDS.map(|it| behind_name(it).to_owned()).into(),
                    chosen: BEHINDS
                        .iter()
                        .position(|it| *it == self.behind)
                        .unwrap_or_default(),
                    disabled: false,
                    store: Callback::new(move |index: usize| {
                        target.scene(|scene| scene.behind = BEHINDS[index])
                    }),
                }),
            );
        }
        let disc = self.look.disc_shown;
        let target = self.target.clone();
        let light = Light {
            light: self.look.light,
            behind: self.behind,
            ground: self.ground.clone(),
            dark: self.dark,
            store: Callback::new(move |light| target.look(|look| look.light = light)),
        };
        let row = Row::new(tr!("black-hole-light"));
        let row = match self.look.light {
            Some(_) => row,
            None => row.detail(tr!("light-wallpaper-detail")),
        };
        let light = row.control(light.disabled(self.follows || !disc).into_element());
        self.with_target(self.form())
            .section(section(first))
            .section(section(vec![
                light,
                self.slide(tr!("black-hole-brightness"), |it| &mut it.brightness, disc),
                self.toggle(tr!("black-hole-beamed"), |it| &mut it.beamed, disc),
            ]))
    }

    fn motion(&self, mut births: State<u32>, still: bool) -> Form {
        let title = tr!("black-hole-path");
        let (_, detail) = path_name(self.look.path);
        let target = self.target.clone();
        let path = Row::new(title).detail(detail).control(Pick {
            title,
            names: PATHS.map(|path| path_name(path).0.to_owned()).into(),
            chosen: PATHS
                .iter()
                .position(|path| *path == self.look.path)
                .unwrap_or_default(),
            disabled: self.follows,
            store: Callback::new(move |index: usize| target.look(|look| look.path = PATHS[index])),
        });
        let moves = self.look.path != HolePath::Still;
        let disc = self.look.disc_shown;
        let (birth, watch) = action(
            tr!("black-hole-birth"),
            tr!("black-hole-birth-detail"),
            tr!("black-hole-birth-watch"),
        );
        let watch = watch.disabled(still).on_press(move |_| {
            births.with_mut(|mut births| *births += 1);
            if !edits_lock() {
                let _ = edit_hole(|hole| hole.now = Some(HoleEvent::Birth));
            }
        });
        let title = tr!("black-hole-cinematic");
        let cinematic = Row::new(title)
            .detail(tr!("black-hole-cinematic-detail"))
            .control(Toggle {
                label: title.into(),
                on: self.options.cinematic,
                switch: Some(ControlSize::Mini),
                on_change: Callback::new(|on: bool| edit_hole(|hole| hole.cinematic = on)),
            });
        self.with_target(self.form())
            .section(section(vec![
                path,
                self.slide(tr!("black-hole-speed"), |it| &mut it.speed, moves),
            ]))
            .section(section(vec![
                self.slide(tr!("black-hole-living"), |it| &mut it.living, disc),
                self.slide(tr!("black-hole-unstable"), |it| &mut it.unstable, disc),
            ]))
            .section(section(vec![cinematic, birth.control(watch)]))
    }

    fn spread(&self) -> Form {
        let several = self.holes.len() > 1;
        let title = match several {
            true => tr!("black-holes-shown"),
            false => tr!("black-hole-shown"),
        };
        let spread = self.options.spread;
        let displays = self.displays.clone();
        let shown = self.target.display.clone();
        let mut chosen = self.chosen;
        let row = Row::new(title)
            .detail(spread_name(spread, several).1)
            .control(Pick {
                title,
                names: SPREADS
                    .map(|spread| spread_name(spread, several).0.to_owned())
                    .into(),
                chosen: SPREADS
                    .iter()
                    .position(|it| *it == spread)
                    .unwrap_or_default(),
                disabled: false,
                store: Callback::new(move |index: usize| {
                    chosen.set(None);
                    edit_hole(|hole| respread(hole, &displays, &shown, SPREADS[index]))
                }),
            });
        if self.displays.len() < 2 {
            return Form::new().section(section(vec![row]).footer(tr!("ink-one-display")));
        }
        let rows = self.displays.iter().map(|display| {
            let name = self.names.iter().find(|(it, _)| *it == display.identity);
            let name = name.map(|(_, name)| name.clone()).unwrap_or_default();
            let identity = display.identity.clone();
            Row::new(name.clone()).control(Toggle {
                label: name.into(),
                on: !self.options.hidden_on.contains(&display.identity),
                switch: Some(ControlSize::Mini),
                on_change: Callback::new(move |on: bool| {
                    edit_hole(|hole| {
                        hole.hidden_on.retain(|it| *it != identity);
                        if !on {
                            hole.hidden_on.push(identity.clone());
                        }
                    })
                }),
            })
        });
        let form = Form::new()
            .section(section(vec![row]))
            .section(section(rows.collect()).header(tr!("black-hole-shown-on")));
        if !self.own_displays() {
            return form;
        }
        let name = self
            .names
            .iter()
            .find(|(it, _)| *it == self.target.display)
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let (copy, button) = action(
            tr!("black-hole-copy"),
            tr!("black-hole-copy-detail", name = name),
            tr!("black-hole-copy-now"),
        );
        let shown = self.target.display.clone();
        let displays = self.displays.clone();
        let button = button.on_press(move |_| {
            let _ = edit_hole(|hole| {
                let mut scene = hole.on(&shown).clone();
                scene.holes.truncate(MOST_HOLES / displays.len());
                for display in &displays {
                    *hole.scene_mut(Some(&display.identity)) = scene.clone();
                }
            });
        });
        form.section(section(vec![copy.control(button)]))
    }

    fn count(&self) -> Section {
        let count = self.holes.len();
        let others = self.total() - count;
        let detail = match count {
            1 => tr!("black-hole-count-detail", most = MOST_HOLES),
            _ => tr!("black-hole-count-smaller").to_owned(),
        };
        let (target, displays, index) = (self.target.clone(), self.displays.clone(), self.index());
        let counted = Count {
            count,
            most: MOST_HOLES.saturating_sub(others).max(1),
            others,
            store: Callback::new(move |count: usize| {
                let _ = edit_hole(|hole| {
                    let layout = HoleLayout::new(hole, &displays, index);
                    let scene = hole.scene_mut(Some(&target.display));
                    put_count(scene, &layout, count, &mut chance());
                });
            }),
        };
        section(vec![
            Row::new(tr!("black-hole-count"))
                .detail(detail)
                .control(counted),
        ])
    }

    fn hole(&self) -> Form {
        let disc = self.look.disc_shown;
        let bends = !matches!(self.behind, Behind::Vortex | Behind::Black);
        let form = self
            .with_target(self.form().section(self.count()))
            .section(section(vec![
                self.slide(tr!("black-hole-size"), |it| &mut it.size, true),
                self.slide(tr!("black-hole-density"), |it| &mut it.density, true),
                self.slide(tr!("black-hole-bend"), |it| &mut it.bend, bends),
                self.slide(tr!("black-hole-tilt"), |it| &mut it.tilt, disc),
            ]))
            .section(
                section(vec![
                    self.toggle(tr!("black-hole-disc-shown"), |it| &mut it.disc_shown, true),
                    self.slide(tr!("black-hole-disc"), |it| &mut it.disc, disc),
                    self.slide(tr!("black-hole-grain"), |it| &mut it.grain, disc),
                ])
                .header(tr!("black-hole-disc-title")),
            );
        if self.holes.len() < 2 {
            return form;
        }
        let target = self.target.clone();
        if let Some(id) = target.hole {
            let number = self.holes.iter().position(|hole| hole.id == id);
            let number = number.unwrap_or_default() + 1;
            let (row, button) = action(
                tr!("black-hole-remove", number = number),
                tr!("black-hole-remove-detail"),
                tr!("black-hole-remove-now"),
            );
            let button = button.on_press(move |_| {
                let _ = target.scene(|scene| {
                    let mut holes = scene.shown();
                    holes.retain(|hole| hole.id != id);
                    put(scene, holes);
                });
            });
            return form.section(section(vec![row.control(button)]));
        }
        let (vary, varying) = action(
            tr!("black-hole-vary"),
            tr!("black-hole-vary-detail"),
            tr!("black-hole-vary-now"),
        );
        let (general, using) = action(
            tr!("black-hole-all-general"),
            tr!("black-hole-all-general-detail"),
            tr!("black-hole-all-general-now"),
        );
        let together = target.clone();
        let varying = varying.on_press(move |_| {
            let _ = target.scene(|scene| {
                let mut chance = chance();
                for hole in &mut scene.holes {
                    hole.own = Some(varied(&scene.look, &mut chance));
                }
            });
        });
        let using = using
            .disabled(self.holes.iter().all(|hole| hole.own.is_none()))
            .on_press(move |_| {
                let _ = together.scene(|scene| {
                    scene.holes.iter_mut().for_each(|hole| hole.own = None);
                });
            });
        form.section(
            section(vec![vary.control(varying), general.control(using)])
                .header(tr!("black-hole-all-together")),
        )
    }
}

#[derive(PartialEq)]
pub struct BlackHoleSheet {
    pub options: BlackHole,
    pub ground: Option<Tile>,
    pub dark: bool,
    pub display: State<Option<String>>,
    pub presented: State<bool>,
}

impl Component for BlackHoleSheet {
    fn render(&self) -> impl IntoElement {
        self.display.read();
        let chosen = use_state(|| None::<u32>);
        let births = use_state(|| 0_u32);
        let still = *use_reduced_motion().read();
        let only = only_display();
        let mut displays = desk_displays();
        let mut names = sharing_displays();
        if let Some(only) = &only {
            displays.retain(|display| display.identity == *only);
            names.retain(|(identity, _)| identity == only);
        }
        let first = names.first().map(|(identity, _)| identity.clone());
        let display = only.or(following_display()).or(first).unwrap_or_default();
        let scene = self.options.on(&display);
        let holes = scene.shown();
        let one = holes
            .iter()
            .find(|hole| holes.len() > 1 && Some(hole.id) == *chosen.read());
        let own = one.and_then(|hole| hole.own);
        let shown = Shown {
            look: own.unwrap_or(scene.look),
            behind: scene.behind,
            follows: one.is_some() && own.is_none(),
            ground: self.ground.clone(),
            dark: self.dark,
            target: Target {
                display,
                hole: one.map(|hole| hole.id),
            },
            options: self.options.clone(),
            displays,
            display: self.display,
            names,
            chosen,
            holes,
        };
        let tabs = TabView::new(tr!("black-hole-options"))
            .style(|_| TabViewStyle::tab_bar_only())
            .tab(
                Symbol::CircleHalf,
                tr!("wallpaper-colors"),
                page(shown.colors()),
            )
            .tab(
                Symbol::PlayCircle,
                tr!("ink-motion"),
                page(shown.motion(births, still)),
            )
            .tab(Symbol::Display, tr!("ink-displays"), page(shown.spread()))
            .tab(
                Symbol::OpticalDisc,
                tr!("black-hole-tab"),
                page(shown.hole()),
            );
        let desk = HoleDesk {
            options: self.options.clone(),
            several: shown.holes.len() > 1,
            chosen,
            index: shown.index(),
            displays: shown.displays,
            display: self.display,
            births: *births.read(),
            ground: self.ground.clone(),
            dark: self.dark,
        };
        animated_sheet(desk, tabs, self.presented, || {
            edit(|spot| Wallpaper::restore_animated(spot, BLACK_HOLE))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> HoleLayout {
        let display = SolarDisplay {
            id: 0,
            identity: String::new(),
            main: true,
            at: [0.0; 2],
            size: [1600.0, 1000.0],
        };
        HoleLayout::new(&BlackHole::default(), &[display], 0)
    }

    #[test]
    fn holes_are_added_beside_the_ones_there_and_the_newest_go_first() {
        let mut scene = HoleScene::default();
        put_count(&mut scene, &layout(), 4, &mut 7);
        let ids =
            |scene: &HoleScene| -> Vec<u32> { scene.shown().iter().map(|it| it.id).collect() };
        assert_eq!(ids(&scene), [0, 1, 2, 3]);
        assert_eq!(scene.holes[0].place, HoleScene::default().place);
        put_count(&mut scene, &layout(), 2, &mut 7);
        assert_eq!(ids(&scene), [0, 1]);
    }

    #[test]
    fn the_last_hole_left_keeps_the_look_it_had() {
        let mut scene = HoleScene::default();
        put_count(&mut scene, &layout(), 2, &mut 7);
        let own = varied(&scene.look, &mut 9);
        scene.holes[0].own = Some(own);
        put_count(&mut scene, &layout(), 1, &mut 7);
        assert_eq!((scene.look, scene.holes.len()), (own, 0));
    }
}
