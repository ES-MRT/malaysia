use std::rc::Rc;

use bk::gesture::{DragGesture, DragValue};
use bk::interaction::use_interaction;
use bk::prelude::*;
use config::{LOCK_CLOCK_STRETCH, LockScreen, lock_displays};
use ctdesign::SETTINGS;
use services::lock_layout::put;
use torin::prelude::Area;

use crate::arrange::{Screen, hint};
use crate::black_hole::ABOVE_THE_PICTURE;
use crate::controls::{WHITE, ask_shell, done_row, saved};
use crate::localize::tr;
use crate::lock_scene::{CORNER, Look, Miniature, Shown};
use crate::spots::{lock_chosen, seen_spots};
use crate::wallpaper::preview::preview_on;
use crate::wallpaper::use_shown;

const STAGE_HEIGHT: f32 = 222.0;
const FOOT_HEIGHT: f32 = 36.0;
const MAIN_ROOM: (f32, f32) = (384.0, 216.0);
const ALL_ROOM: (f32, f32) = (440.0, 180.0);
const LARGE_ROOM: (f32, f32) = (640.0, 400.0);
const PART_MARGIN: (f32, f32) = (4.0, 3.0);
const PART_CORNER: f32 = 7.0;
const RING: f32 = 1.5;
const WHOLE_RING_OPACITY: f32 = 0.5;
const ABOVE_THE_PARTS: i16 = 4;
const HANDLE: f32 = 22.0;
const HANDLE_DOT: f32 = 12.0;
const HANDLE_STEP: f32 = 0.1;

#[derive(Clone, Copy, PartialEq)]
pub enum Group {
    Clock,
    Wallpaper,
    Shown,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Stage {
    pub all: State<bool>,
    pub large: State<bool>,
    pub chooses_wallpaper: bool,
    pub go_to: State<Option<Group>>,
}

pub fn edit_on_screen() {
    ask_shell(&["lock", "--edit"]);
}

pub fn use_look(
    settings: &LockScreen,
    screens: &[Screen],
    account: String,
    picture: Option<Bytes>,
) -> Rc<Look> {
    let wallpapers = use_shown(lock_chosen(), || {
        let spots = seen_spots(None).into_iter();
        let shown = spots.map(|spot| (preview_on(&spot), spot.display));
        shown.collect::<Vec<_>>()
    });
    let displays = lock_displays().into_iter().filter_map(|identity| {
        let screen = screens.iter().find(|screen| screen.identity == identity)?;
        let mut wallpapers = wallpapers.iter();
        let on_display = wallpapers.find(|(_, on)| on.as_ref() == Some(&identity));
        Some(Shown {
            name: screen.label.clone(),
            size: Size2D::new(screen.size.0 as f32, screen.size.1 as f32),
            wallpaper: on_display?.0.clone(),
            identity,
        })
    });
    Rc::new(Look {
        settings: settings.clone(),
        displays: displays.collect(),
        account,
        picture,
    })
}

fn factor(displays: &[Shown], room: (f32, f32)) -> f32 {
    let gaps = SPACE_3 * displays.len().saturating_sub(1) as f32;
    let width: f32 = displays.iter().map(|shown| shown.size.width).sum();
    let height = displays.iter().map(|shown| shown.size.height);
    let height = height.fold(0.0, f32::max);
    ((room.0 - gaps) / width).min(room.1 / height)
}

#[derive(PartialEq)]
pub struct Header {
    pub look: Rc<Look>,
    pub own_wallpaper: bool,
    pub stage: Stage,
}

impl Header {
    fn words(&self, all: bool, only: Option<&Shown>) -> String {
        let chooses = self.stage.chooses_wallpaper;
        match (all, self.own_wallpaper, only) {
            (false, _, _) if chooses => tr!("lock-chosen-for-all").to_owned(),
            (false, _, _) => tr!("lock-press-a-part").to_owned(),
            (true, false, _) => tr!("lock-displays-share").to_owned(),
            (true, true, Some(only)) if chooses => {
                tr!("lock-changes-only-this", display = only.name.clone())
            }
            (true, true, Some(only)) => {
                tr!("lock-choose-changes-this", display = only.name.clone())
            }
            (true, true, None) if chooses => tr!("lock-click-only-that").to_owned(),
            (true, true, None) => tr!("lock-click-only-wallpaper").to_owned(),
        }
    }
}

impl Component for Header {
    fn render(&self) -> impl IntoElement {
        let mut all = self.stage.all;
        let several = self.look.displays.len() > 1;
        let shows_all = several && *all.read();
        let only = lock_chosen().only.read().clone();
        let only = only.and_then(|only| {
            let mut displays = self.look.displays.iter();
            displays.find(|shown| shown.identity == only)
        });
        let words = self.words(shows_all, only);
        let shown = match shows_all {
            true => AllDisplays {
                look: self.look.clone(),
                room: ALL_ROOM,
                only: self
                    .own_wallpaper
                    .then(|| only.map(|only| only.identity.clone())),
            }
            .into_element(),
            false => MainDisplay {
                look: self.look.clone(),
                stage: self.stage,
            }
            .into_element(),
        };
        let link = several.then(|| {
            let name = match shows_all {
                true => tr!("lock-show-main-display"),
                false => tr!("lock-show-all-displays"),
            };
            Button::new(name)
                .style(|style| ButtonStyle {
                    font: SETTINGS.card_caption_font,
                    height: SETTINGS.card_caption_font.line_height as f32,
                    ..style.link()
                })
                .on_press(move |_| {
                    all.toggle();
                    lock_chosen().only_on(None);
                })
        });
        let (look, large) = (self.look.clone(), self.stage.large);
        rect()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(STAGE_HEIGHT))
                    .center()
                    .child(shown),
            )
            .child(
                rect()
                    .height(Size::px(FOOT_HEIGHT))
                    .center()
                    .child(hint(words))
                    .maybe_child(link),
            )
            .sheet(large, move || {
                VStack::new()
                    .spacing(SPACE_3)
                    .child(AllDisplays {
                        look: look.clone(),
                        room: LARGE_ROOM,
                        only: None,
                    })
                    .child(done_row(large))
                    .into_element()
            })
    }
}

