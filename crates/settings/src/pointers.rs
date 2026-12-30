use bk::app::use_watched;
use bk::patterns::settings::Pane;
use bk::prelude::*;
use config::{
    FoundMouse, SCROLL_SPEEDS, SecondaryButton, SecondaryClick, SwipeFingers, TRACKING_SPEEDS,
    Trackpad, domain_path,
};

use crate::controls::{GRAY, StoredChoice, StoredSwitch, embedded, keep, pane_form, use_synced};
use crate::localize::tr;
use crate::mouse_page::{
    MousePage, Opened, bottom, mice_section, opened_title, per_app, use_mouse_settings,
};

pub const MOUSE: &str = "mouse";
pub const MOUSE_PAGE: &str = "mouse-device";
pub const TRACKPAD: &str = "trackpad";
const TICKS: usize = 10;

pub fn mouse_pane(mice: Vec<FoundMouse>, opened: State<Opened>) -> Pane {
    let title = opened_title(&mice, &opened.read());
    Pane::new(
        MOUSE,
        tr!("mouse"),
        Symbol::CapsuleOnRectangle,
        GRAY,
        pane_form(MouseSettings {
            mice: mice.clone(),
            opened,
        }),
    )
    .topic(tr!("tracking-speed"))
    .topic(tr!("natural-scrolling"))
    .topic(tr!("secondary-click"))
    .topic(tr!("scrolling-speed"))
    .topic(tr!("pointer-acceleration"))
    .topic(tr!("mouse-per-app"))
    .topic(tr!("mouse-identify"))
    .page(Pane::new(
        MOUSE_PAGE,
        title,
        Symbol::CapsuleOnRectangle,
        GRAY,
        pane_form(MousePage { mice, opened }),
    ))
}

pub fn trackpad_pane() -> Pane {
    Pane::new(
        TRACKPAD,
        tr!("trackpad"),
        Symbol::MenubarDockRectangle,
        GRAY,
        pane_form(TrackpadSettings),
    )
    .topic(tr!("tracking-speed"))
    .topic(tr!("secondary-click"))
    .topic(tr!("tap-to-click"))
    .topic(tr!("natural-scrolling"))
    .topic(tr!("scrolling-speed"))
    .topic(tr!("swipe-between-desktops"))
    .topic(tr!("mission-control"))
}

#[derive(PartialEq)]
struct Speed {
    domain: &'static str,
    key: &'static str,
    label: &'static str,
    range: (f32, f32),
    value: f32,
}

impl Speed {
    fn tracking(domain: &'static str, value: f32) -> Row {
        Row::new(tr!("tracking-speed")).control(Speed {
            domain,
            key: "tracking-speed",
            label: tr!("tracking-speed"),
            range: TRACKING_SPEEDS.into_inner(),
            value,
        })
    }

    fn scrolling(domain: &'static str, value: f32) -> Row {
        Row::new(tr!("scrolling-speed")).control(Speed {
            domain,
            key: "scroll-speed",
            label: tr!("scrolling-speed"),
            range: SCROLL_SPEEDS.into_inner(),
            value,
        })
    }
}

impl Component for Speed {
    fn render(&self) -> impl IntoElement {
        let (domain, key) = (self.domain, self.key);
        let shown = use_synced(self.value, move |speed: f32| keep(domain, key, speed));
        Slider::new(self.label, shown)
            .range(self.range.0..=self.range.1)
            .number_of_tick_marks(TICKS)
            .labels(&[tr!("speed-slow"), tr!("speed-fast")])
    }
}

fn natural_scrolling(domain: &'static str, on: bool, detail: &'static str) -> Row {
    Row::new(tr!("natural-scrolling"))
        .detail(detail)
        .control(StoredSwitch {
            domain,
            key: "natural-scrolling",
            label: tr!("natural-scrolling"),
            on,
        })
}

fn choice(
    domain: &'static str,
    key: &'static str,
    label: &'static str,
    choices: Vec<(&'static str, &'static str)>,
    chosen: usize,
) -> StoredChoice {
    StoredChoice {
        domain,
        key,
        label,
        choices,
        chosen,
    }
}

#[derive(PartialEq)]
struct MouseSettings {
    mice: Vec<FoundMouse>,
    opened: State<Opened>,
}

