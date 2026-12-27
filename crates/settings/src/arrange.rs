use std::borrow::Cow;
use std::collections::BTreeMap;

use bk::canvas::{Canvas as Drawing, CanvasContext};
use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use bk::style::Palette;
use config::{Displays, Layout, Place, joined, offers, overlaps, setup, snapped};
use ctdesign::SETTINGS;
use freya_engine::prelude::{Color4f, Paint, PaintStyle, PathEffect, SkRect};
use torin::prelude::{Area, Position};

use crate::localize::tr;
use crate::monitor::{Device, Kind, MENU_BAR_HEIGHT, Picture, foot, stand_room, stands};
use crate::wallpaper::{CARRIED_TILE, Carried};

const THUMBNAIL_WIDTH: f32 = SETTINGS.card_width as f32;
const THUMBNAIL_HEIGHT: f32 = SETTINGS.card_height as f32;
const GAP: f32 = SETTINGS.card_gap as f32;
const CANVAS_WIDTH: f32 = 7.0 * THUMBNAIL_WIDTH + 6.0 * GAP;
const CANVAS_HEIGHT: f32 = 4.0 * THUMBNAIL_HEIGHT + 2.0 * GAP;
const LONE_CANVAS_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT + 2.0 * GAP;
const CANVAS_FILL: f32 = 0.88;
const LARGEST_DISPLAY: f32 = 3.0 * THUMBNAIL_WIDTH;
const RESTING_LAYER: i16 = 1;
const CHOSEN_LAYER: i16 = 8;
const HELD_LAYER: i16 = 16;
const GHOST_CORNER: f32 = 6.0;
const GHOST_LINE: f32 = 1.5;
const GHOST_DASH: [f32; 2] = [5.0, 4.0];
const GHOST_FILL: f32 = 0.12;

#[derive(Clone, PartialEq)]
pub struct Screen {
    pub label: String,
    pub identity: String,
    pub size: (i32, i32),
    pub turn: i32,
    pub at: Place,
    pub main: bool,
    pub kind: Kind,
    pub picture: Option<Picture>,
}

impl Screen {
    fn natural(&self) -> (f32, f32) {
        let (width, height) = (self.size.0 as f32, self.size.1 as f32);
        match self.turn % 180 {
            0 => (width, height),
            _ => (height, width),
        }
    }
}

pub fn current_layout() -> (String, Layout) {
    let offered = offers();
    let identities: Vec<String> = offered
        .values()
        .map(|offer| offer.identity.clone())
        .collect();
    let mut layout = Displays::load().layout_for(&identities);
    let main = offered.values().find(|offer| offer.main);
    let origin = main.map_or((0, 0), |offer| offer.at);
    layout.main = main.map(|offer| offer.identity.clone());
    layout.at = offered
        .values()
        .filter(|offer| !layout.mirror.contains_key(&offer.identity))
        .map(|offer| {
            let place = (offer.at.0 - origin.0, offer.at.1 - origin.1);
            (offer.identity.clone(), place)
        })
        .collect();
    (setup(&identities), layout)
}

pub fn main_at_origin(screens: &[Screen]) -> BTreeMap<String, Place> {
    let origin = screens
        .iter()
        .find(|screen| screen.main)
        .map_or((0, 0), |screen| screen.at);
    screens
        .iter()
        .map(|screen| {
            let place = (screen.at.0 - origin.0, screen.at.1 - origin.1);
            (screen.identity.clone(), place)
        })
        .collect()
}

fn store(arranged: &[Screen]) {
    let (setup, mut layout) = current_layout();
    layout.main = arranged
        .iter()
        .find(|screen| screen.main)
        .map(|screen| screen.identity.clone());
    layout.at = main_at_origin(arranged);
    if let Err(error) = Displays::store_layout(&setup, &layout) {
        eprintln!("the arrangement was not saved: {error}");
    }
}

fn placed((left, top): (f32, f32)) -> Rect {
    rect().position(Position::new_absolute().left(left).top(top))
}

