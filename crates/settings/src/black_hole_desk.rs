use std::sync::{Arc, Mutex, PoisonError};

use bk::animation::use_reduced_motion;
use bk::canvas::{AnimatedCanvas, CanvasContext, Drawing, use_drawing};
use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use config::{BlackHole, HoleScene, HoleSpread};
use ctdesign::{LIST_GROUP, Rgba, SPACE_1, SPACE_2};
use freya_engine::prelude::{Color4f, Paint, PaintStyle, PathEffect, SkRect};
use people::Still;
use shaders::{BlackHoleStage, HoleSpot, SolarDisplay, place_on};
use torin::prelude::Gaps;

use crate::animated::{DESK, Desk, desk_displays, pixel_areas};
use crate::black_hole::{ABOVE_THE_PICTURE, ground_key, ground_still};
use crate::black_hole_sheet::{move_hole, place_hole};
use crate::controls::{BLACK, WHITE};
use crate::live::{Live, Stage};
use crate::localize::tr;
use crate::shaders::over;
use crate::wallpaper::{Tile, choose_display};

const KEY_STEP: f32 = 0.02;
const HINT_SHADE: f32 = 0.55;
const REACH: f32 = 1.6;
const LEAST_REACH: f32 = 6.0;
const CIRCLE: f32 = 1.5;
const CIRCLE_GAP: f32 = 3.0;
const CIRCLE_DASH: [f32; 2] = [5.0, 3.0];
const CIRCLE_LINES: [(f32, f32, f32); 2] = [(4.0, 0.0, 0.5), (2.0, 1.0, 1.0)];

type Area = ([u32; 4], f32);

#[derive(Clone, Default)]
struct Spots(Arc<Mutex<Vec<Vec<HoleSpot>>>>);

impl PartialEq for Spots {
    fn eq(&self, other: &Spots) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Spots {
    fn put(&self, spots: Vec<Vec<HoleSpot>>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = spots;
    }

    fn on(&self, display: usize) -> Vec<HoleSpot> {
        let spots = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        spots.get(display).cloned().unwrap_or_default()
    }

    fn at(&self, areas: &[Area], at: [f32; 2]) -> Option<(usize, HoleSpot)> {
        let display = areas.iter().position(|([x, y, width, height], _)| {
            (*x as f32..(x + width) as f32).contains(&at[0])
                && (*y as f32..(y + height) as f32).contains(&at[1])
        })?;
        let spots = self.on(display);
        if let [alone] = spots[..] {
            return Some((display, alone));
        }
        let away = |spot: &HoleSpot| {
            let ([x, y], ring) = placed(spot, &areas[display]);
            (x - at[0]).hypot(y - at[1]) / (ring * REACH).max(LEAST_REACH)
        };
        let near = spots.into_iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        near.filter(|spot| away(spot) <= 1.0)
            .map(|spot| (display, spot))
    }
}

fn placed(spot: &HoleSpot, ([x, y, width, height], _): &Area) -> ([f32; 2], f32) {
    let (width, height) = (*width as f32, *height as f32);
    (
        [
            *x as f32 + spot.at[0] * width,
            *y as f32 + spot.at[1] * height,
        ],
        spot.ring * height,
    )
}

#[derive(Clone, PartialEq)]
pub struct BlackHoleView {
    options: BlackHole,
    displays: Vec<SolarDisplay>,
    areas: Vec<Area>,
    spots: Spots,
    births: u32,
    moving: bool,
    size: (f32, f32),
    ground: Option<Tile>,
    dark: bool,
}

impl BlackHoleView {
    pub fn tile(options: &BlackHole, size: (f32, f32), ground: Option<Tile>, dark: bool) -> Self {
        let display = desk_displays().into_iter().next();
        let scene = display.map_or(&options.scene, |display| options.on(&display.identity));
        let mut view = BlackHoleView {
            options: BlackHole {
                scene: HoleScene {
                    behind: scene.behind,
                    look: scene.look,
                    ..HoleScene::default()
                },
                ..BlackHole::default()
            },
            displays: vec![SolarDisplay {
                id: 0,
                identity: String::new(),
                main: true,
                at: [0.0; 2],
                size: [size.0.into(), size.1.into()],
            }],
            areas: Vec::new(),
            spots: Spots::default(),
            births: 0,
            moving: false,
            size,
            ground,
            dark,
        };
        let (width, height) = view.pixels();
        view.areas = vec![([0, 0, width, height], 0.0)];
        view
    }
}

impl Stage for BlackHoleView {
    type Drawing = (BlackHoleStage, BlackHoleView);

