use bk::canvas::{Canvas, CanvasContext};
use bk::style::continuous_corner;
use freya_core::prelude::*;
use freya_engine::prelude::{
    BlendMode, BlurStyle, ClipOp, Color4f, Colors, Gradient, Interpolation, MaskFilter, Paint,
    PaintStyle, PathBuilder, RRect, SkRect, TileMode, shaders,
};
use malaysia_design::{
    WIDGET_LIGHT_GLOW, WIDGET_LIGHT_POWER, WIDGET_LIGHT_RIM, WIDGET_LIGHT_WIDTH, WIDGET_RADIUS,
};
use torin::prelude::{Position, Size};

const CORNER_STOPS: usize = 8;
pub(super) const OVER_PICTURES: i16 = 2;

fn corner_stops(height: f32, amount: f32) -> (Vec<Color4f>, Vec<f32>) {
    let above = (0..=CORNER_STOPS).map(|stop| {
        let down = stop as f32 / CORNER_STOPS as f32;
        let facing_up = (1.0 - down).powf(WIDGET_LIGHT_POWER);
        (facing_up, down * WIDGET_RADIUS / height)
    });
    let below = above.clone().rev().map(|(light, at)| (light, 1.0 - at));
    above
        .chain(below)
        .map(|(light, at)| (Color4f::new(1.0, 1.0, 1.0, light * amount), at))
        .unzip()
}

fn draw(context: &mut CanvasContext, amount: f32) {
    let (width, height) = (context.width, context.height);
    let body = RRect::new_rect_xy(SkRect::from_wh(width, height), WIDGET_RADIUS, WIDGET_RADIUS);
    let body = continuous_corner(WIDGET_RADIUS).smoothed_path(body);
    let body = PathBuilder::new_path(&body).close().detach();
    context.canvas.save();
    context.canvas.clip_path(&body, ClipOp::Intersect, true);
    for [opacity, blur] in [WIDGET_LIGHT_RIM, WIDGET_LIGHT_GLOW] {
        let (colors, stops) = corner_stops(height, opacity * amount);
        let gradient = Gradient::new(
            Colors::new(&colors, Some(&stops), TileMode::Clamp, None),
            Interpolation::default(),
        );
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(WIDGET_LIGHT_WIDTH);
        paint.set_blend_mode(BlendMode::Plus);
        paint.set_shader(shaders::linear_gradient(
            ((0.0, 0.0), (0.0, height)),
            &gradient,
            None,
        ));
        paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur, None));
        context.canvas.draw_path(&body, &paint);
    }
    context.canvas.restore();
}

pub fn edge_light(amount: f32) -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::percent(100.0))
        .height(Size::percent(100.0))
        .layer(OVER_PICTURES)
        .interactive(false)
        .child(Canvas::new(u64::from(amount.to_bits()), move |context| {
            draw(context, amount)
        }))
}
