use std::collections::BTreeMap;

use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use ctdesign::{BODY, HAIRLINE, Rgba, SETTINGS};
use cursetools::portrait::covering;
use malaysia_config::{Displays, Layout, Place, offers, overlaps, setup, snapped};
use malaysia_design::{SETTINGS_DISPLAY_CORNER, SETTINGS_DISPLAY_METAL, SETTINGS_DISPLAY_TURN_MS};

use crate::controls::use_wallpaper_miniature;
use torin::prelude::Position;

use crate::localize::tr;

const THUMBNAIL_WIDTH: f32 = SETTINGS.card_width as f32;
const THUMBNAIL_HEIGHT: f32 = SETTINGS.card_height as f32;
const GAP: f32 = SETTINGS.card_gap as f32;
const CANVAS_WIDTH: f32 = 6.0 * THUMBNAIL_WIDTH + 5.0 * GAP;
const CANVAS_HEIGHT: f32 = 4.0 * THUMBNAIL_HEIGHT + 3.0 * GAP;
const CANVAS_FILL: f32 = 0.8;
const SEAM: f32 = 2.0;
const CHOSEN_LAYER: i16 = 8;
const LETTER_SHARE: f32 = 0.6;
const MENU_BAR_HEIGHT: f32 = GAP;
const MONITOR_WIDTH: f32 = 2.0 * THUMBNAIL_WIDTH;
const MONITOR_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT;
const BEZEL: f32 = 3.0;
const STAND_AWAY: f32 = 0.15;
const SCREEN_CORNER: f32 = SETTINGS_DISPLAY_CORNER - BEZEL;
const BEZEL_COLOR: Rgba = Rgba::rgba8(0, 0, 0, 1.0);
const NECK_HEIGHT: f32 = 7.0;
const NECK_SHARE: f32 = 0.16;
const FOOT_HEIGHT: f32 = 2.0;
const STAND_HEIGHT: f32 = NECK_HEIGHT + FOOT_HEIGHT;
const FOOT_SHARE: f32 = 0.34;
const BASE_HEIGHT: f32 = 4.0;
const BASE_SHARE: f32 = 1.14;
const TURN: Animation = Animation::Spring {
    duration_ms: SETTINGS_DISPLAY_TURN_MS,
    bounce: 0.0,
};

#[derive(Clone, PartialEq)]
pub struct Screen {
    pub label: String,
    pub identity: String,
    pub size: (i32, i32),
    pub turn: i32,
    pub at: Place,
    pub main: bool,
    pub built_in: bool,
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
        let (width, height) = (self.0.size.0 as f32, self.0.size.1 as f32);
        let factor = (MONITOR_WIDTH / width).min(MONITOR_HEIGHT / height);
        let (width, height) = (width * factor, height * factor);
        let wallpaper = use_wallpaper_miniature()
            .map(|png| covering(png, width - 2.0 * BEZEL, height - 2.0 * BEZEL));
        VStack::new()
            .spacing(SETTINGS.card_caption_gap as f32)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(Device {
                size: (width, height),
                center: (0.0, 0.0),
                turn: self.0.turn,
                built_in: self.0.built_in,
                stacked: false,
                motion: TURN,
                fill: ShapeStyle::Color(BEZEL_COLOR),
                picture: wallpaper.map(IntoElement::into_element),
                bar: None,
                label: None,
            })
            .child(Text::new(self.0.label.clone()).font(Font {
                weight: SETTINGS.card_caption_selected_weight as u16,
                ..SETTINGS.card_caption_font
            }))
    }
}

fn outline() -> Border {
    Border::new()
        .width(HAIRLINE)
        .fill(color(SETTINGS_DISPLAY_METAL))
}

fn metal(width: f32, height: f32) -> Rect {
    rect()
        .width(Size::px(width))
        .height(Size::px(height))
        .background(color(SETTINGS_DISPLAY_METAL))
}

fn stacked(screen: &Screen, screens: &[Screen]) -> bool {
    let edge = (
        (screen.at.0, screen.at.1 + screen.size.1),
        (screen.size.0, 1),
    );
    screens
        .iter()
        .any(|below| overlaps(edge, (below.at, below.size)))
}

