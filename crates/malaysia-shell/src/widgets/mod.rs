mod calendar;

use ctdesign::Rgba;
use freya_core::prelude::*;
use malaysia_design::WIDGET_SMALL;

#[derive(Clone, Copy, PartialEq)]
pub enum WidgetKind {
    Calendar,
}

#[derive(Clone, Copy, PartialEq)]
pub enum WidgetSize {
    Small,
}

impl WidgetSize {
    pub fn points(self) -> (f32, f32) {
        match self {
            Self::Small => (WIDGET_SMALL, WIDGET_SMALL),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct WidgetInstance {
    pub kind: WidgetKind,
    pub size: WidgetSize,
}

#[derive(PartialEq)]
pub struct WidgetView {
    pub instance: WidgetInstance,
    pub background: Rgba,
    pub on_measured: Callback<Event<SizedEventData>, ()>,
}

impl Component for WidgetView {
    fn render(&self) -> impl IntoElement {
        match self.instance.kind {
            WidgetKind::Calendar => calendar::Calendar {
                size: self.instance.size.points(),
                background: self.background,
                on_measured: self.on_measured.clone(),
            },
        }
    }
}
