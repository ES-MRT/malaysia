use bk::canvas::{Canvas, CanvasContext};
use bk::style::continuous_corner;
use design::{
    WIDGET_LIGHT_GLOW, WIDGET_LIGHT_POWER, WIDGET_LIGHT_REACH, WIDGET_LIGHT_RIM,
    WIDGET_LIGHT_SATURATION, WIDGET_LIGHT_WIDTH, WIDGET_RADIUS,
};
use freya_core::prelude::*;
use freya_engine::prelude::{
    BlurStyle, Canvas as SkCanvas, ClipOp, Data, MaskFilter, Paint, PaintStyle, PathBuilder, RRect,
    RuntimeEffect, SkRect,
};
use torin::prelude::{Position, Size};

pub(super) const OVER_PICTURES: i16 = 2;

const FACING_UP_OR_DOWN: &str = "
uniform float2 card;
uniform float reach;
uniform float power;
uniform float light;

half4 main(float2 at) {
    float2 turned = max(reach - min(at, card - at), float2(0.0, 0.001));
    float sideways = min(atan(turned.x, turned.y) / 1.5707963, 1.0);
    return half4(light * pow(1.0 - sideways, power));
}
";

const SATURATED_PLUS: &str = "
uniform float saturation;

half4 main(half4 light, half4 card) {
    half3 vivid = card.rgb - dot(card.rgb, half3(0.2126, 0.7152, 0.0722));
    half3 tinted = light.a * max(1.0 + saturation * vivid, half3(0.0));
    return half4(card.rgb + tinted, min(card.a + light.a, 1.0));
}
";

thread_local! {
    static FALLOFF: RuntimeEffect = RuntimeEffect::make_for_shader(FACING_UP_OR_DOWN, None)
        .expect("the light's falloff compiles");
    static BLENDER: RuntimeEffect = RuntimeEffect::make_for_blender(SATURATED_PLUS, None)
        .expect("the light's blender compiles");
}

fn uniforms(values: &[f32]) -> Data {
    let bytes: Vec<u8> = values
        .iter()
        .flat_map(|value| value.to_ne_bytes())
        .collect();
    Data::new_copy(&bytes)
}

fn draw(canvas: &SkCanvas, width: f32, height: f32, amount: f32) -> Option<()> {
    let body = RRect::new_rect_xy(SkRect::from_wh(width, height), WIDGET_RADIUS, WIDGET_RADIUS);
    let body = continuous_corner(WIDGET_RADIUS).smoothed_path(body);
    let body = PathBuilder::new_path(&body).close().detach();
    let falloff = FALLOFF.with(Clone::clone);
    let blender = BLENDER
        .with(Clone::clone)
        .make_blender(uniforms(&[WIDGET_LIGHT_SATURATION]), None)?;
    canvas.save();
    canvas.clip_path(&body, ClipOp::Intersect, true);
    for [opacity, blur] in [WIDGET_LIGHT_RIM, WIDGET_LIGHT_GLOW] {
        let light = uniforms(&[
            width,
            height,
            WIDGET_LIGHT_REACH,
            WIDGET_LIGHT_POWER,
            opacity * amount,
        ]);
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(WIDGET_LIGHT_WIDTH);
        paint.set_blender(blender.clone());
        paint.set_shader(falloff.make_shader(light, &[], None));
        paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, blur, None));
        canvas.draw_path(&body, &paint);
    }
    canvas.restore();
    Some(())
}

pub fn edge_light(amount: f32) -> Rect {
    rect()
        .position(Position::new_absolute().left(0.0).top(0.0))
        .width(Size::percent(100.0))
        .height(Size::percent(100.0))
        .layer(OVER_PICTURES)
        .interactive(false)
        .child(Canvas::new(
            u64::from(amount.to_bits()),
            move |context: &mut CanvasContext| {
                draw(context.canvas, context.width, context.height, amount);
            },
        ))
}

#[cfg(test)]
mod tests {
    use freya_engine::prelude::{Color, raster_n32_premul};

    use super::*;

    fn lit(card: Color, at: (i32, i32)) -> [u8; 3] {
        let mut surface = raster_n32_premul((164, 164)).unwrap();
        surface.canvas().clear(card);
        draw(surface.canvas(), 164.0, 164.0, 1.0).unwrap();
        let shown = surface.peek_pixels().unwrap().get_color(at);
        [shown.r(), shown.g(), shown.b()]
    }

    #[test]
    fn the_light_follows_the_corner_and_fades_down_the_side_as_measured_on_macos_27() {
        let on_macos = [
            ((82, 0), 60),
            ((82, 1), 13),
            ((82, 2), 8),
            ((82, 163), 60),
            ((82, 162), 13),
            ((8, 8), 15),
            ((5, 12), 9),
            ((1, 21), 11),
            ((1, 25), 3),
            ((0, 82), 0),
            ((163, 82), 0),
            ((12, 12), 1),
        ];
        for (at, light) in on_macos {
            let [shown, ..] = lit(Color::BLACK, at);
            assert!(shown.abs_diff(light) <= 6, "{at:?}: {shown}, not {light}");
        }
    }

    #[test]
    fn the_light_deepens_a_colored_card_instead_of_whitening_it() {
        let shown = lit(Color::from_rgb(43, 93, 147), (82, 0));
        for (shown, on_macos) in shown.into_iter().zip([70, 147, 222]) {
            assert!(shown.abs_diff(on_macos) <= 16, "{shown}, not {on_macos}");
        }
    }
}