fn label_size(label: &str, width: f32) -> f32 {
    let longest = label.split(' ').map(|word| word.chars().count()).max();
    let room = width - 2.0 * BEZEL * 3.0;
    (room / (longest.unwrap_or(1) as f32 * LETTER_SHARE)).min(BODY.size as f32)
}

fn support_height(built_in: bool, stacked: bool) -> f32 {
    match (built_in, stacked) {
        (true, _) => BASE_HEIGHT,
        (false, false) => STAND_HEIGHT,
        (false, true) => 0.0,
    }
}

#[derive(PartialEq)]
struct Device {
    size: (f32, f32),
    center: (f32, f32),
    turn: i32,
    built_in: bool,
    stacked: bool,
    motion: Animation,
    fill: ShapeStyle,
    picture: Option<Element>,
    bar: Option<Element>,
    label: Option<Element>,
}

struct Turned {
    size: (f32, f32),
    reach: f32,
}

fn turned_within(room: (f32, f32), ratio: f32, degrees: f32) -> Turned {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let (sine, cosine) = (sine.abs(), cosine.abs());
    let height = (room.0 / (cosine * ratio + sine)).min(room.1 / (sine * ratio + cosine));
    Turned {
        size: (height * ratio, height),
        reach: height * (1.0 / cosine).min(ratio / sine),
    }
}

impl Component for Device {
    fn render(&self) -> impl IntoElement {
        let (width, height) = self.size;
        let turning = use_animated(self.turn as f32, self.motion) - self.turn as f32;
        let room = (
            use_animated(width, self.motion),
            use_animated(height, self.motion),
        );
        let elongation = use_animated(width.max(height) / width.min(height), self.motion);
        let left = use_animated(self.center.0, self.motion) - self.center.0;
        let top = use_animated(self.center.1, self.motion) - self.center.1;
        let out = use_animated(f32::from(u8::from(!self.stacked)), TURN);
        let ratio = match width > height {
            true => elongation,
            false => 1.0 / elongation,
        };
        let turned = turned_within(room, ratio, turning);
        let (width, height) = turned.size;
        let quarter = (turning.abs() / 90.0).min(1.0);
        let out = out * (1.0 - quarter.min(1.0 - quarter) / STAND_AWAY).max(0.0);
        let below = self.bar.as_ref().map_or(0.0, |_| MENU_BAR_HEIGHT);
        let long = width.max(height);
        let support = match self.built_in {
            true => metal(room.0 * BASE_SHARE, BASE_HEIGHT)
                .corner_radius(CornerRadius::new_symmetric(0.0, BASE_HEIGHT)),
            false => rect()
                .height(Size::px(STAND_HEIGHT * out))
                .overflow(Overflow::Clip)
                .offset_y(STAND_HEIGHT * (out - 1.0))
                .cross_align(Alignment::Center)
                .child(metal(long * NECK_SHARE, NECK_HEIGHT))
                .child(metal(long * FOOT_SHARE, FOOT_HEIGHT).corner_radius(FOOT_HEIGHT / 2.0)),
        };
        let panel =
            rect()
                .position(
                    Position::new_absolute()
                        .left((room.0 - width) / 2.0)
                        .top((room.1 - height) / 2.0),
                )
                .width(Size::px(width))
                .height(Size::px(height))
                .rotation(turning)
                .padding(BEZEL)
                .corner_radius(SETTINGS_DISPLAY_CORNER)
                .background_style(ShapeStyle::Role(Role::ContentBackground))
                .border(Border::new().width(BEZEL).fill(color(BEZEL_COLOR)))
                .border(outline())
                .child(
                    rect()
                        .expanded()
                        .corner_radius(SCREEN_CORNER)
                        .background_style(self.fill.clone())
                        .maybe_child(self.picture.clone().filter(|_| turning == 0.0).map(
                            |picture| {
                                rect()
                                    .expanded()
                                    .corner_radius(SCREEN_CORNER)
                                    .overflow(Overflow::Clip)
                                    .child(picture)
                            },
                        ))
                        .maybe_child(self.bar.clone().map(|bar| {
                            rect()
                                .position(Position::new_absolute().left(0.0).top(0.0))
                                .expanded()
                                .opacity(1.0 - quarter)
                                .child(bar)
                        })),
                );
        rect()
            .width(Size::px(self.size.0))
            .height(Size::px(
                self.size.1 + support_height(self.built_in, self.stacked),
            ))
            .cross_align(Alignment::Center)
            .offset_x(left)
            .offset_y(top + (self.size.1 - room.1) / 2.0)
            .child(
                rect()
                    .width(Size::px(room.0))
                    .height(Size::px(room.1))
                    .main_align(Alignment::Center)
                    .child(panel)
                    .maybe_child(self.label.clone().map(|label| {
                        rect()
                            .layer(1)
                            .padding((below, 2.0 * BEZEL, 0.0, 2.0 * BEZEL))
                            .child(label)
                    })),
            )
            .child(support.margin(((turned.reach - room.1) / 2.0, 0.0, 0.0, 0.0)))
    }
}

