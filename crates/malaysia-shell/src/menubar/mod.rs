mod bus;
mod focus;
mod items;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use bk::menu::{MenuItem, pop_up_tracking};
use bk::platform::{RunError, Timers};
use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{
    BODY, Font, HEADLINE, MENUBAR_DARK_INK_ABOVE, MENUBAR_HEIGHT, MENUBAR_INK_OVER_DARK,
    MENUBAR_INK_OVER_LIGHT, MENUBAR_INSET_X, MENUBAR_ITEM_PADDING_X, MENUBAR_MENU_GAP,
    MENUBAR_TITLE_OPEN_OUTSET_X, MENUBAR_TITLE_OPEN_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_LIGHT, Rgba,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    Anchor, KeyboardInteractivity,
};

use crate::apps::App as DesktopApp;
use crate::layer::{self, Followed, Strip};
use crate::localize::tr;
use bus::{Request, use_app_menus};
pub use focus::MenuAddress;
use items::AppMenu;
use limitless::client::arrange::limitless_arrange_v1::limitless_arrange_v1::LimitlessArrangeV1;

const SYSTEM_SYMBOL: Symbol = Symbol::DesktopComputer;
const CLOCK_TICK: Duration = Duration::from_secs(1);
const ITEM_PADDING: Gaps = Gaps::new_symmetric(0.0, MENUBAR_ITEM_PADDING_X);

pub fn run() -> Result<(), RunError> {
    let strip = Strip {
        namespace: "menubar",
        anchor: Anchor::Top | Anchor::Left | Anchor::Right,
        size: (0, MENUBAR_HEIGHT as u32),
        exclusive_zone: MENUBAR_HEIGHT,
        keyboard: KeyboardInteractivity::OnDemand,
        plate: None,
    };
    layer::run(strip, |followed, strip| {
        AppComponent::new(Bar(followed, strip.arrange))
    })
}

struct Bar(Followed, Option<LimitlessArrangeV1>);

impl Bar {
    fn active_app(&self, names: &RefCell<HashMap<String, String>>) -> Option<String> {
        let toplevels = self.0.toplevels.read();
        let id = toplevels
            .iter()
            .find(|toplevel| toplevel.active && !toplevel.app_id.is_empty())
            .map(|toplevel| &toplevel.app_id)?;
        let mut names = names.borrow_mut();
        let name = names
            .entry(id.clone())
            .or_insert_with(|| DesktopApp::find(id).map_or_else(|| id.clone(), |app| app.name));
        Some(name.clone())
    }
}

impl App for Bar {
    fn render(&self) -> impl IntoElement {
        let (shown, requests) = use_app_menus(self.0.menu);
        let shown = shown.read().clone();
        let address = self.0.menu.read().clone();
        let current = shown.address == address.or_fushi();
        let names = use_hook(|| Rc::new(RefCell::new(HashMap::new())));
        let menus = window::with_window_menu(match self.active_app(&names) {
            Some(name) if address.service.is_empty() => titled(name, Vec::new()),
            Some(name) if current => titled(name, shown.menus),
            _ => shown.menus,
        });
        let arrange = self.1.clone();
        let toplevels = self.0.toplevels;
        let clock = use_clock();
        let palette = resolved().shell;
        let solid_pill = resolved().menu.bar_title_open_bg;
        let (fill, ink, pill) = if *self.0.over_full_screen.read() {
            let ink = palette.full_screen_text;
            (palette.full_screen_bar, ink, MENUBAR_TITLE_OPEN_OVER_DARK)
        } else if palette.bar.a == 0.0 {
            let (ink, pill) = ink_over_wallpaper(ctappearance::load_bar_luma())
                .unwrap_or((palette.text, solid_pill));
            (palette.bar, ink, pill)
        } else {
            (palette.bar, palette.text, solid_pill)
        };
        let choose = Callback::new(move |id: String| {
            if let Ok(id) = id.parse() {
                let _ = requests.unbounded_send(Request::Click(shown.address.clone(), id));
            } else if let Some((arrange, layout)) = arrange.as_ref().zip(window::arrangement(&id)) {
                arrange.arrange(layout);
            } else if id == "minimize"
                && let Some(toplevel) = toplevels.peek().iter().find(|toplevel| toplevel.active)
            {
                toplevel.minimize();
            }
        });
        let titles = menus.into_iter().enumerate().map(|(index, menu)| {
            let face = if index == 0 { HEADLINE } else { BODY };
            Title {
                heading: Heading::Text(menu.title, face),
                items: menu.items,
                on_choose: choose.clone(),
                ink,
                pill,
            }
            .into_element()
        });
        let time = (*clock.read())
            .map(|(hour, minute)| format!("{hour:02}:{minute:02}"))
            .unwrap_or_default();
        rect()
            .a11y_role(AccessibilityRole::MenuBar)
            .width(Size::fill())
            .height(Size::px(MENUBAR_HEIGHT as f32))
            .background(color(fill))
            .padding(Gaps::new_symmetric(0.0, MENUBAR_INSET_X))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .child(Title {
                heading: Heading::System,
                items: system_items(),
                on_choose: Callback::new(|_| {}),
                ink,
                pill,
            })
            .children(titles)
            .child(rect().width(Size::flex(1.0)))
            .child(rect().padding(ITEM_PADDING).child(text(time, BODY, ink)))
    }
}

