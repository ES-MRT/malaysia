use std::collections::BTreeMap;

use bk::app::use_watched;
use bk::choices::ChoiceCards;
use bk::gesture::{DragGesture, DragValue};
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use ctdesign::{Rgba, SETTINGS};
use malaysia_config::{Displays, Layout, offers, setup, wallpaper_miniature_path};
use torin::prelude::Position;

use crate::localize::tr;

type Place = (i32, i32);

const THUMBNAIL_WIDTH: f32 = SETTINGS.card_width as f32;
const THUMBNAIL_HEIGHT: f32 = SETTINGS.card_height as f32;
const GAP: f32 = SETTINGS.card_gap as f32;
const RADIUS: f32 = SETTINGS.card_radius as f32;
const CANVAS_WIDTH: f32 = 4.0 * THUMBNAIL_WIDTH + 3.0 * GAP;
const CANVAS_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT + GAP;
const MENU_BAR_HEIGHT: f32 = GAP;
const MONITOR_WIDTH: f32 = 2.0 * THUMBNAIL_WIDTH;
const MONITOR_HEIGHT: f32 = 2.0 * THUMBNAIL_HEIGHT;
const BEZEL: f32 = 3.0;
const BEZEL_COLOR: Rgba = Rgba::rgba8(0, 0, 0, 1.0);
const STAND_HEIGHT: f32 = 5.0;
const STAND_SHARE: f32 = 0.35;

#[derive(Clone, PartialEq)]
pub struct Screen {
    pub name: String,
    pub identity: String,
    pub size: (i32, i32),
    pub at: Place,
    pub main: bool,
}

fn overlaps((at, size): (Place, Place), (other, other_size): (Place, Place)) -> bool {
    at.0 < other.0 + other_size.0
        && other.0 < at.0 + size.0
        && at.1 < other.1 + other_size.1
        && other.1 < at.1 + size.1
}