    fn open(&self) -> Option<Self::Drawing> {
        let Still {
            width,
            height,
            pixels,
        } = ground_still(self.ground.as_ref(), self.dark);
        let displays = self.displays.clone();
        let stage = BlackHoleStage::new(&self.options, displays, pixels.to_vec(), (width, height))?;
        Some((stage, self.clone()))
    }

    fn follow(&self, (stage, shown): &mut Self::Drawing) {
        if shown.displays != self.displays {
            stage.set_displays(self.displays.clone());
        }
        stage.hole.swarms.follow(&self.options);
        if shown.births != self.births {
            stage.hole.swarms.birth();
        }
        if !self.moving {
            stage.hole.swarms.settle();
        }
        shown.clone_from(self);
    }

    fn picture((stage, shown): &mut Self::Drawing, delta: f32) -> Option<Vec<u8>> {
        let picture = stage.desk(delta, shown.pixels(), &shown.areas).ok();
        let spots = shown.displays.iter().enumerate().map(|(index, display)| {
            match shown.options.hidden_on.contains(&display.identity) {
                true => Vec::new(),
                false => stage.hole.swarms.spots(index),
            }
        });
        shown.spots.put(spots.collect());
        picture
    }

    fn moving(&self) -> bool {
        self.moving
    }

    fn size(&self) -> (f32, f32) {
        self.size
    }

