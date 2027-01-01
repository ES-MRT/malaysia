use std::rc::Rc;
use std::time::Duration;

use bk::extension::connection;
use bk::platform::{
    PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupHandle, PopupId, PopupSpec, Popups,
};
use bk::prelude::TemplateRenderingMode;
use bk::style::text;
use bk::symbol::Image;
use bk::theme::{color, over_glass, resolved};
use config::SpaceLayout;
use ctdesign::{CAPTION, HEADLINE, MENU_POPOVER};
use design::{
    MENUBAR_LAYOUT_CARD_GAP, MENUBAR_LAYOUT_CARD_GENERAL, MENUBAR_LAYOUT_CARD_HOVER,
    MENUBAR_LAYOUT_CARD_PADDING, MENUBAR_LAYOUT_CARD_PREVIEW_MS, MENUBAR_LAYOUT_CARD_SYMBOL,
    MENUBAR_LAYOUT_CARD_TILE, MENUBAR_LAYOUT_CARD_TITLE, shell_palette,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use torin::prelude::{Alignment, Direction, Gaps, Size};

use super::spaces::shown;
use crate::localize::tr;
use crate::shared::orders::SPACES;
use crate::shared::status::item::Dismissed;

const PER_LINE: usize = 3;
const GENERAL: usize = SpaceLayout::ALL.len();

#[derive(Clone, PartialEq)]
pub(super) struct LayoutCard {
    pub title: String,
    pub display: String,
    pub desktop: u32,
    pub chosen: SpaceLayout,
    pub general: Option<SpaceLayout>,
}

impl LayoutCard {
    fn size(&self) -> (f32, f32) {
        let [tile_width, tile_height] = MENUBAR_LAYOUT_CARD_TILE;
        let lines = GENERAL.div_ceil(PER_LINE);
        let along = |count: usize, side: f32| {
            count as f32 * side + (count - 1) as f32 * MENUBAR_LAYOUT_CARD_GAP
        };
        let general = match self.general {
            Some(_) => MENUBAR_LAYOUT_CARD_GAP + MENUBAR_LAYOUT_CARD_GENERAL,
            None => 0.0,
        };
        let around = 2.0 * MENUBAR_LAYOUT_CARD_PADDING;
        (
            around + along(PER_LINE, tile_width),
            around + MENUBAR_LAYOUT_CARD_TITLE + along(lines, tile_height) + general,
        )
    }

    fn layout(&self, index: usize) -> Option<SpaceLayout> {
        SpaceLayout::ALL.get(index).copied().or(self.general)
    }

    async fn ask(&self, member: &str, layout: Option<SpaceLayout>) {
        let layout = layout.map(SpaceLayout::key).unwrap_or_default();
        let body = (self.display.as_str(), self.desktop, layout);
        let asked = async {
            let (name, interface) = (Some(SPACES.name), Some(SPACES.interface));
            let bus = connection().await?;
            bus.call_method(name, SPACES.path, interface, member, &body)
                .await
        };
        if let Err(error) = asked.await {
            eprintln!("the windows stay as they were: {error}");
        }
    }

    pub(super) fn open(self, (x, y): (i32, i32), dismissed: Dismissed) -> PopupId {
        let (width, height) = self.size();
        let clear_of_the_edge = (width / 2.0 + MENUBAR_LAYOUT_CARD_GAP).ceil() as i32;
        let spec = PopupSpec {
            anchor_rect: (x.max(clear_of_the_edge), 0, 1, 1),
            anchor: PopupAnchor::Top,
            gravity: PopupGravity::Bottom,
            offset: (0, y),
            size: (width.ceil() as u32, height.ceil() as u32),
            constraint_adjustment: PopupConstraintAdjustment {
                slide_x: true,
                slide_y: true,
                ..PopupConstraintAdjustment::default()
            },
            grab: true,
            on_dismissed: Some(dismissed),
            ..PopupSpec::default()
        };
        Popups::get().open_menu_bar_extra(spec, AppComponent::new(self))
    }
}

fn moved(from: Option<usize>, key: &Key, count: usize) -> Option<usize> {
    let Some(from) = from else {
        return matches!(
            key,
            Key::Named(
                NamedKey::ArrowLeft
                    | NamedKey::ArrowRight
                    | NamedKey::ArrowUp
                    | NamedKey::ArrowDown
            )
        )
        .then_some(0);
    };
    let to = match key {
        Key::Named(NamedKey::ArrowLeft) => from.checked_sub(1),
        Key::Named(NamedKey::ArrowRight) => Some(from + 1),
        Key::Named(NamedKey::ArrowUp) => from.checked_sub(PER_LINE),
        Key::Named(NamedKey::ArrowDown) => Some((from + PER_LINE).min(GENERAL)),
        _ => None,
    };
    to.filter(|to| *to < count)
}

impl App for LayoutCard {
    fn render(&self) -> impl IntoElement {
        let mut pointed = use_state(|| None::<usize>);
        let popup = use_hook(PopupHandle::get);
        let card = Rc::new(self.clone());
        let preview = card.clone();
        use_side_effect(move || {
            let wanted = *pointed.read();
            let card = preview.clone();
            spawn(async move {
                let delay = Duration::from_millis(MENUBAR_LAYOUT_CARD_PREVIEW_MS);
                async_io::Timer::after(delay).await;
                if *pointed.peek() == wanted {
                    let layout = wanted.and_then(|index| card.layout(index));
                    card.ask("PreviewLayout", layout).await;
                }
            });
        });
        let chooser = card.clone();
        let choose = Callback::new(move |index: usize| {
            let (card, popup) = (chooser.clone(), popup.clone());
            spawn(async move {
                card.ask("SetLayout", card.layout(index)).await;
                popup.close();
            });
        });
        let count = GENERAL + usize::from(self.general.is_some());
        let (pressed, escaped) = (choose.clone(), use_hook(PopupHandle::get));
        let on_key = move |event: Event<KeyboardEventData>| match event.key {
            Key::Named(NamedKey::Escape) => escaped.close(),
            Key::Named(NamedKey::Enter) => {
                if let Some(index) = *pointed.peek() {
                    pressed.call(index);
                }
            }
            _ => {
                let next = moved(*pointed.peek(), &event.key, count);
                if next.is_some() {
                    pointed.set(next);
                }
            }
        };
        let menu = over_glass(resolved().menu);
        let tile_fill = shell_palette(&resolved()).tile;
        let lit = *pointed.read();
        let choice = |index: usize, name: String, size: [f32; 2]| {
            let on = self.layout(index) == Some(self.chosen) && index < GENERAL;
            let choose = choose.clone();
            let fill = match (on, lit == Some(index)) {
                (true, _) => resolved().control_accent,
                (false, true) => tile_fill.blend(menu.fg, MENUBAR_LAYOUT_CARD_HOVER),
                (false, false) => tile_fill,
            };
            rect()
                .key(index)
                .width(Size::px(size[0]))
                .height(Size::px(size[1]))
                .center()
                .corner_radius(MENU_POPOVER.item_radius)
                .background(color(fill))
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(name)
                .a11y_builder(move |node| node.set_toggled(on.into()))
                .on_pointer_over(move |_| pointed.set_if_modified(Some(index)))
                .on_pointer_out(move |_| {
                    if *pointed.peek() == Some(index) {
                        pointed.set(None);
                    }
                })
                .on_press(move |_| choose.call(index))
        };
        let ink = |index: usize| match self.layout(index) == Some(self.chosen) && index < GENERAL {
            true => resolved().on_accent,
            false => menu.fg,
        };
        let label = |index: usize, name: String| text(name, CAPTION, ink(index));
        let tile = |index: usize, layout: SpaceLayout| {
            let (name, symbol) = shown(layout);
            let symbol = Image::data(symbol.as_bytes())
                .rendering_mode(TemplateRenderingMode::Template)
                .frame(MENUBAR_LAYOUT_CARD_SYMBOL, MENUBAR_LAYOUT_CARD_SYMBOL)
                .color(ink(index));
            choice(index, name.to_owned(), MENUBAR_LAYOUT_CARD_TILE)
                .child(symbol)
                .child(label(index, name.to_owned()))
        };
        let row = |line: usize| {
            let layouts = SpaceLayout::ALL.into_iter().enumerate();
            rect()
                .direction(Direction::Horizontal)
                .spacing(MENUBAR_LAYOUT_CARD_GAP)
                .children(
                    layouts
                        .skip(line * PER_LINE)
                        .take(PER_LINE)
                        .map(|(index, layout)| tile(index, layout).into_element()),
                )
        };
        let general = self.general.map(|general| {
            let name = tr!("layout-use-general", layout = shown(general).0);
            let size = [
                self.size().0 - 2.0 * MENUBAR_LAYOUT_CARD_PADDING,
                MENUBAR_LAYOUT_CARD_GENERAL,
            ];
            choice(GENERAL, name.clone(), size).child(label(GENERAL, name))
        });
        rect()
            .expanded()
            .on_global_key_down(on_key)
            .padding(Gaps::new_all(MENUBAR_LAYOUT_CARD_PADDING))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(MENUBAR_LAYOUT_CARD_TITLE))
                    .cross_align(Alignment::Start)
                    .child(text(self.title.clone(), HEADLINE, menu.fg)),
            )
            .child(
                rect()
                    .spacing(MENUBAR_LAYOUT_CARD_GAP)
                    .children((0..GENERAL.div_ceil(PER_LINE)).map(|line| row(line).into_element()))
                    .maybe_child(general),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_walk_the_card_and_stop_at_its_edges() {
        let to = |from, key| moved(from, &Key::Named(key), GENERAL + 1);
        assert_eq!(to(None, NamedKey::ArrowDown), Some(0));
        assert_eq!(to(Some(0), NamedKey::ArrowLeft), None);
        assert_eq!(to(Some(1), NamedKey::ArrowDown), Some(4));
        assert_eq!(to(Some(8), NamedKey::ArrowDown), Some(GENERAL));
        assert_eq!(to(Some(GENERAL), NamedKey::ArrowDown), Some(GENERAL));
        assert_eq!(to(Some(GENERAL), NamedKey::ArrowUp), Some(6));
        assert_eq!(
            moved(Some(7), &Key::Named(NamedKey::ArrowDown), GENERAL),
            None
        );
    }
}
