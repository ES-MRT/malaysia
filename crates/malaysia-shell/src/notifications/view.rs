use bk::buttons::MenuButton;
use bk::canvas::CanvasContext;
use bk::menu::MenuItem;
use bk::prelude::{Animation, Button, ControlSize, Palette, TextField, use_animated};
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{BODY, CAPTION, HEADLINE, Rgba, TITLE_3};
use freya_core::prelude::*;
use freya_engine::prelude::{BlendMode, Paint, RRect, SaveLayerRec, SkRect, blur};
use malaysia_design::{
    NOTIFICATION_BODY_LINES, NOTIFICATION_CLOSE, NOTIFICATION_ICON, NOTIFICATION_PADDING,
    NOTIFICATION_RADIUS, NOTIFICATION_SLIDE_IN_MS, NOTIFICATION_STACK_INSET,
    NOTIFICATION_STACK_LAYERS, NOTIFICATION_STACK_PEEK, NOTIFICATION_TEXT_GAP,
    NOTIFICATION_VEIL_DARK, NOTIFICATION_VEIL_LIGHT,
};
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::COLUMN;
use super::store::{Age, Notification, age};
use crate::localize::tr;

#[derive(Clone, Copy, PartialEq)]
pub enum Shown {
    Single,
    Stack(usize),
}

pub fn veil() -> Rgba {
    veil_of(NOTIFICATION_VEIL_LIGHT, NOTIFICATION_VEIL_DARK)
}

pub fn veil_of(light: Rgba, dark: Rgba) -> Rgba {
    match (resolved().reduce_transparency, resolved().scheme.is_dark()) {
        (true, _) => Palette::current().content_background,
        (false, true) => dark,
        (false, false) => light,
    }
}

pub fn blur_beneath(corner: f32, radius: f32) -> impl Fn(&mut CanvasContext) + 'static {
    move |context| {
        let bounds = SkRect::from_wh(context.width, context.height);
        let shape = RRect::new_rect_xy(bounds, corner, corner);
        let mut replacing = Paint::default();
        replacing.set_blend_mode(BlendMode::Src);
        if let Some(blurred) = blur((radius, radius), None, None, None) {
            context.canvas.clip_rrect(shape, None, true);
            context
                .canvas
                .save_layer(&SaveLayerRec::default().backdrop(&blurred).paint(&replacing));
            context.canvas.restore();
        }
    }
}

#[derive(PartialEq)]
pub struct Card {
    pub notification: Notification,
    pub shown: Shown,
    pub arriving: bool,
    pub replying: bool,
    pub now: u64,
    pub hovered: State<Option<u32>>,
    pub option_held: bool,
    pub on_measured: Callback<Event<SizedEventData>, ()>,
    pub on_press: Callback<(), ()>,
    pub on_action: Callback<String, ()>,
    pub on_reply: Callback<String, ()>,
    pub on_replying: Callback<bool, ()>,
    pub on_clear: Callback<(), ()>,
    pub on_clear_all: Callback<(), ()>,
}

