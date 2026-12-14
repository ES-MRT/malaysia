use std::borrow::Cow;

use bk::prelude::*;
use bk::progress::Spinner;
use ctdesign::{PROGRESS, Rgba, SYSTEM_COLORS};

pub const ORANGE: Rgba = SYSTEM_COLORS[SystemColor::Orange as usize];
pub const GREEN: Rgba = SYSTEM_COLORS[SystemColor::Green as usize];
pub const BLUE: Rgba = SYSTEM_COLORS[SystemColor::Blue as usize];
pub const GRAY: Rgba = SYSTEM_COLORS[SystemColor::Gray as usize];

const SIGNAL: [&[u8]; 3] = [
    include_bytes!("symbols/wifi-1.svg"),
    include_bytes!("symbols/wifi-2.svg"),
    include_bytes!("symbols/wifi-3.svg"),
];

#[derive(PartialEq)]
pub struct LiveSwitch {
    pub label: Cow<'static, str>,
    pub size: ControlSize,
    pub on: bool,
    pub toggle: Callback<bool, ()>,
}

impl Component for LiveSwitch {
    fn render(&self) -> impl IntoElement {
        let mut last = use_state(|| self.on);
        let mut shown = use_state(|| self.on);
        if *last.peek() != self.on {
            last.set(self.on);
            shown.set(self.on);
        }
        let toggle = self.toggle.clone();
        use_side_effect(move || {
            let wanted = *shown.read();
            if wanted != *last.peek() {
                toggle.call(wanted);
            }
        });
        Switch::new(self.label.clone(), shown).size(self.size)
    }
}

pub fn embedded(form: Form) -> Form {
    form.style(|style| FormStyle {
        padding: [0.0; 4],
        ..style
    })
}

pub fn pane_form(view: impl IntoElement) -> Form {
    Form::new()
        .style(|style| FormStyle {
            header_padding: [0.0; 4],
            ..style
        })
        .section(Section::new().header(view))
}

pub fn symbol(glyph: Symbol) -> Image {
    Image::system(glyph).font(BODY)
}

pub fn signal(bars: u8) -> Image {
    Image::data(SIGNAL[bars.clamp(1, 3) as usize - 1])
        .rendering_mode(TemplateRenderingMode::Template)
        .font(BODY)
}

pub fn trailing(children: Vec<Element>) -> impl IntoElement {
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .children(children)
}

pub fn unavailable(message: &'static str) -> Form {
    embedded(Form::new().section(Section::new().row(Row::new(message))))
}

pub fn spinner(label: &'static str) -> Spinner {
    Spinner::new(label).style(|style| SpinnerStyle {
        size: PROGRESS.spinner_sizes[ControlSize::Small as usize],
        ..style
    })
}

pub fn busy_header(title: &'static str, busy: bool, label: &'static str) -> impl IntoElement {
    HStack::new()
        .cross_align(Alignment::Center)
        .child(Text::new(title).font(FormStyle::tengen().header_font))
        .child(Spacer::new())
        .maybe_child(busy.then(|| spinner(label)))
}
