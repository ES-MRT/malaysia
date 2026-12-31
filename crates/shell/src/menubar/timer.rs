use bk::modifiers::ViewModifiers;
use bk::platform::PopupHandle;
use bk::style::text;
use bk::styles::{ShapeStyle, SystemColor};
use bk::symbol::{Image, Symbol, TemplateRenderingMode};
use ctdesign::HEADLINE;
use design::{
    MENUBAR_CAPSULE_CONTENT, MENUBAR_CAPSULE_INK, MENUBAR_CAPSULE_TIMER_GAP, TIMER_BUTTON,
    TIMER_BUTTON_GAP, TIMER_CLOSE_FILL, TIMER_FONT, TIMER_GLYPH, TIMER_HEIGHT, TIMER_INSET_X,
    TIMER_REPEAT_FILL, TIMER_WIDTH,
};
use freya_core::prelude::*;
use torin::prelude::{Alignment, Content, Direction, Gaps, Size};

use super::activity::round_button;
use super::printing::tinted;
use crate::localize::tr;
use crate::shared::feeds::timer::{clock_text, start_timer, stop_timer};
use crate::shared::status::capsule;
use crate::shared::status::item::label_width;

const TIMER: &[u8] = include_bytes!("../control_center/symbols/cc-timer.svg");
const ORANGE: ShapeStyle = ShapeStyle::System(SystemColor::Orange);
pub(super) const PANEL_SIZE: (f32, f32) = (TIMER_WIDTH, TIMER_HEIGHT);

pub(super) fn compact(left: u64) -> (f32, Rect) {
    let time = clock_text(left);
    let widest = time.replace(|digit: char| digit.is_ascii_digit(), "0");
    let width =
        MENUBAR_CAPSULE_CONTENT + MENUBAR_CAPSULE_TIMER_GAP + label_width(&widest, HEADLINE);
    let mark = Image::data(TIMER).rendering_mode(TemplateRenderingMode::Template);
    let ink = match left {
        0 => ShapeStyle::System(SystemColor::Red),
        _ => ORANGE,
    };
    let content = rect()
        .spacing(MENUBAR_CAPSULE_TIMER_GAP)
        .child(tinted(mark, MENUBAR_CAPSULE_CONTENT, ORANGE))
        .child(text(time, HEADLINE, MENUBAR_CAPSULE_INK).foreground_style(ink));
    (width, content)
}

pub(super) struct TimerPanel {
    pub(super) left: State<Option<u64>>,
}

impl App for TimerPanel {
    fn render(&self) -> impl IntoElement {
        let left = self.left;
        let panel = capsule::panel(PANEL_SIZE);
        use_side_effect(move || {
            if left.read().is_none() {
                PopupHandle::get().close();
            }
        });
        let title = match *left.read() {
            Some(running @ 1..) => clock_text(running),
            _ => tr!("cc-timer").to_owned(),
        };
        let repeat = tinted(Image::system(Symbol::ArrowClockwise), TIMER_GLYPH, ORANGE);
        let close = Image::system(Symbol::XMark)
            .size(TIMER_GLYPH)
            .color(MENUBAR_CAPSULE_INK);
        panel
            .padding(Gaps::new_symmetric(0.0, TIMER_INSET_X))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(TIMER_BUTTON_GAP)
            .child(round_button(
                repeat,
                TIMER_BUTTON,
                TIMER_REPEAT_FILL,
                tr!("cc-timer-repeat"),
                start_timer,
            ))
            .child(round_button(
                close,
                TIMER_BUTTON,
                TIMER_CLOSE_FILL,
                tr!("close"),
                stop_timer,
            ))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .cross_align(Alignment::End)
                    .child(
                        text(title, TIMER_FONT, MENUBAR_CAPSULE_INK)
                            .foreground_style(ORANGE)
                            .text_overflow(TextOverflow::Ellipsis),
                    ),
            )
    }
}
