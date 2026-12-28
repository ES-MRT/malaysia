use std::ops::RangeInclusive;

use bk::prelude::*;
use bk::styles::SliderStyle;
use torin::prelude::Position;

pub const NO_CAPTION: Font = Font {
    size: 1,
    line_height: 1,
    line_pitch: 1,
    ..CAPTION
};

#[derive(PartialEq)]
pub struct MarkedSlider {
    pub label: &'static str,
    pub value: State<f32>,
    pub range: RangeInclusive<f32>,
    pub default: f32,
    pub disabled: bool,
}

impl Component for MarkedSlider {
    fn render(&self) -> impl IntoElement {
        let mut width = use_state(|| 0.0f32);
        let style = SliderStyle::tengen();
        let (low, high) = (*self.range.start(), *self.range.end());
        let share = (self.default - low) / (high - low);
        let (knob_width, knob_height) = style.knob_size;
        let left = knob_width / 2.0 + (*width.read() - knob_width) * share;
        let mark = rect()
            .position(
                Position::new_absolute()
                    .left(left - style.tick_size / 2.0)
                    .top((knob_height + style.track_height) / 2.0 + style.tick_gap),
            )
            .width(Size::px(style.tick_size))
            .height(Size::px(2.0 * style.tick_size))
            .background_style(ShapeStyle::Role(Role::SecondaryLabel));
        rect()
            .on_sized(move |event: Event<SizedEventData>| width.set_if_modified(event.area.width()))
            .child(
                Slider::new(self.label, self.value)
                    .range(self.range.clone())
                    .disabled(self.disabled),
            )
            .child(mark)
    }
}