impl Component for MouseSettings {
    fn render(&self) -> impl IntoElement {
        let mouse = use_mouse_settings();
        let secondary = choice(
            MOUSE,
            "secondary-click",
            tr!("secondary-click"),
            vec![
                ("right", tr!("click-right-side")),
                ("left", tr!("click-left-side")),
            ],
            usize::from(mouse.secondary_click == SecondaryButton::Left),
        );
        let general = Section::titled(tr!("mouse-general"))
            .footer(tr!("mouse-general-note"))
            .row(Speed::tracking(MOUSE, mouse.tracking_speed))
            .row(
                Row::new(tr!("pointer-acceleration"))
                    .detail(tr!("mouse-acceleration-detail"))
                    .control(StoredSwitch {
                        domain: MOUSE,
                        key: "acceleration",
                        label: tr!("pointer-acceleration"),
                        on: mouse.acceleration,
                    }),
            )
            .row(natural_scrolling(
                MOUSE,
                mouse.natural_scrolling,
                tr!("natural-scrolling-detail"),
            ))
            .row(Row::new(tr!("secondary-click")).control(secondary))
            .row(Speed::scrolling(MOUSE, mouse.scroll_speed));
        let form = Form::new();
        let form = match self.mice.is_empty() {
            true => form,
            false => form.section(mice_section(&self.mice, &mouse, self.opened)),
        };
        form.section(general)
            .section(per_app(&mouse, &self.mice, self.opened))
            .section(bottom())
    }
}

#[derive(PartialEq)]
struct TrackpadSettings;

impl Component for TrackpadSettings {
    fn render(&self) -> impl IntoElement {
        let trackpad = use_watched(|| vec![domain_path(TRACKPAD)], Trackpad::load);
        let trackpad = trackpad.read();
        let shown = use_state(|| 0);
        let tabs = SegmentedControl::new(tr!("trackpad"), shown)
            .segment(tr!("point-and-click"))
            .segment(tr!("scroll-and-zoom"))
            .segment(tr!("more-gestures"));
        let section = match *shown.read() {
            0 => point_and_click(&trackpad),
            1 => Section::new()
                .row(natural_scrolling(
                    TRACKPAD,
                    trackpad.natural_scrolling,
                    tr!("natural-scrolling-detail"),
                ))
                .row(Speed::scrolling(TRACKPAD, trackpad.scroll_speed)),
            _ => Section::new()
                .row(swipe(
                    "swipe-between-desktops",
                    tr!("swipe-between-desktops"),
                    [
                        tr!("gesture-off"),
                        tr!("swipe-sideways-three"),
                        tr!("swipe-sideways-four"),
                    ],
                    trackpad.swipe_between_desktops,
                ))
                .row(swipe(
                    "mission-control",
                    tr!("mission-control"),
                    [
                        tr!("gesture-off"),
                        tr!("swipe-up-three"),
                        tr!("swipe-up-four"),
                    ],
                    trackpad.mission_control,
                )),
        };
        VStack::new()
            .width(Size::fill())
            .cross_align(Alignment::Center)
            .spacing(SPACE_3)
            .child(tabs)
            .child(embedded(Form::new().section(section)))
    }
}

fn point_and_click(trackpad: &Trackpad) -> Section {
    let secondary = choice(
        TRACKPAD,
        "secondary-click",
        tr!("secondary-click"),
        vec![
            ("two-fingers", tr!("click-two-fingers")),
            ("bottom-right-corner", tr!("click-bottom-right")),
        ],
        usize::from(trackpad.secondary_click == SecondaryClick::BottomRightCorner),
    );
    Section::new()
        .row(Speed::tracking(TRACKPAD, trackpad.tracking_speed))
        .row(Row::new(tr!("secondary-click")).control(secondary))
        .row(
            Row::new(tr!("tap-to-click"))
                .detail(tr!("tap-to-click-detail"))
                .control(StoredSwitch {
                    domain: TRACKPAD,
                    key: "tap-to-click",
                    label: tr!("tap-to-click"),
                    on: trackpad.tap_to_click,
                }),
        )
}

fn swipe(
    key: &'static str,
    label: &'static str,
    labels: [&'static str; 3],
    fingers: SwipeFingers,
) -> Row {
    Row::new(label).control(choice(
        TRACKPAD,
        key,
        label,
        SwipeFingers::KEYS.iter().copied().zip(labels).collect(),
        SwipeFingers::ALL
            .iter()
            .position(|each| *each == fingers)
            .unwrap_or_default(),
    ))
}
