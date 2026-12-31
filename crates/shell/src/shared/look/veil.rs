use bk::canvas::{Canvas, CanvasContext};
use bk::prelude::Palette;
use bk::style::text;
use bk::theme::{color, resolved};
use ctdesign::{CAPTION, Rgba};
use design::{
    NOTIFICATION_CLOSE, NOTIFICATION_PADDING, NOTIFICATION_RADIUS, NOTIFICATION_VEIL_DARK,
    NOTIFICATION_VEIL_LIGHT,
};
use freya_core::prelude::*;
use freya_engine::prelude::{BlendMode, ClipOp, Color4f, Paint, RRect, SaveLayerRec, SkRect, blur};
use torin::prelude::{Gaps, Size};

pub(crate) const PILL: f32 = NOTIFICATION_CLOSE + NOTIFICATION_PADDING / 2.0;

pub fn edge(view: Rect, dark: bool) -> Rect {
    let rim = match dark {
        true => design::HAIBARA_RIM_DARK,
        false => design::HAIBARA_RIM_LIGHT,
    };
    outline(view, dark).border(hairline(BorderAlignment::Inner, rim))
}

fn hairline(alignment: BorderAlignment, ink: Rgba) -> Border {
    Border::new()
        .width(ctdesign::HAIRLINE)
        .alignment(alignment)
        .fill(color(ink))
}

pub fn outline(view: Rect, dark: bool) -> Rect {
    let pick = |light, dark_one| if dark { dark_one } else { light };
    view.border(hairline(
        BorderAlignment::Outer,
        pick(design::HAIBARA_OUTLINE_LIGHT, design::HAIBARA_OUTLINE_DARK),
    ))
    .shadow(
        Shadow::new()
            .y(design::HAIBARA_SHADOW_Y)
            .blur(match dark {
                true => design::HAIBARA_SHADOW_BLUR_DARK,
                false => design::HAIBARA_SHADOW_BLUR_LIGHT,
            })
            .color(color(pick(
                design::HAIBARA_SHADOW_LIGHT,
                design::HAIBARA_SHADOW_DARK,
            ))),
    )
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

pub(crate) fn revision(Rgba { r, a, .. }: Rgba) -> u64 {
    u64::from(r.to_bits()) << 32 | u64::from(a.to_bits())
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

pub fn pill(label: &'static str, plate: Rgba, on_press: Callback<(), ()>) -> Rect {
    capsule(label, plate)
        .padding(Gaps::new_symmetric(0.0, NOTIFICATION_PADDING))
        .on_press(move |_| on_press.call(()))
        .child(text(label, CAPTION, Palette::current().label))
}

pub(crate) fn capsule(label: &'static str, plate: Rgba) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(label)
        .height(Size::px(PILL))
        .corner_radius(NOTIFICATION_CLOSE)
        .background(color(plate))
        .center()
}