fn standing(screen: &Screen, screens: &[Screen]) -> bool {
    let size = (screen.size.0 as f32, screen.size.1 as f32);
    let (width, height) = foot(size);
    let region = (
        (
            screen.at.0 + ((size.0 - width) / 2.0) as i32,
            screen.at.1 + screen.size.1,
        ),
        (width as i32, height as i32),
    );
    stands(screen.kind, screen.turn)
        && !screens
            .iter()
            .any(|other| overlaps(region, (other.at, other.size)))
}

fn rejoined(mut screens: Vec<Screen>, anchor: usize) -> Vec<Screen> {
    if anchor >= screens.len() {
        return screens;
    }
    screens.swap(0, anchor);
    let places: Vec<(Place, Place)> = screens
        .iter()
        .map(|screen| (screen.at, screen.size))
        .collect();
    for (screen, at) in screens.iter_mut().zip(joined(&places)) {
        screen.at = at;
    }
    screens.swap(0, anchor);
    screens
}

pub fn turned(mut screens: Vec<Screen>, identity: &str, turn: i32) -> Vec<Screen> {
    let Some(index) = screens
        .iter()
        .position(|screen| screen.identity == identity)
    else {
        return screens;
    };
    let screen = &mut screens[index];
    let (width, height) = screen.size;
    if (screen.turn - turn) % 180 != 0 {
        screen.size = (height, width);
        screen.at.0 += (width - height) / 2;
        screen.at.1 += height - width;
    }
    screen.turn = turn;
    rejoined(screens, index)
}

fn global(event: &Event<PointerEventData>) -> (f32, f32) {
    let at = event.global_location();
    (at.x as f32, at.y as f32)
}

fn menu_bar() -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(MENU_BAR_HEIGHT))
        .background_style(ShapeStyle::Role(Role::OnSelectedContent))
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Display(usize),
    MenuBar(usize, (f32, f32)),
}

fn ghost(at: (f32, f32), size: (f32, f32)) -> Rect {
    let accent = Palette::current().selected_content;
    let revision = u64::from(size.0.to_bits()) << 32 | u64::from(size.1.to_bits());
    placed(at)
        .interactive(false)
        .layer(CHOSEN_LAYER + 1)
        .width(Size::px(size.0))
        .height(Size::px(size.1))
        .child(Element::from(Drawing::new(
            revision,
            move |context: &mut CanvasContext| {
                let area = SkRect::from_xywh(
                    GHOST_LINE,
                    GHOST_LINE,
                    context.width - 2.0 * GHOST_LINE,
                    context.height - 2.0 * GHOST_LINE,
                );
                let ink = |opacity| {
                    let mut paint =
                        Paint::new(Color4f::new(accent.r, accent.g, accent.b, opacity), None);
                    paint.set_anti_alias(true);
                    paint
                };
                let corner = GHOST_CORNER;
                context
                    .canvas
                    .draw_round_rect(area, corner, corner, &ink(GHOST_FILL));
                let mut line = ink(1.0);
                line.set_style(PaintStyle::Stroke);
                line.set_stroke_width(GHOST_LINE);
                line.set_path_effect(PathEffect::dash(&GHOST_DASH, 0.0));
                context.canvas.draw_round_rect(area, corner, corner, &line);
            },
        )))
}

#[derive(PartialEq)]
pub struct Arrangement {
    pub screens: Vec<Screen>,
    pub chosen: Option<String>,
    pub choose: Callback<Option<String>, ()>,
    pub hint: Element,
    pub carried: Option<Carried>,
}

type Slot = ((f32, f32), (f32, f32));

fn holds(((left, top), (width, height)): Slot, (x, y): (f32, f32)) -> bool {
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}

#[derive(Clone, Copy)]
struct Canvas {
    height: f32,
    factor: f32,
    origin: (f32, f32),
}

