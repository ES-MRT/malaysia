use std::collections::BTreeMap;

use bk::app::{Shortcut, use_watched};
use bk::prelude::*;
use config::{MenuBar, Wallpaper, domain_path, offers};
use ctdesign::{LIST_GROUP, SPACE_2};
use shaders::SolarDisplay;
use torin::prelude::{Content, Position};

use crate::arrange::hint;
use crate::black_hole::ABOVE_THE_PICTURE;
use crate::controls::{StoredSwitch, embedded, saved, use_synced};
use crate::displays::screens;
use crate::localize::tr;
use crate::monitor::{BareScreens, bare_screen};
use crate::spots::{edits_lock, sharing_displays};

pub const DESK: (f32, f32) = (500.0, 170.0);
const DESK_GAP: f32 = 4.0;
const TABS_HEIGHT: f32 = 316.0;

pub fn aimed_sheet(sheet: impl IntoElement + 'static) -> Element {
    let note = match (edits_lock(), Wallpaper::has_own_on_lock()) {
        (true, _) => tr!("wallpaper-options-lock"),
        (false, true) => tr!("wallpaper-options-desktop"),
        (false, false) => tr!("wallpaper-options-both"),
    };
    VStack::new()
        .spacing(SPACE_2)
        .child(hint(note))
        .child(sheet)
        .into_element()
}

pub fn section(rows: Vec<Row>) -> Section {
    rows.into_iter().fold(Section::new(), Section::row)
}

pub fn page(title: &'static str, form: Form) -> impl IntoElement {
    ScrollView::new()
        .key(title)
        .expanded()
        .child(embedded(form))
}

#[derive(PartialEq)]
struct DisplayPopup {
    displays: Vec<(String, String)>,
    shown: Option<String>,
    display: State<Option<String>>,
}

impl Component for DisplayPopup {
    fn render(&self) -> impl IntoElement {
        let shown = self
            .displays
            .iter()
            .position(|(identity, _)| Some(identity) == self.shown.as_ref())
            .unwrap_or_default();
        let (displays, display) = (self.displays.clone(), self.display);
        let shown = use_synced(shown, move |index: usize| {
            let mut display = display;
            display.set(displays.get(index).map(|(identity, _)| identity.clone()));
            Ok(())
        });
        let popup = PopUpButton::new(tr!("wallpaper-display"), shown);
        let names = self.displays.iter().map(|(_, name)| name.clone());
        names.fold(popup, PopUpButton::item)
    }
}

pub fn display_row(display: State<Option<String>>, shown: Option<String>) -> Row {
    let displays = sharing_displays();
    Row::new(tr!("wallpaper-display")).control(DisplayPopup {
        shown: shown.or(displays.first().map(|(it, _)| it.clone())),
        displays,
        display,
    })
}

pub fn menu_bar_row() -> Option<Row> {
    let bar = use_watched(|| vec![domain_path("menubar")], MenuBar::load);
    let row = Row::new(tr!("animated-menu-bar"))
        .detail(tr!("animated-menu-bar-detail"))
        .control(StoredSwitch {
            domain: "menubar",
            key: "wallpaper",
            label: tr!("animated-menu-bar"),
            on: bar.read().wallpaper,
        });
    (!edits_lock()).then_some(row)
}

pub fn desk_displays() -> Vec<SolarDisplay> {
    let named = sharing_displays();
    screens(&offers(), &BTreeMap::new())
        .into_iter()
        .filter(|screen| named.iter().any(|(it, _)| *it == screen.identity))
        .zip(0..)
        .map(|(screen, id)| SolarDisplay {
            id,
            identity: screen.identity,
            main: screen.main,
            at: [screen.at.0.into(), screen.at.1.into()],
            size: [screen.size.0.into(), screen.size.1.into()],
        })
        .collect()
}

