use std::collections::BTreeMap;

use bk::canvas::{Canvas as Drawing, CanvasContext};
use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use bk::style::Palette;
use config::{Displays, Layout, Place, joined, offers, overlaps, setup, snapped};
use ctdesign::SETTINGS;
use freya_engine::prelude::{Color4f, Paint, PaintStyle, PathEffect, SkRect};
use torin::prelude::Position;

use crate::controls::use_wallpaper_miniature;
use crate::localize::tr;
use crate::monitor::{Device, Kind, MENU_BAR_HEIGHT, foot, stand_room, stands};

const THUMBNAIL_WIDTH: f32 = SETTINGS.card_width as f32;
const THUMBNAIL_HEIGHT: f32 = SETTINGS.card_height as f32;
const GAP: f32 = SETTINGS.card_gap as f32;
const CANVAS_WIDTH: f32 = 6.0 * THUMBNAIL_WIDTH + 5.0 * GAP;
const CANVAS_HEIGHT: f32 = 4.0 * THUMBNAIL_HEIGHT + 3.0 * GAP;
const CANVAS_FILL: f32 = 0.86;
const MONITOR_WIDTH: f32 = 2.0 * THUMBNAIL_WIDTH;
const MONITOR_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT;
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

#[derive(PartialEq)]
pub struct SingleDisplay(pub Screen);

impl Component for SingleDisplay {
    fn render(&self) -> impl IntoElement {
        let screen = &self.0;
        let (width, height) = (screen.size.0 as f32, screen.size.1 as f32);
        let factor = (MONITOR_WIDTH / width).min(MONITOR_HEIGHT / height);
        let natural = screen.natural();
        let size = (natural.0 * factor, natural.1 * factor);
        let (width, height) = (width * factor, height * factor);
        let (left, top) = ((MONITOR_WIDTH - width) / 2.0, MONITOR_HEIGHT - height);
        let device = Device {
            kind: screen.kind,
            size,
            turn: screen.turn,
            center: (left + width / 2.0, top + height / 2.0),
            standing: stands(screen.kind, screen.turn),
            held: false,
            layer: RESTING_LAYER,
            chosen: false,
            picture: use_wallpaper_miniature(),
            bar: None,
            label: None,
        };
        let room = match screen.kind {
            Kind::Laptop | Kind::Virtual => 0.0,
            _ => stand_room((MONITOR_WIDTH, MONITOR_HEIGHT)),
        };
        VStack::new()
            .spacing(SETTINGS.card_caption_gap as f32)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(
                rect()
                    .width(Size::px(MONITOR_WIDTH))
                    .height(Size::px(MONITOR_HEIGHT + room))
                    .child(placed((left, top)).child(device)),
            )
            .child(Text::new(screen.label.clone()).font(Font {
                weight: SETTINGS.card_caption_selected_weight as u16,
                ..SETTINGS.card_caption_font
            }))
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
    pub chosen: String,
    pub selected: State<Option<String>>,
}

#[derive(Clone, Copy)]
struct Canvas {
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
        let factor = (CANVAS_WIDTH / width).min(CANVAS_HEIGHT / height) * CANVAS_FILL;
        let origin = (
            (CANVAS_WIDTH - width * factor) / 2.0 - left as f32 * factor,
            (CANVAS_HEIGHT - height * factor) / 2.0 - top as f32 * factor,
        );
        Canvas { factor, origin }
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
        let selected = self.selected;
        let mut screens = use_state(|| self.screens.clone());
        let mut published = use_state(|| self.screens.clone());
        if *published.peek() != self.screens {
            published.set(self.screens.clone());
            screens.set(self.screens.clone());
        }
        let mut held = use_state(|| None::<Held>);
        let mut pressed = use_state(|| (0.0, 0.0));
        let mut pointer = use_state(|| (0.0, 0.0));
        let shown = screens.read().clone();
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
        let displays = shown.iter().enumerate().fold(
            rect()
                .width(Size::px(CANVAS_WIDTH))
                .height(Size::px(CANVAS_HEIGHT))
                .on_pointer_down(move |event: Event<PointerEventData>| {
                    pressed.set(global(&event));
                    pointer.set(global(&event));
                })
                .on_global_pointer_move(move |event: Event<PointerEventData>| {
                    if held.peek().is_some() {
                        pointer.set(global(&event));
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
                let slot = (
                    screen.size.0 as f32 * canvas.factor,
                    screen.size.1 as f32 * canvas.factor,
                );
                let bar = screen.main.then(|| {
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
                let chosen = match under_bar {
                    Some(target) => target == index,
                    None => screen.identity == self.chosen,
                };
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
                    chosen,
                    picture: None,
                    bar,
                    label: Some(screen.label.clone()),
                };
                let choose = {
                    let identity = screen.identity.clone();
                    move || {
                        let mut selected = selected;
                        selected.set_if_modified(Some(identity.clone()));
                    }
                };
                let pick = choose.clone();
                let mut drop_display = drop_display.clone();
                area.child(
                    placed((x, y))
                        .key(&screen.identity)
                        .child(device)
                        .on_press(move |_| choose())
                        .gesture(
                            DragGesture::new()
                                .on_changed(move |_: DragValue| {
                                    if held.peek().is_none() {
                                        pick();
                                        held.set(Some(Held::Display(index)));
                                    }
                                })
                                .on_ended(move |_: DragValue| {
                                    if *held.peek() == Some(Held::Display(index)) {
                                        drop_display();
                                    }
                                }),
                        ),
                )
            },
        );
        let displays = displays.maybe_child(
            landing
                .zip(match holding {
                    Some(Held::Display(index)) => shown.get(index),
                    _ => None,
                })
                .map(|(place, screen)| {
                    ghost(
                        canvas.point(place),
                        (
                            screen.size.0 as f32 * canvas.factor,
                            screen.size.1 as f32 * canvas.factor,
                        ),
                    )
                }),
        );
        VStack::new()
            .spacing(GAP)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(displays)
            .child(
                Text::new(tr!("arrange-help"))
                    .font(SETTINGS.card_caption_font)
                    .foreground_style(ShapeStyle::Role(Role::SecondaryLabel)),
            )
    }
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
