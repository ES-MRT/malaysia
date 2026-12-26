use bk::adornments::Avatar;
use bk::prelude::*;
use bk::style::Palette;
use bk::symbol::pixel_size;
use torin::prelude::Position;

pub fn portrait(picture: Option<Bytes>, name: &str, side: f32) -> Element {
    let Some(picture) = picture else {
        let palette = Palette::current();
        let gray = palette.secondary_label;
        let opaque = palette.window_background.mix(gray, gray.a);
        return Avatar::named(name)
            .style(move |style| AvatarStyle {
                background: StateValue::new(ShapeStyle::Color(opaque)),
                font: style.font.scaled(side / style.size),
                size: side,
                ..style
            })
            .into_element();
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .overflow(Overflow::Clip)
        .child(covering(picture, side, side).background(Color::WHITE))
        .into_element()
}

pub fn covering(picture: impl Into<Bytes>, frame_width: f32, frame_height: f32) -> Rect {
    let picture = picture.into();
    let (width, height) = pixel_size(&picture).unwrap_or((16, 10));
    let scale = (frame_width / width as f32).max(frame_height / height as f32);
    let (width, height) = (width as f32 * scale, height as f32 * scale);
    rect()
        .position(
            Position::new_absolute()
                .left((frame_width - width) / 2.0)
                .top((frame_height - height) / 2.0),
        )
        .child(Image::data(picture).frame(width, height))
}
