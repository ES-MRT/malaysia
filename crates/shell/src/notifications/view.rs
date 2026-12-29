use bk::buttons::MenuButton;
use bk::canvas::{Canvas, CanvasContext};
use bk::menu::MenuItem;
use bk::prelude::{Animation, Button, ControlSize, Palette, TextField, use_animated};
use bk::style::{continuous_corner, text};
use bk::symbol::{Image, Symbol};
use bk::theme::{color, resolved};
use ctdesign::{BODY, CAPTION, HEADLINE, Rgba, TITLE_3};
use design::{
    NOTIFICATION_BODY_LINES, NOTIFICATION_CLOSE, NOTIFICATION_CLOSE_INSET, NOTIFICATION_ICON,
    NOTIFICATION_PADDING, NOTIFICATION_PICTURE_RADIUS, NOTIFICATION_RADIUS,
    NOTIFICATION_SLIDE_IN_MS, NOTIFICATION_STACK_INSET, NOTIFICATION_STACK_LAYERS,
    NOTIFICATION_STACK_PEEK, NOTIFICATION_TEXT_FADE, NOTIFICATION_TEXT_GAP, NOTIFICATION_VEIL_DARK,
    NOTIFICATION_VEIL_LIGHT,
};
use freya_core::prelude::*;
use freya_engine::prelude::{BlendMode, ClipOp, Color4f, Paint, RRect, SaveLayerRec, SkRect, blur};
use torin::prelude::{Alignment, Content, Direction, Gaps, Position, Size};

use super::COLUMN;
use super::store::{Age, Notification, Picture, age};
use crate::localize::tr;

const FADE_LAYER: i16 = 4;
const ACTIONS_LAYER: i16 = 8;

#[derive(Clone, Copy, PartialEq)]
pub enum Shown {
    Single,
    Stack(usize),
}

impl Shown {
    pub fn layers(self) -> usize {
        match self {
            Shown::Stack(hidden) => hidden.min(NOTIFICATION_STACK_LAYERS),
            Shown::Single => 0,
        }
    }
}