fn global(event: &Event<PointerEventData>) -> (f32, f32) {
    let at = event.global_location();
    (at.x as f32, at.y as f32)
}

fn menu_bar() -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(MENU_BAR_HEIGHT))
        .corner_radius(CornerRadius::new_symmetric(SCREEN_CORNER, 0.0))
        .background_style(ShapeStyle::Role(Role::OnSelectedContent))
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
            .map(|screen| screen.at.1 + screen.size.1)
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
        let mut selected = self.selected;
        let mut screens = use_state(|| self.screens.clone());
        let mut published = use_state(|| self.screens.clone());
        if *published.peek() != self.screens {
            published.set(self.screens.clone());
            screens.set(self.screens.clone());
        }
        let mut dragging = use_state(|| None::<(usize, bool, (f32, f32))>);
        let mut pressed = use_state(|| (0.0, 0.0));
        let mut pointer = use_state(|| (0.0, 0.0));
        let travelled = move || {
            let (from, to) = (*pressed.peek(), *pointer.peek());
            (to.0 - from.0, to.1 - from.1)
        };
        let shown = screens.read().clone();
        let canvas = Canvas::fitting(&shown);
        let moving = *dragging.read();
        let motion = match moving {
            Some(_) => Animation::None,
            None => TURN,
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
                    pointer.set(global(&event))
                }),
            |area, (index, screen)| {
                let (mut x, mut y) = canvas.point(screen.at);
                if let Some((_, false, (dx, dy))) = moving.filter(|moving| moving.0 == index) {
                    (x, y) = (x + dx, y + dy);
                }
                let (width, height) = (
                    screen.size.0 as f32 * canvas.factor,
                    screen.size.1 as f32 * canvas.factor,
                );
                let bar = screen.main.then(|| {
                    let (dx, dy) = match moving {
                        Some((_, true, offset)) => offset,
                        _ => (0.0, 0.0),
                    };
                    menu_bar()
                        .position(Position::new_absolute().left(dx).top(dy))
                        .gesture(
                            DragGesture::new()
                                .on_changed(move |_: DragValue| {
                                    dragging.set(Some((index, true, travelled())))
                                })
                                .on_ended(move |_: DragValue| {
                                    dragging.set(None);
                                    let (dx, dy) = travelled();
                                    let dropped = canvas.place((
                                        x + width / 2.0 + dx,
                                        y + BEZEL + MENU_BAR_HEIGHT / 2.0 + dy,
                                    ));
                                    let mut screens = screens.write();
                                    if let Some(target) = screens.iter().position(|screen| {
                                        overlaps(
                                            ((dropped.0, dropped.1), (1, 1)),
                                            (screen.at, screen.size),
                                        )
                                    }) {
                                        for (position, screen) in screens.iter_mut().enumerate() {
                                            screen.main = position == target;
                                        }
                                        store(&screens);
                                    }
                                }),
                        )
                });
                let chosen = screen.identity == self.chosen;
                let (fill, ink) = match chosen {
                    true => (Role::SelectedContent, Role::OnSelectedContent),
                    false => (Role::SystemFill, Role::Label),
                };
                let stacked = stacked(screen, &shown);
                let shape = (
                    (width - SEAM) / if screen.built_in { BASE_SHARE } else { 1.0 },
                    height - SEAM - support_height(screen.built_in, stacked),
                );
                let device = Device {
                    size: shape,
                    center: (x + width / 2.0, y + shape.1 / 2.0),
                    turn: screen.turn,
                    built_in: screen.built_in,
                    stacked,
                    motion,
                    fill: ShapeStyle::Role(fill),
                    picture: None,
                    bar: bar.map(IntoElement::into_element),
                    label: Some(
                        Text::new(screen.label.clone())
                            .line_limit(2)
                            .font_size(label_size(&screen.label, shape.0))
                            .width(Size::fill())
                            .text_align(TextAlign::Center)
                            .foreground_style(ShapeStyle::Role(ink))
                            .into_element(),
                    ),
                };
                let identity = screen.identity.clone();
                let mut choose = move || selected.set_if_modified(Some(identity.clone()));
                let layer = match moving {
                    Some((held, ..)) if held == index => 2 * CHOSEN_LAYER,
                    _ if chosen => CHOSEN_LAYER,
                    _ => 0,
                };
                area.child(
                    rect()
                        .key(&screen.identity)
                        .layer(layer)
                        .position(Position::new_absolute().left(x).top(y))
                        .width(Size::px(width - SEAM))
                        .height(Size::px(height - SEAM))
                        .cross_align(Alignment::Center)
                        .child(device)
                        .on_press(move |_| choose())
                        .gesture(
                            DragGesture::new()
                                .on_changed(move |_: DragValue| {
                                    if !matches!(*dragging.peek(), Some((_, true, _))) {
                                        dragging.set(Some((index, false, travelled())));
                                    }
                                })
                                .on_ended(move |_: DragValue| {
                                    if matches!(*dragging.peek(), Some((_, true, _))) {
                                        return;
                                    }
                                    dragging.set(None);
                                    let mut screens = screens.write();
                                    let start = canvas.point(screens[index].at);
                                    let (dx, dy) = travelled();
                                    let dropped = canvas.place((start.0 + dx, start.1 + dy));
                                    let others: Vec<(Place, Place)> = screens
                                        .iter()
                                        .enumerate()
                                        .filter(|(other, _)| *other != index)
                                        .map(|(_, screen)| (screen.at, screen.size))
                                        .collect();
                                    let reach = (GAP / canvas.factor).round() as i32;
                                    if let Some(place) =
                                        snapped(dropped, screens[index].size, &others, reach)
                                    {
                                        screens[index].at = place;
                                        store(&screens);
                                    }
                                }),
                        ),
                )
            },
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

    #[test]
    fn a_display_is_stacked_only_when_another_touches_its_lower_edge() {
        let screen = |at| Screen {
            label: String::new(),
            identity: String::new(),
            size: PANEL,
            turn: 0,
            at,
            main: false,
            built_in: false,
        };
        let above = screen((0, 0));
        assert!(stacked(&above, &[screen((700, PANEL.1))]));
        assert!(!stacked(&above, &[screen((PANEL.0, 0))]));
        assert!(!stacked(&above, &[screen((PANEL.0, PANEL.1))]));
        assert!(!stacked(&above, &[screen((0, -PANEL.1))]));
    }

    #[test]
    fn a_turning_display_stays_inside_its_room() {
        for degrees in 0..=90 {
            let turned = turned_within((160.0, 120.0), 16.0 / 9.0, degrees as f32);
            let (width, height) = turned.size;
            let (sine, cosine) = (degrees as f32).to_radians().sin_cos();
            assert!(cosine * width + sine * height <= 160.01);
            assert!(sine * width + cosine * height <= 120.01);
            assert!(turned.reach <= 120.01);
        }
        assert_eq!(
            turned_within((160.0, 90.0), 16.0 / 9.0, 0.0).size,
            (160.0, 90.0)
        );
    }

    #[test]
    fn the_stored_places_put_the_main_display_at_the_origin() {
        let screen = |identity: &str, at, main| Screen {
            label: identity.to_owned(),
            identity: identity.to_owned(),
            size: PANEL,
            turn: 0,
            at,
            main,
            built_in: false,
        };
        let places = main_at_origin(&[
            screen("panel", (0, 0), false),
            screen("monitor", (1536, -200), true),
        ]);
        assert_eq!(places["monitor"], (0, 0));
        assert_eq!(places["panel"], (-1536, 200));
    }
}
