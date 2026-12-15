use std::collections::HashMap;

use bk::menu::{MenuItem, pop_up_tracking};
use bk::style::text;
use bk::symbol::Image;
use bk::theme::{color, resolved};
use ctdesign::{
    BODY, Font, MENUBAR_HEIGHT, MENUBAR_MENU_GAP, MENUBAR_STATUS_ITEM_WIDTH,
    MENUBAR_TITLE_OPEN_OUTSET_X, Rgba,
};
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

pub(super) fn kept_titles(
    names: &[String],
    widths: &HashMap<String, f32>,
    (room, measured, measured_kept): &(f32, Vec<String>, usize),
) -> usize {
    let widths: Option<Vec<f32>> = names.iter().map(|name| widths.get(name).copied()).collect();
    match widths {
        Some(widths) if measured == names => {
            let shown: f32 = widths.iter().take(*measured_kept).sum();
            fitting_titles(&widths, room + shown - MENUBAR_STATUS_ITEM_WIDTH)
        }
        _ => names.len(),
    }
}

fn fitting_titles(widths: &[f32], space: f32) -> usize {
    let fitting = widths
        .iter()
        .scan(0.0, |taken, width| {
            *taken += width;
            Some(*taken)
        })
        .take_while(|taken| *taken <= space)
        .count();
    fitting.max(1).min(widths.len())
}

#[cfg(test)]
mod tests {
    use super::fitting_titles;

    #[test]
    fn trailing_menus_leave_first_and_the_app_menu_always_stays() {
        let widths = [60.0, 50.0, 40.0];
        assert_eq!(fitting_titles(&widths, f32::INFINITY), 3);
        assert_eq!(fitting_titles(&widths, 149.0), 2);
        assert_eq!(fitting_titles(&widths, 10.0), 1);
        assert_eq!(fitting_titles(&[], 10.0), 0);
    }
}