impl Canvas {
    fn fitting(screens: &[Screen]) -> Canvas {
        let left = screens.iter().map(|screen| screen.at.0).min().unwrap_or(0);
        let top = screens.iter().map(|screen| screen.at.1).min().unwrap_or(0);
        let right = screens
            .iter()
            .map(|screen| screen.at.0 + screen.size.0)
            .max()
            .unwrap_or(1);
        let bottom = screens
            .iter()
            .map(|screen| {
                let size = (screen.size.0 as f32, screen.size.1 as f32);
                let room = match standing(screen, screens) {
                    true => stand_room(size),
                    false => 0.0,
                };
                screen.at.1 + screen.size.1 + room as i32
            })
            .max()
            .unwrap_or(1);
        let (width, height) = ((right - left) as f32, (bottom - top) as f32);
        let widest = screens.iter().map(|screen| screen.size.0).max();
        let canvas = match screens.len() {
            1 => LONE_CANVAS_HEIGHT,
            _ => CANVAS_HEIGHT,
        };
        let factor = (CANVAS_WIDTH * CANVAS_FILL / width)
            .min(canvas * CANVAS_FILL / height)
            .min(LARGEST_DISPLAY / widest.unwrap_or(1) as f32);
        let origin = (
            (CANVAS_WIDTH - width * factor) / 2.0 - left as f32 * factor,
            (canvas - height * factor) / 2.0 - top as f32 * factor,
        );
        Canvas {
            height: canvas,
            factor,
            origin,
        }
    }

    fn slot(&self, screen: &Screen) -> Slot {
        let size = (
            screen.size.0 as f32 * self.factor,
            screen.size.1 as f32 * self.factor,
        );
        (self.point(screen.at), size)
    }

    fn point(&self, (x, y): Place) -> (f32, f32) {
        (
            self.origin.0 + x as f32 * self.factor,
            self.origin.1 + y as f32 * self.factor,
        )
    }

    fn place(&self, (x, y): (f32, f32)) -> Place {
        (
            ((x - self.origin.0) / self.factor).round() as i32,
            ((y - self.origin.1) / self.factor).round() as i32,
        )
    }
}