fn titled(name: String, mut menus: Vec<AppMenu>) -> Vec<AppMenu> {
    if menus.first().is_none_or(|first| first.title != name) {
        let items = Vec::new();
        menus.insert(0, AppMenu { title: name, items });
    }
    menus
}

fn use_clock() -> State<Option<(u32, u32)>> {
    let clock = use_state(ctappearance::local_clock);
    use_hook(|| {
        Timers::get().every(CLOCK_TICK, move || {
            let mut clock = clock;
            clock.set_if_modified(ctappearance::local_clock());
        })
    });
    clock
}

fn system_items() -> Vec<MenuItem> {
    let pending = |id: &str, title: &'static str| MenuItem::action(id, title).with_enabled(false);
    vec![
        pending("about", tr!("about")),
        MenuItem::Separator,
        pending("settings", tr!("settings")),
        MenuItem::Separator,
        pending("sleep", tr!("sleep")),
        pending("restart", tr!("restart")),
        pending("shut-down", tr!("shut-down")),
    ]
}

#[derive(PartialEq)]
enum Heading {
    System,
    Text(String, Font),
}

#[derive(PartialEq)]
struct Title {
    heading: Heading,
    items: Vec<MenuItem>,
    on_choose: Callback<String, ()>,
    ink: Rgba,
    pill: Rgba,
}

impl Component for Title {
    fn render(&self) -> impl IntoElement {
        let mut area = use_state(Area::default);
        let mut open = use_state(|| false);
        let items = self.items.clone();
        let on_choose = self.on_choose.clone();
        let ink = self.ink;
        let (heading, alt): (Element, &str) = match &self.heading {
            Heading::System => (
                Image::system(SYSTEM_SYMBOL).font(BODY).color(ink).into(),
                tr!("system"),
            ),
            Heading::Text(label, face) => (text(label.clone(), *face, ink).into(), label),
        };
        // The pill overhangs the title cell, as the measured macOS 27 one does.
        let menu = resolved().menu;
        let pill = (*open.read()).then(|| {
            let top = (MENUBAR_HEIGHT as f32 - menu.bar_title_open_height) / 2.0;
            rect()
                .position(
                    Position::new_absolute()
                        .left(-MENUBAR_TITLE_OPEN_OUTSET_X)
                        .top(top),
                )
                .width(Size::px(
                    area.read().width() + 2.0 * MENUBAR_TITLE_OPEN_OUTSET_X,
                ))
                .height(Size::px(menu.bar_title_open_height))
                .corner_radius(menu.bar_title_open_radius)
                .background(color(self.pill))
        });
        rect()
            .a11y_role(AccessibilityRole::MenuItem)
            .a11y_alt(alt)
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| area.set_if_modified(event.area))
            .on_press(move |_| {
                if items.is_empty() {
                    return;
                }
                let mut title_and_gap = *area.peek();
                title_and_gap.size.height += MENUBAR_MENU_GAP;
                open.set(true);
                pop_up_tracking(items.clone(), title_and_gap, on_choose.clone(), move || {
                    let mut open = open;
                    if let Some(mut open) = open.try_write() {
                        *open = false;
                    }
                })
            })
            .maybe_child(pill)
            // Padded inside so the pill's absolute origin is the cell's own edge.
            .child(
                rect()
                    .height(Size::fill())
                    .padding(ITEM_PADDING)
                    .center()
                    .child(heading),
            )
    }
}

// A clear bar (macOS 27, Reduce Transparency off) reads over the wallpaper's top: its ink and open-title pill.
fn ink_over_wallpaper(luma: Option<f32>) -> Option<(Rgba, Rgba)> {
    luma.map(|luma| match luma > MENUBAR_DARK_INK_ABOVE {
        true => (MENUBAR_INK_OVER_LIGHT, MENUBAR_TITLE_OPEN_OVER_LIGHT),
        false => (MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK),
    })
}

#[cfg(test)]
mod ink_tests {
    use super::*;

    #[test]
    fn a_clear_bar_takes_dark_ink_over_a_light_wallpaper_and_white_over_a_dark_one() {
        let ink = |luma| ink_over_wallpaper(Some(luma)).map(|(ink, _)| ink);
        assert_eq!(ink(0.9), Some(MENUBAR_INK_OVER_LIGHT));
        assert_eq!(ink(0.1), Some(MENUBAR_INK_OVER_DARK));
        assert_eq!(ink_over_wallpaper(None), None);
    }

    #[test]
    fn the_sonoma_top_keeps_white_ink_as_on_macos_27() {
        let (ink, pill) = ink_over_wallpaper(Some(0.5178)).unwrap();
        assert_eq!(
            (ink, pill),
            (MENUBAR_INK_OVER_DARK, MENUBAR_TITLE_OPEN_OVER_DARK)
        );
    }
}