pub fn face() -> Rgba {
    veil_of(Rgba::TRANSPARENT, Rgba::TRANSPARENT)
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

fn revision(Rgba { r, a, .. }: Rgba) -> u64 {
    u64::from(r.to_bits()) << 32 | u64::from(a.to_bits())
}

fn fade_into(face: Rgba) -> Canvas {
    Canvas::new(revision(face), move |context| {
        let Rgba { r, g, b, a } = face;
        let mut erased = Paint::default();
        erased.set_blend_mode(BlendMode::DstOut);
        let mut restored = Paint::default();
        restored.set_blend_mode(BlendMode::Plus);
        for column in 0..context.width.ceil() as usize {
            let left = column as f32;
            let faded = (left / NOTIFICATION_TEXT_FADE).min(1.0);
            let strip = SkRect::from_xywh(left, 0.0, 1.0, context.height);
            erased.set_alpha_f(faded);
            context.canvas.draw_rect(strip, &erased);
            restored.set_color4f(Color4f::new(r, g, b, a * faded), None);
            context.canvas.draw_rect(strip, &restored);
        }
    })
}

pub fn behind(layer: usize, inset: f32, peek: f32, veil: Rgba) -> Element {
    let Rgba { r, g, b, a } = veil;
    let painted = Canvas::new(revision(veil), move |context| {
        let card = |inset: f32, bottom: f32| {
            let bounds = SkRect::new(
                inset,
                bottom - 4.0 * NOTIFICATION_RADIUS,
                context.width - inset,
                bottom,
            );
            RRect::new_rect_xy(bounds, NOTIFICATION_RADIUS, NOTIFICATION_RADIUS)
        };
        let mut paint = Paint::new(Color4f::new(r, g, b, a), None);
        paint.set_anti_alias(true);
        let front = card(-inset, NOTIFICATION_RADIUS);
        context.canvas.clip_rrect(front, ClipOp::Difference, true);
        context
            .canvas
            .draw_rrect(card(0.0, NOTIFICATION_RADIUS + peek), &paint);
    });
    rect()
        .interactive(false)
        .width(Size::fill())
        .height(Size::px(NOTIFICATION_RADIUS + peek))
        .margin(Gaps::new(-NOTIFICATION_RADIUS, 0.0, 0.0, 0.0))
        .padding(Gaps::new_symmetric(0.0, inset * layer as f32))
        .child(painted)
        .into_element()
}

fn thumbnail(picture: &Picture) -> Element {
    let image = match picture {
        Picture::File(path) => Image::contents_of_file(path),
        Picture::Pixels(width, height, pixels) => Image::rgba(*width, *height, pixels.clone()),
    };
    rect()
        .width(Size::px(NOTIFICATION_ICON))
        .height(Size::px(NOTIFICATION_ICON))
        .center()
        .corner_radius(continuous_corner(NOTIFICATION_PICTURE_RADIUS))
        .overflow(Overflow::Clip)
        .child(image.size(NOTIFICATION_ICON))
        .into_element()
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
        let mut covered = use_state(|| 0.0f32);
        let mut tall = use_state(|| 0.0f32);
        let buttons = notification.buttons();
        let acting =
            (!buttons.is_empty() || notification.can_reply()) && hovering && !self.replying;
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
            .maybe_child(notification.critical.then(|| {
                text(
                    tr!("notifications-urgent"),
                    CAPTION,
                    palette.secondary_label,
                )
                .font_weight(600)
            }))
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
                    .maybe_child((!acting).then(|| {
                        text(
                            age_label(age(notification.posted, self.now)),
                            CAPTION,
                            palette.secondary_label,
                        )
                    })),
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
            .width(Size::fill())
            .content(Content::flex())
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
            .child(lines)
            .maybe_child(notification.picture.as_ref().map(thumbnail));
        let content = match acting {
            true => content.child(
                rect()
                    .layer(FADE_LAYER)
                    .position(Position::new_absolute().right(0.0).top(0.0))
                    .width(Size::px(*covered.read() + NOTIFICATION_TEXT_FADE))
                    .height(Size::px(*tall.read() - 2.0 * NOTIFICATION_PADDING))
                    .child(fade_into(face())),
            ),
            false => content,
        };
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
                .size(ControlSize::Small)
                .on_activate(move |key| on_action.call(key))
                .into(),
            ),
        };
        let on_replying = self.on_replying.clone();
        let actions = rect()
            .layer(ACTIONS_LAYER)
            .position(
                Position::new_absolute()
                    .right(NOTIFICATION_PADDING)
                    .top(0.0),
            )
            .height(Size::px(*tall.read() - NOTIFICATION_PADDING))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::End)
            .spacing(NOTIFICATION_TEXT_GAP / 2.0)
            .on_sized(move |event: Event<SizedEventData>| {
                covered.set_if_modified(event.area.width())
            })
            .maybe_child(notification.can_reply().then(|| {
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
            .background(color(face()))
            .on_sized(move |event: Event<SizedEventData>| {
                tall.set_if_modified(event.area.height());
                on_measured.call(event)
            })
            .child(content)
            .maybe_child(acting.then_some(actions))
            .maybe_child(self.replying.then(|| {
                ReplyField {
                    placeholder: notification.reply_placeholder.clone(),
                    on_reply: self.on_reply.clone(),
                }
                .into_element()
            }));
        let peeks = (1..=self.shown.layers()).map(|layer| {
            behind(
                layer,
                NOTIFICATION_STACK_INSET,
                NOTIFICATION_STACK_PEEK,
                veil(),
            )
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
                    .left(NOTIFICATION_CLOSE_INSET[0] - NOTIFICATION_CLOSE / 2.0)
                    .top(NOTIFICATION_CLOSE_INSET[1] - NOTIFICATION_CLOSE / 2.0),
            )
            .min_width(Size::px(NOTIFICATION_CLOSE))
            .height(Size::px(NOTIFICATION_CLOSE))
            .padding(Gaps::new_symmetric(
                0.0,
                if wide { NOTIFICATION_CLOSE / 2.0 } else { 0.0 },
            ))
            .corner_radius(NOTIFICATION_CLOSE / 2.0)
            .background(color(veil()))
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
    pub on_measured: Callback<(&'static str, Event<SizedEventData>), ()>,
    pub on_collapse: Callback<(), ()>,
    pub on_clear: Callback<(), ()>,
}

impl Component for StackHeader {
    fn render(&self) -> impl IntoElement {
        let measure = |part: &'static str| {
            let on_measured = self.on_measured.clone();
            move |event| on_measured.call((part, event))
        };
        rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .padding(Gaps::new_symmetric(0.0, NOTIFICATION_PADDING / 2.0))
            .on_sized(measure(Self::HEADER))
            .child(
                text(self.app_name.clone(), TITLE_3, over_wallpaper())
                    .font_weight(600)
                    .width(Size::flex(1.0)),
            )
            .child(
                pill(
                    tr!("notifications-show-less"),
                    face(),
                    self.on_collapse.clone(),
                )
                .on_sized(measure(Self::SHOW_LESS)),
            )
            .child(
                pill(
                    tr!("notifications-clear-all"),
                    face(),
                    self.on_clear.clone(),
                )
                .on_sized(measure(Self::CLEAR)),
            )
    }
}

impl StackHeader {
    pub const HEADER: &str = "header-";
    const SHOW_LESS: &str = "show-less-";
    const CLEAR: &str = "clear-";
    pub const PARTS: [&str; 3] = [Self::HEADER, Self::SHOW_LESS, Self::CLEAR];
}

pub fn over_wallpaper() -> Rgba {
    match resolved().reduce_transparency {
        true => Palette::current().label,
        false => WHITE,
    }
}

const WHITE: Rgba = Rgba::rgb8(255, 255, 255);
const PILL: f32 = NOTIFICATION_CLOSE + NOTIFICATION_PADDING / 2.0;

pub fn pill(label: &'static str, plate: Rgba, on_press: Callback<(), ()>) -> Rect {
    capsule(label, plate)
        .padding(Gaps::new_symmetric(0.0, NOTIFICATION_PADDING))
        .on_press(move |_| on_press.call(()))
        .child(text(label, CAPTION, Palette::current().label))
}

pub fn round(label: &'static str, symbol: Symbol) -> Rect {
    capsule(label, face()).width(Size::px(PILL)).child(
        Image::system(symbol)
            .size(NOTIFICATION_CLOSE / 2.0)
            .color(Palette::current().secondary_label),
    )
}

fn capsule(label: &'static str, plate: Rgba) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(label)
        .height(Size::px(PILL))
        .corner_radius(NOTIFICATION_CLOSE)
        .background(color(plate))
        .center()
}

fn age_label(age: Age) -> String {
    match age {
        Age::Now => tr!("notifications-now").to_owned(),
        Age::Minutes(count) => tr!("notifications-minutes", count = count),
        Age::Hours(count) => tr!("notifications-hours", count = count),
        Age::Days(count) => tr!("notifications-days", count = count),
    }
}
