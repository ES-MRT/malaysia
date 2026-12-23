use bk::app::Shortcut;
use bk::gesture::{Attachable, DragGesture, DragValue, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::prelude::{Button, ControlSize, Palette};
use bk::style::{continuous_corner, text};
use bk::styles::ButtonStyle;
use bk::theme::color;
use ctdesign::{BODY, CAPTION};
use freya_core::prelude::*;
use malaysia_config::{Widget, WidgetKind, WidgetSize};
use malaysia_design::{
    CONTROL_CENTER_LABEL_GAP, CONTROLS_GALLERY_INSET, WIDGET_GALLERY_WIDTH, WIDGET_GAP,
    WIDGET_RADIUS,
};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size, Size2D};

use super::desktop::{Edit, GALLERY_LAYER, offers};
use super::{WidgetView, points, size_title, title};
use crate::localize::tr;

#[derive(PartialEq)]
pub(super) struct Gallery {
    pub(super) edit: Edit,
    pub(super) shown: f32,
    pub(super) screen: Size2D,
}

impl Component for Gallery {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::system();
        let edit = self.edit;
        let mut height = use_state(|| 0.0);
        let width = WIDGET_GALLERY_WIDTH.min(self.screen.width - 2.0 * WIDGET_GAP);
        let top = self.screen.height - (*height.read() + WIDGET_GAP) * self.shown;
        let previews = offers().map(|(kind, size)| Preview { kind, size, edit }.into_element());
        let footer = rect()
            .width(Size::fill())
            .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(WIDGET_GAP)
            .child(
                text(tr!("widgets-hint"), BODY, palette.secondary_label)
                    .width(Size::flex(1.0))
                    .max_lines(2),
            )
            .child(
                Button::new(tr!("cc-done"))
                    .size(ControlSize::Large)
                    .style(ButtonStyle::glass_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| edit.leave()),
            );
        rect()
            .position(
                Position::new_absolute()
                    .left((self.screen.width - width) / 2.0)
                    .top(top),
            )
            .width(Size::px(width))
            .layer(GALLERY_LAYER)
            .on_sized(move |event: Event<SizedEventData>| {
                height.set_if_modified(event.area.height());
            })
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .background(color(palette.window_background))
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new_all(CONTROLS_GALLERY_INSET))
                    .direction(Direction::Horizontal)
                    .content(Content::wrap_spacing(WIDGET_GAP))
                    .spacing(WIDGET_GAP)
                    .children(previews),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(ctdesign::HAIRLINE))
                    .background(color(palette.separator)),
            )
            .child(footer)
    }
}

#[derive(PartialEq)]
struct Preview {
    kind: WidgetKind,
    size: WidgetSize,
    edit: Edit,
}

impl Component for Preview {
    fn render(&self) -> impl IntoElement {
        let (edit, kind, size) = (self.edit, self.kind, self.size);
        let palette = Palette::system();
        let interaction = use_interaction();
        let mut frame = use_state(Area::default);
        let points = points(size);
        let name = format!("{}, {}", title(kind), size_title(size));
        let drag = DragGesture::new()
            .on_changed(move |value: DragValue| {
                let at = frame.peek().origin.to_tuple();
                edit.hold(None, Widget { kind, size, at }, value.translation);
            })
            .on_ended(move |_| edit.drop());
        let tap = TapGesture::new().on_ended(move |_| edit.add(kind, size));
        let card = interaction
            .attach(rect(), true)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(name.clone())
            .width(Size::px(points.width))
            .height(Size::px(points.height))
            .corner_radius(continuous_corner(WIDGET_RADIUS))
            .background(color(palette.system_fill))
            .on_sized(move |event: Event<SizedEventData>| frame.set_if_modified(event.area))
            .gesture(drag.exclusively(tap))
            .on_key_down(move |event: Event<KeyboardEventData>| {
                if event.is_press_event() {
                    edit.add(kind, size);
                }
            })
            .child(WidgetView {
                kind,
                size,
                dimmed: 0.0,
                plate: None,
                radius: WIDGET_RADIUS,
            });
        rect()
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .child(interaction.focus_ring(card, WIDGET_RADIUS))
            .child(text(name, CAPTION, palette.label))
    }
}