impl Component for Arrangement {
    fn render(&self) -> impl IntoElement {
        let mut screens = use_state(|| self.screens.clone());
        let mut published = use_state(|| self.screens.clone());
        if *published.peek() != self.screens {
            published.set(self.screens.clone());
            screens.set(self.screens.clone());
        }
        let mut held = use_state(|| None::<Held>);
        let mut dragged = use_state(|| false);
        let mut pressed = use_state(|| (0.0, 0.0));
        let mut pointer = use_state(|| (0.0, 0.0));
        let mut frame = use_state(Area::default);
        let shown = screens.read().clone();
        let lone = shown.len() < 2;
        let carried = self.carried;
        let canvas = Canvas::fitting(&shown);
        let holding = *held.read();
        let travel = match holding {
            Some(_) => {
                let (from, to) = (*pressed.read(), *pointer.read());
                (to.0 - from.0, to.1 - from.1)
            }
            None => (0.0, 0.0),
        };
        let landing = match holding {
            Some(Held::Display(index)) => shown.get(index).and_then(|screen| {
                let start = canvas.point(screen.at);
                let dropped = canvas.place((start.0 + travel.0, start.1 + travel.1));
                let others: Vec<(Place, Place)> = shown
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != index)
                    .map(|(_, screen)| (screen.at, screen.size))
                    .collect();
                let reach = (GAP / canvas.factor).round() as i32;
                snapped(dropped, screen.size, &others, reach)
            }),
            _ => None,
        };
        let mut resting = shown.clone();
        if let (Some(Held::Display(index)), Some(place)) = (holding, landing) {
            resting[index].at = place;
        }
        let under_bar = match holding {
            Some(Held::MenuBar(index, grabbed)) => shown.get(index).and_then(|screen| {
                let (x, y) = canvas.point(screen.at);
                let over = canvas.place((x + grabbed.0 + travel.0, y + grabbed.1 + travel.1));
                shown
                    .iter()
                    .position(|screen| overlaps((over, (1, 1)), (screen.at, screen.size)))
            }),
            _ => None,
        };
        let drop_display = {
            let resting = resting.clone();
            move || {
                held.set(None);
                if landing.is_none() {
                    return;
                }
                let main = resting
                    .iter()
                    .position(|screen| screen.main)
                    .unwrap_or_default();
                let arranged = rejoined(resting.clone(), main);
                store(&arranged);
                screens.set(arranged);
            }
        };
        let drop_menu_bar = move || {
            held.set(None);
            let Some(target) = under_bar else {
                return;
            };
            let mut screens = screens.write();
            for (position, screen) in screens.iter_mut().enumerate() {
                screen.main = position == target;
            }
            store(&screens);
        };
        let slots: Vec<(String, Slot)> = shown
            .iter()
            .map(|screen| (screen.identity.clone(), canvas.slot(screen)))
            .collect();
        let over = carried.and_then(|carried| carried.over.read().clone());
        let lit = under_bar
            .map(|target| shown[target].identity.clone())
            .or(over)
            .or(self.chosen.clone().filter(|_| !lone));
        let choose_none = self.choose.clone();
        let displays = shown.iter().enumerate().fold(
            rect()
                .width(Size::px(CANVAS_WIDTH))
                .height(Size::px(canvas.height))
                .a11y_role(AccessibilityRole::RadioGroup)
                .a11y_alt(tr!("displays"))
                .on_sized(move |event: Event<SizedEventData>| frame.set_if_modified(event.area))
                .on_press(move |_| choose_none.call(None))
                .on_pointer_down(move |event: Event<PointerEventData>| {
                    dragged.set(false);
                    pressed.set(global(&event));
                    pointer.set(global(&event));
                })
                .on_global_pointer_move(move |event: Event<PointerEventData>| {
                    let at = global(&event);
                    if held.peek().is_some() {
                        pointer.set(at);
                    }
                    if let Some(mut carried) = carried
                        && carried.tile.peek().is_some()
                    {
                        pointer.set(at);
                        let frame = *frame.peek();
                        let at = (at.0 - frame.min_x(), at.1 - frame.min_y());
                        let under = slots.iter().find(|(_, slot)| holds(*slot, at));
                        let under = under.map(|(identity, _)| identity.clone());
                        carried.over.set_if_modified(under);
                    }
                }),
            |area, (index, screen)| {
                let lifted = holding == Some(Held::Display(index));
                let carries_bar = screen.main && matches!(holding, Some(Held::MenuBar(..)));
                let (x, y) = canvas.point(screen.at);
                let (x, y) = match lifted {
                    true => (x + travel.0, y + travel.1),
                    false => (x, y),
                };
                let (_, slot) = canvas.slot(screen);
                let holds_bar = screen.main && matches!(holding, Some(Held::MenuBar(..)));
                let bar = (screen.main && !lone).then(|| {
                    let (dx, dy) = match holding {
                        Some(Held::MenuBar(..)) => travel,
                        _ => (0.0, 0.0),
                    };
                    let mut drop_menu_bar = drop_menu_bar;
                    menu_bar()
                        .position(Position::new_absolute().left(dx).top(dy))
                        .gesture(
                            DragGesture::new()
                                .on_changed(move |drag: DragValue| {
                                    let grabbed = drag.start_location;
                                    held.set_if_modified(Some(Held::MenuBar(index, grabbed)))
                                })
                                .on_ended(move |_: DragValue| drop_menu_bar()),
                        )
                        .into_element()
                });
                let chosen = lit.as_ref() == Some(&screen.identity);
                let natural = screen.natural();
                let device = Device {
                    kind: screen.kind,
                    size: (natural.0 * canvas.factor, natural.1 * canvas.factor),
                    turn: screen.turn,
                    center: (x + slot.0 / 2.0, y + slot.1 / 2.0),
                    standing: standing(&resting[index], &resting),
                    held: lifted,
                    layer: match (lifted || carries_bar, chosen) {
                        (true, _) => HELD_LAYER,
                        (_, true) => CHOSEN_LAYER,
                        _ => RESTING_LAYER,
                    },
                    faded: lit.is_some() && !chosen && !lifted && !holds_bar,
                    picture: screen.picture.clone(),
                    bar,
                };
                let choose = {
                    let (choose, identity) = (self.choose.clone(), screen.identity.clone());
                    move |event: Event<PressEventData>| {
                        event.stop_propagation();
                        if !std::mem::take(&mut *dragged.write()) {
                            choose.call(Some(identity.clone()));
                        }
                    }
                };
                let mut drop_display = drop_display.clone();
                let place = placed((x, y))
                    .key(&screen.identity)
                    .a11y_role(AccessibilityRole::RadioButton)
                    .a11y_alt(screen.label.clone())
                    .child(device)
                    .on_press(choose);
                area.child(match lone {
                    true => place,
                    false => place.gesture(
                        DragGesture::new()
                            .on_changed(move |_: DragValue| {
                                if held.peek().is_none() {
                                    dragged.set(true);
                                    held.set(Some(Held::Display(index)));
                                }
                            })
                            .on_ended(move |_: DragValue| {
                                if *held.peek() == Some(Held::Display(index)) {
                                    drop_display();
                                }
                            }),
                    ),
                })
            },
        );
        let displays = displays.maybe_child(
            landing
                .zip(match holding {
                    Some(Held::Display(index)) => shown.get(index),
                    _ => None,
                })
                .map(|(place, screen)| ghost(canvas.point(place), canvas.slot(screen).1)),
        );
        let named = shown
            .iter()
            .find(|screen| lone || Some(&screen.identity) == self.chosen.as_ref());
        let name = named.map_or(tr!("every-display").to_owned(), |screen| {
            screen.label.clone()
        });
        let carried_tile = carried.and_then(|carried| {
            let (tile, dark) = carried.tile.read().clone()?;
            let (x, y) = *pointer.read();
            let (width, height) = CARRIED_TILE;
            Some(
                rect()
                    .position(
                        Position::new_global()
                            .left(x - width / 2.0)
                            .top(y - height / 2.0),
                    )
                    .layer(Layer::Overlay)
                    .interactive(false)
                    .corner_radius(SETTINGS.card_radius as f32)
                    .overflow(Overflow::Clip)
                    .child(tile.picture(dark, CARRIED_TILE)),
            )
        });
        VStack::new()
            .spacing(SETTINGS.card_caption_gap as f32)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(displays)
            .child(Text::new(name).font(HEADLINE))
            .maybe_child((!lone).then(|| self.hint.clone()))
            .maybe_child(carried_tile)
    }
}

