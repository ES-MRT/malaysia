use std::collections::HashMap;
use std::rc::Rc;

use bk::menu::{MenuDelegate, MenuItem, pop_up_delegated};
use bk::style::text;
use bk::symbol::Image;
use bk::theme::{color, resolved};
use ctdesign::{BODY, Font, MENUBAR_HEIGHT, Rgba};
use design::{MENUBAR_MENU_GAP, MENUBAR_STATUS_ITEM_WIDTH, MENUBAR_TITLE_OPEN_OUTSET_X};
use freya_core::prelude::*;
use torin::prelude::{Area, Position, Size};

use super::ITEM_PADDING;
use super::system_menu::SYSTEM_SYMBOL;
use crate::localize::tr;
use crate::shared::base::keys::{opened_by_keys, use_lit};
use crate::shared::status::item::{Dismissed, Opened, Opener, close, show};

#[derive(PartialEq)]
pub(super) enum Heading {
    System,
    Text(String, Font),
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Pointer {
    at: Option<(f64, f64)>,
    resting: Option<(f64, f64)>,
}

#[derive(PartialEq)]
pub(super) struct Title {
    pub(super) focus: AccessibilityId,
    pub(super) heading: Heading,
    pub(super) index: usize,
    pub(super) count: usize,
    pub(super) menu_id: Option<String>,
    pub(super) items: Callback<(), Vec<MenuItem>>,
    pub(super) on_choose: Callback<String, ()>,
    pub(super) on_will_open: Callback<String, ()>,
    pub(super) opened: Opened,
    pub(super) summoned: State<Option<usize>>,
    pub(super) query: State<String>,
    pub(super) pointer: State<Pointer>,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
}

impl Component for Title {
    fn render(&self) -> impl IntoElement {
        let mut area = use_state(Area::default);
        let opened = self.opened;
        let id = format!("title-{}", self.index);
        let is_open = opened.read().as_ref().is_some_and(|(open, _)| *open == id);
        let open = opener(self);
        let ink = self.ink;
        let (heading, alt): (Element, &str) = match &self.heading {
            Heading::System => (
                Image::system(SYSTEM_SYMBOL).font(BODY).color(ink).into(),
                tr!("system"),
            ),
            Heading::Text(label, face) => (text(label.clone(), *face, ink).into(), label),
        };
        let lit = use_lit(self.focus) || is_open;
        let pill = lit.then(|| lit_pill(area.read().width(), self.pill));
        let (index, mut summoned) = (self.index, self.summoned);
        use_side_effect({
            let (id, open) = (id.clone(), open.clone());
            move || {
                if *summoned.read() == Some(index) {
                    summoned.set(None);
                    show(opened, id.clone(), *area.peek(), &open);
                }
            }
        });
        let press = {
            let (id, open) = (id.clone(), open.clone());
            move |_| {
                let shown = opened.peek().clone();
                match shown {
                    Some((shown, popup)) if shown == id => close(opened, popup),
                    _ => show(opened, id.clone(), *area.peek(), &open),
                }
            }
        };
        let open_by_keys = {
            let (id, open) = (id.clone(), open.clone());
            move || show(opened, id.clone(), *area.peek(), &open)
        };
        let mut pointer = self.pointer;
        let enter = move |event: Event<PointerEventData>| {
            if pointer.peek().resting == Some(event.global_location().to_tuple()) {
                return;
            }
            let other_open = opened
                .peek()
                .as_ref()
                .is_some_and(|(shown, _)| *shown != id);
            if other_open {
                show(opened, id.clone(), *area.peek(), &open);
            }
        };
        rect()
            .a11y_role(AccessibilityRole::MenuItem)
            .a11y_alt(alt)
            .a11y_id(self.focus)
            .a11y_focusable(true)
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| area.set_if_modified(event.area))
            .on_press(press)
            .on_key_down(opened_by_keys(open_by_keys))
            .on_pointer_enter(enter)
            .on_pointer_move(move |event: Event<PointerEventData>| {
                let at = Some(event.global_location().to_tuple());
                let resting = pointer
                    .peek()
                    .resting
                    .filter(|_| pointer.peek().resting == at);
                pointer.set(Pointer { at, resting });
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

pub(super) fn lit_pill(width: f32, fill: Rgba) -> Rect {
    let menu = resolved().menu;
    let top = (MENUBAR_HEIGHT as f32 - menu.bar_title_open_height) / 2.0;
    rect()
        .position(
            Position::new_absolute()
                .left(-MENUBAR_TITLE_OPEN_OUTSET_X)
                .top(top),
        )
        .width(Size::px(width + 2.0 * MENUBAR_TITLE_OPEN_OUTSET_X))
        .height(Size::px(menu.bar_title_open_height))
        .corner_radius(menu.bar_title_open_radius)
        .background(color(fill))
}

fn opener(title: &Title) -> Opener {
    let (items, on_choose, on_will_open) = (
        title.items.clone(),
        title.on_choose.clone(),
        title.on_will_open.clone(),
    );
    let (index, count, summoned, query) = (title.index, title.count, title.summoned, title.query);
    let pointer = title.pointer;
    let menu_id = title.menu_id.clone();
    Callback::new(move |(mut area, dismissed): (Area, Dismissed)| {
        if items.call(()).is_empty() {
            return None;
        }
        if let Some(id) = &menu_id {
            on_will_open.call(id.clone());
        }
        area.size.height += MENUBAR_MENU_GAP;
        let items = items.clone();
        let on_will_open = on_will_open.clone();
        let delegate = MenuDelegate {
            items: Rc::new(move || items.call(())),
            will_open: Rc::new(move |id: &str| on_will_open.call(id.to_owned())),
            step: Rc::new(move |step: i8| {
                let mut pointer = pointer;
                let at = pointer.peek().at;
                pointer.set(Pointer { at, resting: at });
                let mut summoned = summoned;
                let next = (index as isize + isize::from(step)).rem_euclid(count as isize);
                summoned.set(Some(next as usize));
            }),
            query,
        };
        Some(pop_up_delegated(
            area,
            on_choose.clone(),
            move || {
                let mut query = query;
                query.set(String::new());
                dismissed()
            },
            delegate,
        ))
    })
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