impl Component for Card {
    fn render(&self) -> impl IntoElement {
        let notification = &self.notification;
        let id = notification.id;
        let palette = Palette::current();
        let mut entered = use_state(|| !self.arriving);
        use_hook(|| spawn(async move { entered.set(true) }));
        let slide = use_animated(
            if *entered.read() { 0.0 } else { COLUMN },
            Animation::Ease {
                duration_ms: NOTIFICATION_SLIDE_IN_MS,
            },
        );
        let mut hovered = self.hovered;
        let hovering = *hovered.read() == Some(id);
        let title = match notification.summary.is_empty() {
            true => notification.app_name.clone(),
            false => notification.summary.clone(),
        };
        let icon: Element = match &notification.icon {
            Some(path) => Image::contents_of_file(path)
                .size(NOTIFICATION_ICON)
                .app_icon()
                .into(),
            None => Image::system(Symbol::Bell)
                .size(NOTIFICATION_ICON / 2.0)
                .color(palette.secondary_label)
                .into(),
        };
        let lines = rect()
            .width(Size::flex(1.0))
            .child(
                rect()
                    .width(Size::fill())
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .spacing(NOTIFICATION_TEXT_GAP)
                    .child(
                        text(title, HEADLINE, palette.label)
                            .width(Size::flex(1.0))
                            .text_overflow(TextOverflow::Ellipsis),
                    )
                    .child(text(
                        age_label(age(notification.posted, self.now)),
                        CAPTION,
                        palette.secondary_label,
                    )),
            )
            .maybe_child((!notification.body.is_empty()).then(|| {
                text(notification.body.clone(), BODY, palette.label)
                    .width(Size::fill())
                    .max_lines(NOTIFICATION_BODY_LINES)
                    .text_overflow(TextOverflow::Ellipsis)
            }));
        let on_press = self.on_press.clone();
        let on_measured = self.on_measured.clone();
        let content = rect()
            .width(Size::flex(1.0))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .on_press(move |_| on_press.call(()))
            .child(
                rect()
                    .width(Size::px(NOTIFICATION_ICON))
                    .height(Size::px(NOTIFICATION_ICON))
                    .center()
                    .child(icon),
            )
            .child(lines);
        let buttons = notification.buttons();
        let offers_actions = !buttons.is_empty() || notification.can_reply();
        let on_action = self.on_action.clone();
        let choice: Option<Element> = match buttons.as_slice() {
            [] => None,
            [(key, label)] => {
                let key = key.to_string();
                Some(
                    Button::new(label.to_string())
                        .size(ControlSize::Small)
                        .on_press(move |_| on_action.call(key.clone()))
                        .into(),
                )
            }
            _ => Some(
                MenuButton::new(
                    tr!("notifications-options"),
                    buttons
                        .iter()
                        .map(|(key, label)| MenuItem::action(*key, label.to_string()))
                        .collect(),
                )
                .pulls_down(true)
                .on_activate(move |key| on_action.call(key))
                .into(),
            ),
        };
        let on_replying = self.on_replying.clone();
        let actions = rect()
            .spacing(NOTIFICATION_TEXT_GAP / 2.0)
            .maybe_child((notification.can_reply() && !self.replying).then(|| {
                Button::new(tr!("notifications-reply"))
                    .size(ControlSize::Small)
                    .on_press(move |_| on_replying.call(true))
            }))
            .maybe_child(choice);
        let card = rect()
            .a11y_role(AccessibilityRole::ListItem)
            .a11y_alt(format!("{} {}", notification.app_name, notification.body))
            .width(Size::fill())
            .padding(NOTIFICATION_PADDING)
            .spacing(NOTIFICATION_TEXT_GAP)
            .corner_radius(continuous_corner(NOTIFICATION_RADIUS))
            .background(color(veil()))
            .on_sized(move |event| on_measured.call(event))
            .child(
                rect()
                    .width(Size::fill())
                    .direction(Direction::Horizontal)
                    .content(Content::flex())
                    .cross_align(Alignment::Center)
                    .spacing(NOTIFICATION_TEXT_GAP)
                    .child(content)
                    .maybe_child(
                        (offers_actions && (hovering || self.replying)).then_some(actions),
                    ),
            )
            .maybe_child(self.replying.then(|| {
                ReplyField {
                    placeholder: notification.reply_placeholder.clone(),
                    on_reply: self.on_reply.clone(),
                }
                .into_element()
            }));
        let behind = match self.shown {
            Shown::Stack(hidden) => hidden.min(NOTIFICATION_STACK_LAYERS),
            _ => 0,
        };
        let peeks = (1..=behind).map(|layer| {
            let inset = NOTIFICATION_STACK_INSET * layer as f32;
            rect()
                .width(Size::fill())
                .height(Size::px(NOTIFICATION_STACK_PEEK))
                .padding(Gaps::new_symmetric(0.0, inset))
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::fill())
                        .corner_radius({
                            let mut bottom = CornerRadius::default();
                            bottom.fill_bottom(NOTIFICATION_STACK_PEEK);
                            bottom
                        })
                        .background(color(veil()))
                        .opacity(1.0 - 0.25 * layer as f32),
                )
                .into_element()
        });
        let clears_more = self.option_held || matches!(self.shown, Shown::Stack(1..));
        let on_clear = match self.option_held {
            true => self.on_clear_all.clone(),
            false => self.on_clear.clone(),
        };
        rect()
            .width(Size::fill())
            .margin(Gaps::new(0.0, -slide, 0.0, slide))
            .on_pointer_over(move |_| hovered.set_if_modified(Some(id)))
            .on_pointer_out(move |_| {
                if *hovered.peek() == Some(id) {
                    hovered.set(None);
                }
            })
            .child(card)
            .children(peeks)
            .maybe_child(hovering.then(|| {
                ClearButton {
                    clears_more,
                    on_press: on_clear,
                }
                .into_element()
            }))
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::U64(u64::from(self.notification.id))
    }
}