#[derive(PartialEq)]
struct AllDisplays {
    look: Rc<Look>,
    room: (f32, f32),
    only: Option<Option<String>>,
}

impl Component for AllDisplays {
    fn render(&self) -> impl IntoElement {
        let displays = &self.look.displays;
        let factor = factor(displays, self.room);
        let tiles = displays.iter().enumerate().map(|(index, shown)| {
            let only = self.only.as_ref();
            Tile {
                look: self.look.clone(),
                index,
                factor,
                chosen: only.map(|only| only.as_ref() == Some(&shown.identity)),
            }
            .into_element()
        });
        HStack::new()
            .spacing(SPACE_3)
            .cross_align(Alignment::End)
            .children(tiles)
    }
}

#[derive(PartialEq)]
struct Tile {
    look: Rc<Look>,
    index: usize,
    factor: f32,
    chosen: Option<bool>,
}

impl Component for Tile {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let Shown { name, identity, .. } = &self.look.displays[self.index];
        let picture = Miniature {
            look: self.look.clone(),
            index: self.index,
            factor: self.factor,
            stretch: None,
        };
        let framed = rect()
            .corner_radius(CORNER)
            .maybe(self.chosen == Some(true), |framed| {
                framed.border(
                    Border::new()
                        .width(2.0 * RING)
                        .alignment(BorderAlignment::Outer)
                        .fill(color(Palette::current().accent)),
                )
            })
            .child(picture);
        let framed = match self.chosen {
            None => framed,
            Some(chosen) => {
                let wanted = (!chosen).then(|| identity.clone());
                interaction
                    .focus_ring(interaction.attach(framed, true), CORNER)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(name.clone())
                    .on_press(move |_| lock_chosen().only_on(wanted.clone()))
            }
        };
        rect()
            .cross_align(Alignment::Center)
            .spacing(SPACE_1)
            .child(framed)
            .child(hint(name.clone()))
    }
}

#[derive(PartialEq)]
struct MainDisplay {
    look: Rc<Look>,
    stage: Stage,
}

impl Component for MainDisplay {
    fn render(&self) -> impl IntoElement {
        let mut pulled = use_state(|| None::<f32>);
        let settings = &self.look.settings;
        let stored = settings.shown_custom().clock_stretch;
        use_side_effect_with_deps(&stored, move |_| pulled.set_if_modified(None));
        let Some(main) = self.look.displays.first() else {
            return rect();
        };
        let factor = factor(std::slice::from_ref(main), MAIN_ROOM);
        let stretch = *pulled.read();
        let drawn = self.look.drawn(0, stretch);
        let placed = &drawn.placed;
        let size = main.size * factor;
        let whole = Area::new((0.0, 0.0).into(), size);
        let mut go_to = self.stage.go_to;
        let go = |group| Callback::new(move |()| go_to.set(Some(group)));
        let edit = Callback::new(|()| edit_on_screen());
        let clock = placed.clock.map(|clock| clock.area);
        let user = placed.user.map(|(user, _)| user);
        let song = placed.song.map(|(song, _)| song);
        let parts = [
            (clock, tr!("lock-edit-clock"), go(Group::Clock)),
            (placed.date, tr!("lock-edit-date"), go(Group::Clock)),
            (user, tr!("lock-edit-shown"), go(Group::Shown)),
            (placed.foot, tr!("lock-edit-shown"), go(Group::Shown)),
            (placed.row, tr!("lock-edit-widgets"), edit.clone()),
            (song, tr!("lock-edit-song"), edit),
        ];
        let parts = parts.into_iter().filter_map(|(area, label, press)| {
            Some(Part {
                area: (area? * factor).inflate(PART_MARGIN.0, PART_MARGIN.1),
                whole: false,
                label,
                press,
            })
        });
        let stretches = settings.customized && drawn.clock_stretches();
        let handle = placed.clock.filter(|_| stretches).map(|clock| {
            let bottom = clock.area.max_y() * factor + PART_MARGIN.1;
            Handle {
                center: (clock.area.center().x * factor, bottom),
                stretch: clock.stretch,
                height: clock.height * factor,
                pulled,
            }
        });
        rect()
            .width(Size::px(size.width))
            .height(Size::px(size.height))
            .child(Miniature {
                look: self.look.clone(),
                index: 0,
                factor,
                stretch,
            })
            .child(
                put(whole)
                    .layer(4 * ABOVE_THE_PICTURE)
                    .child(Part {
                        area: whole,
                        whole: true,
                        label: tr!("lock-edit-wallpaper"),
                        press: go(Group::Wallpaper),
                    })
                    .children(parts.map(IntoElement::into_element))
                    .maybe_child(handle),
            )
    }
}