pub fn snapped(
    dropped: Place,
    size: Place,
    others: &[(Place, Place)],
    reach: i32,
) -> Option<Place> {
    let aligned = |free: i32, start: i32, length: i32, own: i32| {
        [start, start + length - own, start + (length - own) / 2]
            .into_iter()
            .filter(|edge| (edge - free).abs() <= reach)
            .min_by_key(|edge| (edge - free).abs())
            .unwrap_or(free)
    };
    let beside = |(at, other): (Place, Place)| {
        let y = dropped.1.clamp(at.1 - size.1 + 1, at.1 + other.1 - 1);
        let x = dropped.0.clamp(at.0 - size.0 + 1, at.0 + other.0 - 1);
        let (x, y) = (
            aligned(x, at.0, other.0, size.0),
            aligned(y, at.1, other.1, size.1),
        );
        [
            (at.0 + other.0, y),
            (at.0 - size.0, y),
            (x, at.1 + other.1),
            (x, at.1 - size.1),
        ]
    };
    let distance = |place: &Place| {
        let (dx, dy) = (
            i64::from(place.0 - dropped.0),
            i64::from(place.1 - dropped.1),
        );
        dx * dx + dy * dy
    };
    others
        .iter()
        .flat_map(|other| beside(*other))
        .filter(|place| !others.iter().any(|other| overlaps((*place, size), *other)))
        .min_by_key(distance)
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

#[derive(PartialEq)]
pub struct DisplayStrip {
    pub screens: Vec<Screen>,
    pub chosen: String,
    pub selected: State<Option<String>>,
}

impl Component for DisplayStrip {
    fn render_key(&self) -> DiffKey {
        let identities: Vec<&str> = self
            .screens
            .iter()
            .map(|screen| screen.identity.as_str())
            .collect();
        DiffKey::from(&(identities, &self.chosen))
    }

    fn render(&self) -> impl IntoElement {
        let screens = use_state(|| self.screens.clone());
        let mut arranging = use_state(|| false);
        let shown = screens.read().clone();
        let chosen = shown
            .iter()
            .position(|screen| screen.identity == self.chosen)
            .unwrap_or(usize::MAX);
        let choice = use_state(|| chosen);
        let identities: Vec<String> = shown.iter().map(|screen| screen.identity.clone()).collect();
        let mut selected = self.selected;
        use_side_effect(move || {
            if let Some(identity) = identities.get(*choice.read())
                && selected.peek().as_ref() != Some(identity)
            {
                selected.set(Some(identity.clone()));
            }
        });
        let miniature = use_watched(
            || wallpaper_miniature_path().into_iter().collect(),
            || wallpaper_miniature_path().and_then(|path| std::fs::read(path).ok()),
        );
        let miniature = miniature.read().clone();
        let tallest = shown.iter().map(|screen| screen.size.1).max().unwrap_or(1);
        let thumbnails = shown.iter().map(|screen| {
            let height = MONITOR_HEIGHT * screen.size.1 as f32 / tallest as f32;
            let width = (height * screen.size.0 as f32 / screen.size.1 as f32).min(MONITOR_WIDTH);
            (
                screen.name.clone(),
                monitor(width, height, miniature.clone()),
            )
        });
        let strip = match shown.len() > 1 {
            true => thumbnails
                .fold(
                    ChoiceCards::new(tr!("displays"), choice).style(|style| ChoiceCardsStyle {
                        card_size: (MONITOR_WIDTH, MONITOR_HEIGHT + STAND_HEIGHT),
                        ..style
                    }),
                    |cards, (name, thumbnail)| cards.option(name, rect().center().child(thumbnail)),
                )
                .into_element(),
            false => thumbnails
                .fold(VStack::new(), |strip, (name, thumbnail)| {
                    strip
                        .spacing(SETTINGS.card_caption_gap as f32)
                        .cross_align(Alignment::Center)
                        .child(thumbnail)
                        .child(Text::new(name).font(Font {
                            weight: SETTINGS.card_caption_selected_weight as u16,
                            ..SETTINGS.card_caption_font
                        }))
                })
                .into_element(),
        };
        VStack::new()
            .spacing(GAP)
            .cross_align(Alignment::Center)
            .width(Size::fill())
            .child(strip)
            .maybe_child(
                (shown.len() > 1)
                    .then(|| Button::new(tr!("arrange")).on_press(move |_| arranging.set(true))),
            )
            .sheet(arranging, move || {
                Arrangement { screens, arranging }.into_element()
            })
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
                            miniature
                                .map(|png| Image::data(png).frame(screen_width, screen_height)),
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
struct Arrangement {
    screens: State<Vec<Screen>>,
    arranging: State<bool>,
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
        let factor = (CANVAS_WIDTH / width).min(CANVAS_HEIGHT / height) / 2.0;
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
        let mut saved = self.screens;
        let mut arranging = self.arranging;
        let mut screens = use_state(|| saved.peek().clone());
        let mut dragging = use_state(|| None::<(usize, bool, (f32, f32))>);
        let canvas = Canvas::fitting(&saved.peek());
        let shown = screens.read().clone();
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
                                    }
                                }),
                        )
                });
                area.child(
                    rect()
                        .position(Position::new_absolute().left(x).top(y))
                        .width(Size::px(width))
                        .height(Size::px(height))
                        .corner_radius(RADIUS)
                        .overflow(Overflow::Clip)
                        .background_style(ShapeStyle::Role(Role::SelectedContent))
                        .main_align(Alignment::Center)
                        .cross_align(Alignment::Center)
                        .child(
                            Text::new(screen.name.clone())
                                .foreground_style(ShapeStyle::Role(Role::OnSelectedContent)),
                        )
                        .maybe_child(bar)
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
                                    }
                                }),
                        ),
                )
            },
        );
        VStack::new()
            .spacing(GAP)
            .child(Text::new(tr!("arrange-help")))
            .child(displays)
            .child(SheetButtons::new(
                tr!("cancel"),
                move |_| arranging.set(false),
                tr!("done"),
                move |_| {
                    let arranged = screens.peek().clone();
                    let (setup, mut layout) = current_layout();
                    layout.main = arranged
                        .iter()
                        .find(|screen| screen.main)
                        .map(|screen| screen.identity.clone());
                    layout.at = main_at_origin(&arranged);
                    if let Err(error) = Displays::store_layout(&setup, &layout) {
                        eprintln!("the arrangement was not saved: {error}");
                    }
                    saved.set(arranged);
                    arranging.set(false);
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Place = (1536, 960);
    const MONITOR: Place = (2560, 1440);

    #[test]
    fn a_display_dropped_on_another_moves_to_the_nearest_edge_and_touches_it() {
        assert_eq!(
            snapped((1000, 100), MONITOR, &[((0, 0), PANEL)], 0),
            Some((1536, 100))
        );
        assert_eq!(
            snapped((100, 800), MONITOR, &[((0, 0), PANEL)], 0),
            Some((100, 960))
        );
    }

    #[test]
    fn a_display_dropped_far_away_comes_back_to_touch_the_others_by_at_least_one_point() {
        assert_eq!(
            snapped((9000, -5000), MONITOR, &[((0, 0), PANEL)], 0),
            Some((1536, -1439))
        );
    }

    #[test]
    fn a_display_dropped_near_an_aligned_edge_or_centre_lines_up_with_it() {
        let panel = &[((0, 0), PANEL)];
        assert_eq!(snapped((1600, 30), MONITOR, panel, 40), Some((1536, 0)));
        assert_eq!(
            snapped((1600, -450), MONITOR, panel, 40),
            Some((1536, -480))
        );
        assert_eq!(
            snapped((1600, -260), MONITOR, panel, 40),
            Some((1536, -240))
        );
        assert_eq!(snapped((-490, 1000), MONITOR, panel, 40), Some((-512, 960)));
        assert_eq!(snapped((1600, 200), MONITOR, panel, 40), Some((1536, 200)));
    }

    #[test]
    fn the_stored_places_put_the_main_display_at_the_origin() {
        let screen = |identity: &str, at, main| Screen {
            name: identity.to_owned(),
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