    fn key(&self) -> DiffKey {
        ground_key(self.ground.as_ref(), self.dark)
    }
}

struct Circle {
    spots: Spots,
    areas: Vec<Area>,
    hole: Option<u32>,
    only: Option<usize>,
}

impl Drawing for Circle {
    fn draw(&mut self, context: &mut CanvasContext, _: f32) {
        let canvas = context.canvas;
        let areas = self.areas.iter().enumerate();
        for (display, area) in areas.filter(|(it, _)| self.only.is_none_or(|only| only == *it)) {
            let spots = self.spots.on(display);
            let Some(spot) = spots.iter().find(|spot| Some(spot.id) == self.hole) else {
                continue;
            };
            let (center, ring) = placed(spot, area);
            let [x, y, width, height] = area.0.map(|side| side as f32);
            canvas.save();
            canvas.clip_rect(SkRect::from_xywh(x, y, width, height), None, true);
            for (thick, light, opacity) in CIRCLE_LINES {
                let mut line = Paint::new(Color4f::new(light, light, light, opacity), None);
                line.set_anti_alias(true);
                line.set_style(PaintStyle::Stroke);
                line.set_stroke_width(thick);
                line.set_path_effect(PathEffect::dash(&CIRCLE_DASH, 0.0));
                let radius = ring * CIRCLE + CIRCLE_GAP;
                canvas.draw_circle((center[0], center[1]), radius, &line);
            }
            canvas.restore();
        }
    }
}

#[derive(PartialEq)]
struct ChosenCircle {
    spots: Spots,
    areas: Vec<Area>,
    hole: Option<u32>,
    only: Option<usize>,
}

impl Component for ChosenCircle {
    fn render(&self) -> impl IntoElement {
        let circle = Circle {
            spots: self.spots.clone(),
            areas: self.areas.clone(),
            hole: self.hole,
            only: self.only,
        };
        let drawn = use_drawing(|| Circle {
            spots: Spots::default(),
            areas: Vec::new(),
            hole: None,
            only: None,
        });
        drawn.replace(circle);
        AnimatedCanvas::new(drawn).paused(self.hole.is_none())
    }
}

#[derive(Clone, PartialEq)]
struct Moved {
    display: usize,
    id: u32,
    from: [f32; 2],
    place: Option<[f32; 2]>,
}

#[derive(PartialEq)]
pub struct HoleDesk {
    pub options: BlackHole,
    pub several: bool,
    pub chosen: State<Option<u32>>,
    pub index: usize,
    pub displays: Vec<SolarDisplay>,
    pub display: State<Option<String>>,
    pub births: u32,
    pub ground: Option<Tile>,
    pub dark: bool,
}

impl Component for HoleDesk {
    fn render(&self) -> impl IntoElement {
        let spots = use_hook(Spots::default);
        let mut moved = use_state(|| None::<Moved>);
        let mut held = use_state(|| false);
        let mut known = use_state(|| self.options.clone());
        if *known.peek() != self.options {
            known.set(self.options.clone());
            if !*held.peek() {
                moved.set(None);
            }
        }
        let mut hinted = use_state(|| true);
        let interaction = use_interaction();
        let own = self.options.spread == HoleSpread::Own && self.displays.len() > 1;
        let areas = pixel_areas(&self.displays, (DESK.0 as u32, DESK.1 as u32));
        let mut options = BlackHole {
            now: None,
            ..self.options.clone()
        };
        if let Some(moved) = &*moved.read()
            && let Some(place) = moved.place
            && let Some(display) = self.displays.get(moved.display)
        {
            place_hole(options.scene_mut(Some(&display.identity)), moved.id, place);
        }
        let displays = self.displays.clone();
        let (stored, all) = (self.options.clone(), self.displays.clone());
        let mut put = move |hole: Moved, by: [f32; 2]| {
            let part = [0, 1].map(|axis| hole.from[axis] + by[axis]);
            let place = place_on(&stored, &all, hole.display, part);
            hinted.set_if_modified(false);
            if let Some(display) = all.get(hole.display) {
                let _ = move_hole(&display.identity, hole.id, place);
            }
            moved.set(Some(Moved {
                place: Some(place),
                ..hole
            }));
        };
        let mut nudge = put.clone();
        let (several, mut chosen, display) = (self.several, self.chosen, self.display);
        let (under, touched) = (spots.clone(), areas.clone());
        let drag = DragGesture::new()
            .minimum_distance(0.0)
            .on_changed(move |value: DragValue| {
                if !*held.peek() {
                    held.set(true);
                    let (across, down) = value.start_location;
                    let found = under.at(&touched, [across, down]);
                    chosen.set_if_modified(found.filter(|_| several).map(|(_, spot)| spot.id));
                    if let Some((at, _)) = found
                        && own
                        && let Some(shown) = displays.get(at)
                    {
                        choose_display(display, Some(shown.identity.clone()));
                    }
                    moved.set(found.map(|(display, spot)| Moved {
                        display,
                        id: spot.id,
                        from: spot.at,
                        place: None,
                    }));
                }
                let grabbed = moved.peek().clone();
                if let Some(hole) = grabbed
                    && value.translation != (0.0, 0.0)
                {
                    let ([_, _, width, height], _) = touched[hole.display];
                    let (across, down) = value.translation;
                    put(hole, [across / width as f32, down / height as f32]);
                }
            })
            .on_ended(move |_| held.set(false));
        let hint = hinted.read().then(|| {
            let text = match self.several {
                true => tr!("black-holes-drag"),
                false => tr!("black-hole-drag"),
            };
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
                                Text::new(text)
                                    .font(CAPTION)
                                    .foreground_style(ShapeStyle::Color(WHITE)),
                            ),
                    ),
            )
            .layer(ABOVE_THE_PICTURE)
        });
        let live = BlackHoleView {
            options,
            areas: Vec::new(),
            displays: self.displays.clone(),
            spots: spots.clone(),
            births: self.births,
            moving: !*use_reduced_motion().read(),
            size: DESK,
            ground: self.ground.clone(),
            dark: self.dark,
        };
        let live = BlackHoleView {
            areas: pixel_areas(&self.displays, live.pixels()),
            ..live
        };
        let hole = *self.chosen.read();
        let circle = ChosenCircle {
            spots: spots.clone(),
            areas,
            hole: hole.filter(|_| self.several),
            only: own.then_some(self.index),
        };
        let picture = rect()
            .width(Size::px(DESK.0))
            .height(Size::px(DESK.1))
            .child(Live(live))
            .child(over(circle).layer(ABOVE_THE_PICTURE))
            .maybe_child(hint);
        let desk = rect().gesture(drag).child(Desk {
            displays: self.displays.clone(),
            display: self.display,
            picks: own,
            live: picture.into_element(),
        });
        let index = self.index;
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
                let placed = spots.on(index);
                let mut placed = placed.iter();
                let spot = placed.find(|spot| !several || Some(spot.id) == hole);
                if let Some(spot) = spot {
                    let hole = Moved {
                        display: index,
                        id: spot.id,
                        from: spot.at,
                        place: None,
                    };
                    nudge(hole, by);
                }
            })
            .child(desk);
        interaction.focus_ring(focusable, LIST_GROUP.radius)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_finds_the_nearest_hole_and_far_from_all_of_them_finds_none() {
        let areas = [([0, 0, 200, 100], 0.0), ([210, 0, 100, 100], 0.0)];
        let spot = |id, across| HoleSpot {
            id,
            at: [across, 0.5],
            ring: 0.1,
        };
        let spots = Spots::default();
        spots.put(vec![vec![spot(1, 0.2), spot(2, 0.8)], vec![spot(3, 0.5)]]);
        let found = |at| {
            spots
                .at(&areas, at)
                .map(|(display, spot)| (display, spot.id))
        };
        assert_eq!(found([45.0, 52.0]), Some((0, 1)));
        assert_eq!(found([155.0, 45.0]), Some((0, 2)));
        assert_eq!(found([100.0, 50.0]), None);
        assert_eq!(found([215.0, 5.0]), Some((1, 3)));
        assert_eq!(found([205.0, 5.0]), None);
    }
}