pub fn hint(text: impl Into<Cow<'static, str>>) -> Text {
    Text::new(text)
        .font(SETTINGS.card_caption_font)
        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Place = (1536, 960);

    fn screen(identity: &str, at: Place) -> Screen {
        Screen {
            label: identity.to_owned(),
            identity: identity.to_owned(),
            size: PANEL,
            turn: 0,
            at,
            main: false,
            kind: Kind::Monitor,
            picture: None,
        }
    }

    #[test]
    fn a_stand_shows_unless_another_display_covers_the_place_of_its_foot() {
        let above = screen("above", (0, 0));
        assert!(!standing(&above, &[screen("under", (700, PANEL.1))]));
        assert!(standing(&above, &[screen("corner", (1300, PANEL.1))]));
        assert!(standing(&above, &[screen("beside", (PANEL.0, 0))]));
        assert!(standing(&above, &[screen("over", (0, -PANEL.1))]));
    }

    #[test]
    fn a_turned_display_keeps_the_middle_of_its_lower_edge_and_the_others_touch_it_again() {
        let row = vec![
            screen("left", (0, 0)),
            screen("middle", (PANEL.0, 0)),
            screen("right", (2 * PANEL.0, 0)),
        ];
        let upright = turned(row.clone(), "middle", 90);
        let left = PANEL.0 + (PANEL.0 - PANEL.1) / 2;
        assert_eq!(upright[1].at, (left, PANEL.1 - PANEL.0));
        assert_eq!(upright[1].size, (PANEL.1, PANEL.0));
        assert_eq!(upright[0].at, (left - PANEL.0, 0));
        assert_eq!(upright[2].at, (left + PANEL.1, 0));
        let back = turned(upright, "middle", 0);
        for (now, before) in back.iter().zip(&row) {
            assert_eq!(now.at, before.at);
        }
    }

    #[test]
    fn the_stored_places_put_the_main_display_at_the_origin() {
        let places = main_at_origin(&[
            screen("panel", (0, 0)),
            Screen {
                main: true,
                ..screen("monitor", (1536, -200))
            },
        ]);
        assert_eq!(places["monitor"], (0, 0));
        assert_eq!(places["panel"], (-1536, 200));
    }
}
