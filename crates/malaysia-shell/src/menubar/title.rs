use bk::menu::{MenuItem, pop_up_tracking};
use bk::style::text;
use bk::symbol::Image;
use bk::theme::{color, resolved};
use ctdesign::{BODY, Font, MENUBAR_HEIGHT, MENUBAR_MENU_GAP, MENUBAR_TITLE_OPEN_OUTSET_X, Rgba};
use freya_core::prelude::*;
use torin::prelude::{Area, Position, Size};

use super::ITEM_PADDING;
use super::system_menu::{SYSTEM_SYMBOL, system_items};
use crate::localize::tr;
use crate::power::Allowed;

#[derive(PartialEq)]
pub(super) enum Heading {
    System(Allowed),
    Text(String, Font),
}

#[derive(PartialEq)]
pub(super) struct Title {
    pub(super) heading: Heading,
    pub(super) items: Vec<MenuItem>,
    pub(super) on_choose: Callback<String, ()>,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
}

impl Component for Title {
    fn render(&self) -> impl IntoElement {
        let mut area = use_state(Area::default);
        let mut open = use_state(|| false);
        let items = self.items.clone();
        let allowed = match self.heading {
            Heading::System(allowed) => Some(allowed),
            Heading::Text(..) => None,
        };
        let on_choose = self.on_choose.clone();
        let ink = self.ink;
        let (heading, alt): (Element, &str) = match &self.heading {
            Heading::System(_) => (
                Image::system(SYSTEM_SYMBOL).font(BODY).color(ink).into(),
                tr!("system"),
            ),
            Heading::Text(label, face) => (text(label.clone(), *face, ink).into(), label),
        };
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
                let items = allowed.map_or_else(|| items.clone(), system_items);
                if items.is_empty() {
                    return;
                }
                let mut title_and_gap = *area.peek();
                title_and_gap.size.height += MENUBAR_MENU_GAP;
                open.set(true);
                _ = pop_up_tracking(items.clone(), title_and_gap, on_choose.clone(), move || {
                    let mut open = open;
                    if let Some(mut open) = open.try_write() {
                        *open = false;
                    }
                });
            })
            .maybe_child(pill)
            .child(
                rect()
                    .height(Size::fill())
                    .padding(ITEM_PADDING)
                    .center()
                    .child(heading),
            )
    }
}