#[derive(PartialEq)]
struct Part {
    area: Area,
    whole: bool,
    label: &'static str,
    press: Callback<(), ()>,
}

impl Component for Part {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let press = self.press.clone();
        let (corner, opacity) = match self.whole {
            true => (CORNER, WHOLE_RING_OPACITY),
            false => (PART_CORNER, 1.0),
        };
        let area = put(self.area)
            .layer(i16::from(!self.whole))
            .corner_radius(corner);
        let ringed = area.maybe(interaction.hovered(), |area| {
            area.border(
                Border::new()
                    .width(RING)
                    .alignment(BorderAlignment::Inner)
                    .fill(color(Rgba {
                        a: opacity,
                        ..WHITE
                    })),
            )
        });
        interaction
            .focus_ring(interaction.attach(ringed, true), corner)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(self.label)
            .on_press(move |_| press.call(()))
    }
}

fn within(stretch: f32) -> f32 {
    stretch.clamp(*LOCK_CLOCK_STRETCH.start(), *LOCK_CLOCK_STRETCH.end())
}

fn store_stretch(stretch: f32) {
    let mut custom = LockScreen::load().custom;
    custom.clock_stretch = stretch;
    let _ = saved("custom.clock-stretch", LockScreen::store_custom(&custom));
}

#[derive(PartialEq)]
struct Handle {
    center: (f32, f32),
    stretch: f32,
    height: f32,
    pulled: State<Option<f32>>,
}

impl Component for Handle {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let mut from = use_state(|| None::<f32>);
        let (stretch, height, mut pulled) = (self.stretch, self.height, self.pulled);
        let drag = DragGesture::new()
            .minimum_distance(0.0)
            .on_changed(move |value: DragValue| {
                let start = from.peek().unwrap_or(stretch);
                from.set_if_modified(Some(start));
                pulled.set_if_modified(Some(within(start + value.translation.1 / height)));
            })
            .on_ended(move |_| {
                from.set(None);
                if let Some(stretch) = *pulled.peek() {
                    store_stretch(stretch);
                }
            });
        let area = Area::new(
            (self.center.0 - HANDLE / 2.0, self.center.1 - HANDLE / 2.0).into(),
            Size2D::new(HANDLE, HANDLE),
        );
        let dot = rect()
            .width(Size::px(HANDLE_DOT))
            .height(Size::px(HANDLE_DOT))
            .corner_radius(HANDLE_DOT / 2.0)
            .background(color(WHITE))
            .border(
                Border::new()
                    .width(RING)
                    .alignment(BorderAlignment::Outer)
                    .fill(color(Palette::current().accent)),
            );
        let percent = |stretch: f32| f64::from((stretch * 100.0).round());
        let [least, most] = [LOCK_CLOCK_STRETCH.start(), LOCK_CLOCK_STRETCH.end()];
        let [now, least, most] = [stretch, *least, *most].map(percent);
        let handle = interaction
            .attach(put(area).layer(ABOVE_THE_PARTS), true)
            .center()
            .child(dot);
        interaction
            .focus_ring(handle, HANDLE / 2.0)
            .a11y_role(AccessibilityRole::Slider)
            .a11y_alt(tr!("lock-clock-height"))
            .a11y_builder(move |node| {
                node.set_numeric_value(now);
                node.set_min_numeric_value(least);
                node.set_max_numeric_value(most);
            })
            .on_key_down(move |event: Event<KeyboardEventData>| {
                let step = match event.key {
                    Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => HANDLE_STEP,
                    Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => -HANDLE_STEP,
                    _ => return,
                };
                event.prevent_default();
                event.stop_propagation();
                store_stretch(within(stretch + step));
            })
            .gesture(drag)
    }
}
