use std::collections::BTreeMap;

use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use ctdesign::{Rgba, SETTINGS};
use cursetools::portrait::covering;
use malaysia_config::{Displays, Layout, Place, offers, overlaps, setup, snapped};

use crate::controls::use_wallpaper_miniature;
use torin::prelude::Position;

use crate::localize::tr;

const THUMBNAIL_WIDTH: f32 = SETTINGS.card_width as f32;
const THUMBNAIL_HEIGHT: f32 = SETTINGS.card_height as f32;
const GAP: f32 = SETTINGS.card_gap as f32;
const RADIUS: f32 = SETTINGS.card_radius as f32;
const CANVAS_WIDTH: f32 = 6.0 * THUMBNAIL_WIDTH + 5.0 * GAP;
const CANVAS_HEIGHT: f32 = 4.0 * THUMBNAIL_HEIGHT + 3.0 * GAP;
const CANVAS_FILL: f32 = 0.8;
const SEAM: f32 = 2.0;
const MENU_BAR_HEIGHT: f32 = GAP;
const MONITOR_WIDTH: f32 = 2.0 * THUMBNAIL_WIDTH;
const MONITOR_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT;
const BEZEL: f32 = 3.0;
const BEZEL_COLOR: Rgba = Rgba::rgba8(0, 0, 0, 1.0);
const STAND_HEIGHT: f32 = 5.0;
const STAND_SHARE: f32 = 0.35;

#[derive(Clone, PartialEq)]
pub struct Screen {
    pub label: String,
    pub identity: String,
    pub size: (i32, i32),
    pub at: Place,
    pub main: bool,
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
        VStack::new()
            .spacing(SETTINGS.card_caption_gap as f32)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(monitor(
                width * factor,
                height * factor,
                use_wallpaper_miniature(),
            ))
            .child(Text::new(self.0.label.clone()).font(Font {
                weight: SETTINGS.card_caption_selected_weight as u16,
                ..SETTINGS.card_caption_font
            }))
    }
}

fn monitor(width: f32, height: f32, miniature: Option<Vec<u8>>) -> VStack {
    let (screen_width, screen_height) = (width - 2.0 * BEZEL, height - 2.0 * BEZEL);
    VStack::new()
        .spacing(0.0)
        .cross_align(Alignment::Center)
        .child(
            rect()
                .width(Size::px(width))
                .height(Size::px(height))
                .padding(BEZEL)
                .corner_radius(RADIUS)
                .background(color(BEZEL_COLOR))
                .child(
                    rect()
                        .width(Size::px(screen_width))
                        .height(Size::px(screen_height))
                        .corner_radius(RADIUS - BEZEL)
                        .overflow(Overflow::Clip)
                        .maybe_child(
                            miniature.map(|png| covering(png, screen_width, screen_height)),
                        ),
                ),
        )
        .child(
            rect()
                .width(Size::px(width * STAND_SHARE))
                .height(Size::px(STAND_HEIGHT))
                .corner_radius(STAND_HEIGHT / 2.0)
                .background(color(BEZEL_COLOR)),
        )
}

fn menu_bar() -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::px(MENU_BAR_HEIGHT))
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
        let shown = screens.read().clone();
        let canvas = Canvas::fitting(&shown);
        let moving = *dragging.read();
        let displays = shown.iter().enumerate().fold(
            rect()
                .width(Size::px(CANVAS_WIDTH))
                .height(Size::px(CANVAS_HEIGHT)),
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
                                .on_changed(move |value: DragValue| {
                                    dragging.set(Some((
                                        index,
                                        true,
                                        (value.translation.0, value.translation.1),
                                    )))
                                })
                                .on_ended(move |value: DragValue| {
                                    dragging.set(None);
                                    let dropped = canvas.place((
                                        x + width / 2.0 + value.translation.0,
                                        y + value.translation.1,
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
                let identity = screen.identity.clone();
                let mut choose = move || selected.set_if_modified(Some(identity.clone()));
                area.child(
                    rect()
                        .position(Position::new_absolute().left(x).top(y))
                        .width(Size::px(width - SEAM))
                        .height(Size::px(height - SEAM))
                        .corner_radius(RADIUS)
                        .overflow(Overflow::Clip)
                        .background_style(ShapeStyle::Role(fill))
                        .main_align(Alignment::Center)
                        .cross_align(Alignment::Center)
                        .child(
                            Text::new(screen.label.clone()).foreground_style(ShapeStyle::Role(ink)),
                        )
                        .maybe_child(bar)
                        .on_press(move |_| choose())
                        .gesture(
                            DragGesture::new()
                                .on_changed(move |value: DragValue| {
                                    if !matches!(*dragging.peek(), Some((_, true, _))) {
                                        dragging.set(Some((
                                            index,
                                            false,
                                            (value.translation.0, value.translation.1),
                                        )));
                                    }
                                })
                                .on_ended(move |value: DragValue| {
                                    if matches!(*dragging.peek(), Some((_, true, _))) {
                                        return;
                                    }
                                    dragging.set(None);
                                    let mut screens = screens.write();
                                    let start = canvas.point(screens[index].at);
                                    let dropped = canvas.place((
                                        start.0 + value.translation.0,
                                        start.1 + value.translation.1,
                                    ));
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
    fn the_stored_places_put_the_main_display_at_the_origin() {
        let screen = |identity: &str, at, main| Screen {
            label: identity.to_owned(),
            identity: identity.to_owned(),
            size: PANEL,
            at,
            main,
        };
        let places = main_at_origin(&[
            screen("panel", (0, 0), false),
            screen("monitor", (1536, -200), true),
        ]);
        assert_eq!(places["monitor"], (0, 0));
        assert_eq!(places["panel"], (-1536, 200));
    }
}