#[derive(PartialEq)]
struct ReplyField {
    placeholder: String,
    on_reply: Callback<String, ()>,
}

impl Component for ReplyField {
    fn render(&self) -> impl IntoElement {
        let draft = use_state(String::new);
        let placeholder = match self.placeholder.is_empty() {
            true => tr!("notifications-reply-placeholder").to_owned(),
            false => self.placeholder.clone(),
        };
        let (on_submit, on_send) = (self.on_reply.clone(), self.on_reply.clone());
        rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .child(
                TextField::new(draft, placeholder)
                    .width(Size::flex(1.0))
                    .auto_focus(true)
                    .on_submit(move |answer| on_submit.call(answer)),
            )
            .child(
                Button::new(tr!("notifications-send"))
                    .disabled(draft.read().trim().is_empty())
                    .on_press(move |_| on_send.call(draft.peek().clone())),
            )
    }
}

#[derive(PartialEq)]
struct ClearButton {
    clears_more: bool,
    on_press: Callback<(), ()>,
}

impl Component for ClearButton {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let mut pointed = use_state(|| false);
        let wide = self.clears_more && *pointed.read();
        let on_press = self.on_press.clone();
        let label = match wide {
            true => tr!("notifications-clear-all"),
            false => tr!("notifications-clear"),
        };
        let face: Element = match wide {
            true => text(label, CAPTION, palette.label).into(),
            false => Image::system(Symbol::XMark)
                .size(NOTIFICATION_CLOSE / 2.0)
                .color(palette.secondary_label)
                .into(),
        };
        rect()
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(label)
            .position(
                Position::new_absolute()
                    .left(-NOTIFICATION_CLOSE / 2.0)
                    .top(-NOTIFICATION_CLOSE / 2.0),
            )
            .min_width(Size::px(NOTIFICATION_CLOSE))
            .height(Size::px(NOTIFICATION_CLOSE))
            .padding(Gaps::new_symmetric(
                0.0,
                if wide { NOTIFICATION_CLOSE / 2.0 } else { 0.0 },
            ))
            .corner_radius(NOTIFICATION_CLOSE / 2.0)
            .background(color(Palette::current().raised_background))
            .border(
                Border::new()
                    .width(ctdesign::HAIRLINE)
                    .alignment(BorderAlignment::Inner)
                    .fill(color(palette.separator)),
            )
            .center()
            .on_pointer_over(move |_| pointed.set_if_modified(true))
            .on_pointer_out(move |_| pointed.set_if_modified(false))
            .on_press(move |_| on_press.call(()))
            .child(face)
    }
}

#[derive(PartialEq)]
pub struct StackHeader {
    pub app_name: String,
    pub on_measured: Callback<Event<SizedEventData>, ()>,
    pub on_collapse: Callback<(), ()>,
    pub on_clear: Callback<(), ()>,
}

impl Component for StackHeader {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let on_measured = self.on_measured.clone();
        rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .padding(Gaps::new_symmetric(0.0, NOTIFICATION_PADDING / 2.0))
            .on_sized(move |event| on_measured.call(event))
            .child(
                text(self.app_name.clone(), TITLE_3, palette.label)
                    .font_weight(600)
                    .width(Size::flex(1.0)),
            )
            .child(pill(
                tr!("notifications-show-less"),
                self.on_collapse.clone(),
            ))
            .child(pill(tr!("notifications-clear-all"), self.on_clear.clone()))
    }
}

pub fn pill(label: &'static str, on_press: Callback<(), ()>) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(label)
        .height(Size::px(NOTIFICATION_CLOSE + NOTIFICATION_PADDING / 2.0))
        .padding(Gaps::new_symmetric(0.0, NOTIFICATION_PADDING))
        .corner_radius(NOTIFICATION_CLOSE)
        .background(color(veil()))
        .center()
        .on_press(move |_| on_press.call(()))
        .child(text(label, CAPTION, Palette::current().label))
}

fn age_label(age: Age) -> String {
    match age {
        Age::Now => tr!("notifications-now").to_owned(),
        Age::Minutes(count) => tr!("notifications-minutes", count = count),
        Age::Hours(count) => tr!("notifications-hours", count = count),
        Age::Days(count) => tr!("notifications-days", count = count),
    }
}