fn areas(displays: &[SolarDisplay]) -> Vec<[f32; 4]> {
    let first = |axis: usize| {
        let starts = displays.iter().map(|display| display.at[axis]);
        starts.fold(f64::INFINITY, f64::min)
    };
    let last = |axis: usize| {
        let ends = displays.iter();
        let ends = ends.map(|display| display.at[axis] + display.size[axis]);
        ends.fold(f64::NEG_INFINITY, f64::max)
    };
    let (left, top) = (first(0), first(1));
    let (width, height) = ((last(0) - left) as f32, (last(1) - top) as f32);
    let factor = (DESK.0 / width).min(DESK.1 / height);
    let (inset_x, inset_y) = (
        (DESK.0 - width * factor) / 2.0,
        (DESK.1 - height * factor) / 2.0,
    );
    let area = |display: &SolarDisplay| {
        [
            (inset_x + (display.at[0] - left) as f32 * factor + DESK_GAP).round(),
            (inset_y + (display.at[1] - top) as f32 * factor + DESK_GAP).round(),
            (display.size[0] as f32 * factor - 2.0 * DESK_GAP).round(),
            (display.size[1] as f32 * factor - 2.0 * DESK_GAP).round(),
        ]
    };
    displays.iter().map(area).collect()
}

pub fn pixel_areas(displays: &[SolarDisplay], pixels: (u32, u32)) -> Vec<([u32; 4], f32)> {
    let scale = pixels.0 as f32 / DESK.0;
    let screen = |[x, y, width, height]: [f32; 4]| {
        let ([left, top, across, down], corner) = bare_screen((width, height));
        let first = |at: f32| (at * scale).floor() as u32;
        let last = |at: f32| (at * scale).ceil() as u32;
        let (left, top) = (x + left, y + top);
        let (from_x, from_y) = (first(left), first(top));
        let size = [last(left + across) - from_x, last(top + down) - from_y];
        ([from_x, from_y, size[0], size[1]], corner * scale)
    };
    areas(displays).into_iter().map(screen).collect()
}

#[derive(PartialEq)]
pub struct Desk {
    pub displays: Vec<SolarDisplay>,
    pub display: State<Option<String>>,
    pub picks: bool,
    pub live: Element,
}

impl Component for Desk {
    fn render(&self) -> impl IntoElement {
        let named = sharing_displays();
        let chosen = self.display.read().clone();
        let chosen = chosen.or_else(|| named.first().map(|(it, _)| it.clone()));
        let (picks, mut display) = (self.picks, self.display);
        let areas = areas(&self.displays);
        let mut shown = self.displays.iter().map(|shown| Some(&shown.identity));
        let ringed = shown.position(|it| picks && it == chosen.as_ref());
        let choices = areas.iter().zip(&self.displays).filter(|_| picks);
        let choices: Vec<Element> = choices
            .map(|(&[x, y, width, height], shown)| {
                let identity = shown.identity.clone();
                let name = named.iter().find(|(it, _)| *it == identity);
                let name = name.map(|(_, name)| name.clone()).unwrap_or_default();
                rect()
                    .layer(2 * ABOVE_THE_PICTURE)
                    .position(Position::new_absolute().left(x).top(y))
                    .width(Size::px(width))
                    .height(Size::px(height))
                    .a11y_alt(name)
                    .a11y_role(AccessibilityRole::Button)
                    .on_press(move |_| display.set(Some(identity.clone())))
                    .into_element()
            })
            .collect();
        let screens = BareScreens {
            areas,
            chosen: ringed,
        };
        rect()
            .width(Size::px(DESK.0))
            .height(Size::px(DESK.1))
            .child(
                rect()
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(screens),
            )
            .children(choices)
            .maybe_child(
                (!self.displays.is_empty())
                    .then(|| rect().layer(ABOVE_THE_PICTURE).child(self.live.clone())),
            )
    }
}

pub fn animated_sheet(
    desk: impl IntoElement,
    tabs: TabView,
    mut presented: State<bool>,
    restore: impl Fn() -> std::io::Result<()> + 'static,
) -> VStack {
    let restore = Button::new(tr!("animated-restore")).on_press(move |_| {
        let _ = saved("the wallpaper's options", restore());
    });
    VStack::new()
        .spacing(LIST_GROUP.radius)
        .width(Size::px(DESK.0))
        .content(Content::flex())
        .child(rect().width(Size::fill()).center().child(desk))
        .child(
            rect()
                .width(Size::fill())
                .height(Size::px(TABS_HEIGHT))
                .child(tabs),
        )
        .child(
            HStack::new()
                .width(Size::fill())
                .padding(SPACE_2)
                .child(restore)
                .child(Spacer::new())
                .child(
                    Button::new(tr!("done"))
                        .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                        .on_press(move |_| presented.set(false)),
                ),
        )
}
