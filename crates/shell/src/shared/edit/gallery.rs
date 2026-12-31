use bk::app::Shortcut;
use bk::canvas::Canvas;
use bk::prelude::{Button, ScrollView, SearchField};
use bk::style::continuous_corner;
use bk::styles::ButtonStyle;
use bk::theme::color;
use bk::views::search::fold;
use design::{
    CONTROLS_GALLERY_GAP, CONTROLS_GALLERY_INSET, CONTROLS_GALLERY_SIDEBAR, WIDGET_GALLERY_BLUR,
    WIDGET_GALLERY_CORNER, WIDGET_GALLERY_VEIL_DARK, WIDGET_GALLERY_VEIL_LIGHT,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Content, Direction, Position, Size, Size2D};

use crate::localize::tr;
use crate::shared::look::veil::{blur_beneath, veil_of};

pub(crate) fn matches(query: &str, names: &[&str]) -> bool {
    let wanted = fold(query.trim());
    names.iter().any(|name| fold(name).contains(&wanted))
}

pub(crate) fn clear_search(mut query: State<String>) -> bool {
    let is_searching = !query.peek().is_empty();
    query.set_if_modified(String::new());
    is_searching
}

pub(crate) fn sidebar(search: SearchField, rows: impl IntoIterator<Item = Element>) -> Rect {
    rect()
        .width(Size::px(CONTROLS_GALLERY_SIDEBAR))
        .height(Size::fill())
        .padding(CONTROLS_GALLERY_INSET)
        .spacing(CONTROLS_GALLERY_GAP)
        .content(Content::flex())
        .child(search)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(ScrollView::new().children(rows)),
        )
}

pub(crate) fn scrolled(page: Rect) -> Rect {
    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .child(ScrollView::new().child(page.width(Size::fill()).padding(CONTROLS_GALLERY_INSET)))
}

pub(crate) fn content(page: Rect, line: Rect, footer: Rect) -> Rect {
    rect()
        .width(Size::flex(1.0))
        .height(Size::fill())
        .content(Content::flex())
        .child(page)
        .child(line.width(Size::fill()))
        .child(
            footer
                .width(Size::fill())
                .padding(CONTROLS_GALLERY_INSET)
                .direction(Direction::Horizontal)
                .content(Content::flex())
                .cross_align(Alignment::Center),
        )
}

pub(crate) fn done() -> Button {
    Button::new(tr!("cc-done"))
        .style(ButtonStyle::glass_prominent)
        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
}

pub(crate) fn plate(size: Size2D, content: Rect) -> Rect {
    let veil = veil_of(WIDGET_GALLERY_VEIL_LIGHT, WIDGET_GALLERY_VEIL_DARK);
    let blurred = blur_beneath(WIDGET_GALLERY_CORNER, WIDGET_GALLERY_BLUR);
    rect()
        .child(
            rect()
                .position(Position::new_absolute().left(0.0).top(0.0))
                .width(Size::px(size.width))
                .height(Size::px(size.height))
                .child(Canvas::new(0, blurred)),
        )
        .child(
            content
                .layer(2)
                .corner_radius(continuous_corner(WIDGET_GALLERY_CORNER))
                .overflow(Overflow::Clip)
                .background(color(veil)),
        )
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_search_finds_a_piece_by_any_of_its_names_with_or_without_accents() {
        let names = ["Música", "Vinilo"];
        for query in ["", "musica", " MÚS ", "vinilo"] {
            assert!(matches(query, &names), "{query:?}");
        }
        assert!(!matches("reloj", &names));
    }
}
