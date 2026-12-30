use std::collections::VecDeque;
use std::time::Duration;

use bk::buttons::MenuButton;
use bk::menu::MenuItem;
use bk::platform::Timers;
use bk::prelude::*;
use config::{
    Adaptive, Curve, HomeLight, LightBar, Motion, PadAction, PadLayout, PadMode, PlayerLight,
    Profile, Stick, Travel,
};
use gamepads::codes::{ABS_PROFILE, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
use gamepads::live::Live;
use gamepads::triggers::reach;
use gamepads::xbox::TriggerMotors;
use gamepads::{Family, Kind, Motor, Part};
use services::gamepads::{Controller, Force, play, play_triggers, use_profile_in_use, use_timing};

use crate::controller_drawings::charts::{bar_svg, curve_chart_svg, stick_graph_svg, traces_svg};
use crate::controller_drawings::labels::face_letter;
use crate::controller_look::{GREEN, RED, accent, grid, pad_of, piece_of, svg_image};
use crate::controller_page::{codes, part_label, parts};
use crate::controller_scope::{Scope, ScopedChoice, ScopedSlider, ScopedSwitch, Unit, path};
use crate::controls::{secondary, use_synced};
use crate::localize::tr;

const GRAPH: f32 = 132.0;
const CURVE: f32 = 96.0;
const HISTORY_SECONDS: usize = 10;
const SAMPLES: usize = 160;
const SAMPLE_EVERY: Duration =
    Duration::from_micros((HISTORY_SECONDS * 1_000_000 / SAMPLES) as u64);
const TEST: Duration = Duration::from_millis(1000);
const ORANGE: Rgba = Rgba::rgb8(0xff, 0x95, 0x00);

pub fn choice<T: Copy + PartialEq + serde::Serialize + 'static>(
    scope: &Scope,
    at: &[&str],
    label: &'static str,
    choices: Vec<(T, &'static str)>,
    current: T,
) -> ScopedChoice<T> {
    ScopedChoice {
        scope: scope.clone(),
        path: path(at),
        label,
        choices,
        current,
    }
}

pub fn switch(scope: &Scope, at: &[&str], label: &'static str, on: bool) -> ScopedSwitch {
    ScopedSwitch {
        scope: scope.clone(),
        path: path(at),
        label,
        on,
    }
}

pub fn slider(
    scope: &Scope,
    at: &[&str],
    label: &'static str,
    value: f32,
    unit: Unit,
) -> ScopedSlider {
    ScopedSlider {
        scope: scope.clone(),
        path: path(at),
        label,
        value,
        range: (0.0, 1.0),
        unit,
        ends: None,
    }
}

pub fn curves(pedal: bool) -> Vec<(Curve, &'static str)> {
    let mut all = vec![
        (Curve::Linear, tr!("pad-curve-linear")),
        (Curve::Smooth, tr!("pad-curve-smooth")),
        (Curve::Aggressive, tr!("pad-curve-aggressive")),
    ];
    if pedal {
        all.push((Curve::Progressive, tr!("pad-curve-progressive")));
    }
    all.push((Curve::Custom, tr!("pad-curve-custom")));
    all
}

pub fn curve_rows(scope: &Scope, at: &[&str], curve: Curve, custom: f32, pedal: bool) -> Vec<Row> {
    let curve_path = [at, &["curve"]].concat();
    let mut rows = vec![Row::new(tr!("pad-curve")).control(choice(
        scope,
        &curve_path,
        tr!("pad-curve"),
        curves(pedal),
        curve,
    ))];
    if curve == Curve::Custom {
        let custom_path = [at, &["custom"]].concat();
        rows.push(Row::new(tr!("pad-curve-shape")).control(ScopedSlider {
            range: (0.3, 3.0),
            ends: Some((tr!("pad-curve-quick"), tr!("pad-curve-gentle"))),
            ..slider(
                scope,
                &custom_path,
                tr!("pad-curve-shape"),
                custom,
                Unit::Percent,
            )
        }));
    }
    rows
}

fn own_rows(kind: Kind, profile: &Profile, scope: &Scope, controller: &Controller) -> Vec<Row> {
    let device = &profile.device;
    let rumble = &profile.rumble;
    let players = || {
        vec![
            (PlayerLight::Automatic, tr!("pad-automatic")),
            (PlayerLight::One, tr!("pad-player-1")),
            (PlayerLight::Two, tr!("pad-player-2")),
            (PlayerLight::Three, tr!("pad-player-3")),
            (PlayerLight::Four, tr!("pad-player-4")),
            (PlayerLight::Off, tr!("pad-lights-off")),
        ]
    };
    let home_light = || {
        Row::new(tr!("pad-home-light")).control(choice(
            scope,
            &["device", "home-light"],
            tr!("pad-home-light"),
            vec![
                (HomeLight::On, tr!("pad-light-on")),
                (HomeLight::Dim, tr!("pad-light-dim")),
                (HomeLight::Off, tr!("pad-light-off")),
            ],
            device.home_light,
        ))
    };
    let motion_switch = || {
        Row::new(tr!("pad-motion")).control(MotionSwitch {
            scope: scope.clone(),
            on: device.motion != Motion::Off,
        })
    };
    let trigger_rumble = || match TriggerMotors::reachable(&controller.main) {
        true => Row::new(tr!("pad-trigger-rumble"))
            .detail(tr!("pad-trigger-rumble-detail"))
            .control(switch(
                scope,
                &["rumble", "trigger-motors"],
                tr!("pad-trigger-rumble"),
                rumble.trigger_motors,
            )),
        false => not_available(
            tr!("pad-trigger-rumble"),
            tr!("pad-trigger-rumble-unavailable"),
        ),
    };
    let touch_mouse = || {
        Row::new(tr!("pad-touchpad-mouse")).control(switch(
            scope,
            &["device", "touchpad-mouse"],
            tr!("pad-touchpad-mouse"),
            device.touchpad_mouse,
        ))
    };
    let nintendo_layout = |detail| {
        Row::new(tr!("pad-nintendo-layout"))
            .detail(detail)
            .control(NintendoLayout {
                scope: scope.clone(),
                on: profile.layout == PadLayout::Own,
            })
    };
    let digital =
        || Row::value(tr!("pad-zl-zr"), tr!("pad-buttons-value")).detail(tr!("pad-zl-zr-detail"));
    let set = |parts: &[Part]| {
        let count = parts
            .iter()
            .filter(|part| {
                profile
                    .buttons
                    .get(&part.key())
                    .is_some_and(|action| *action != PadAction::Default)
            })
            .count();
        tr!("pad-set-count", count = count)
    };
    let pad_mode = |side: &'static str, label: &'static str, mode: PadMode| {
        Row::new(label).control(choice(
            scope,
            &["pads", side],
            label,
            vec![
                (PadMode::Mouse, tr!("pad-mode-mouse")),
                (PadMode::Dpad, tr!("pad-dpad")),
                (PadMode::Stick, tr!("pad-mode-stick")),
                (PadMode::Scroll, tr!("pad-mode-scroll")),
                (PadMode::Nothing, tr!("pad-nothing")),
            ],
            mode,
        ))
    };
    let steam_motion = || {
        Row::new(tr!("pad-motion")).control(choice(
            scope,
            &["device", "motion"],
            tr!("pad-motion"),
            vec![
                (Motion::Always, tr!("pad-motion-always")),
                (Motion::TouchingRightStick, tr!("pad-motion-right-stick")),
                (Motion::TouchingRightPad, tr!("pad-motion-right-pad")),
                (Motion::Off, tr!("pad-motion-off")),
            ],
            device.motion,
        ))
    };
    match kind {
        Kind::Xbox360 => vec![
            Row::new(tr!("pad-ring-light"))
                .detail(tr!("pad-ring-light-detail"))
                .control(choice(
                    scope,
                    &["device", "player"],
                    tr!("pad-ring-light"),
                    players(),
                    device.player,
                )),
            Row::new(tr!("pad-vibration"))
                .detail(tr!("pad-two-motors"))
                .control(switch(
                    scope,
                    &["rumble", "on"],
                    tr!("pad-vibration"),
                    rumble.on,
                )),
            Row::value(
                tr!("pad-connection"),
                crate::game_controllers::connection(controller),
            )
            .detail(tr!("pad-connection-detail")),
        ],
        Kind::XboxOne => vec![
            trigger_rumble(),
            Row::new(tr!("pad-share-button-xbox"))
                .detail(tr!("pad-share-series"))
                .control(ButtonAction {
                    current: profile
                        .buttons
                        .get(&Part::Share.key())
                        .copied()
                        .unwrap_or(PadAction::Screenshot),
                    ..button_action(scope, kind, controller, Part::Share, profile)
                }),
            home_light(),
        ],
        Kind::Elite => vec![
            match controller.main.axes.contains(&ABS_PROFILE) {
                true => Row::new(tr!("pad-onboard-profile"))
                    .detail(tr!("pad-onboard-profile-detail"))
                    .control(OnboardProfile(controller.clone())),
                false => not_available(
                    tr!("pad-onboard-profile"),
                    tr!("pad-onboard-profile-unavailable"),
                ),
            },
            Row::value(
                tr!("pad-paddles"),
                set(&[
                    Part::Paddle(1),
                    Part::Paddle(2),
                    Part::Paddle(3),
                    Part::Paddle(4),
                ]),
            )
            .detail(tr!("pad-paddles-detail")),
            Row::new(tr!("pad-trigger-travel"))
                .detail(tr!("pad-trigger-travel-detail"))
                .control(travel(scope, profile.triggers.travel)),
            trigger_rumble(),
        ],
        Kind::DualShock4 => vec![
            Row::new(tr!("pad-light-bar")).control(light_bar(scope, device.light_bar)),
            touch_mouse().detail(tr!("pad-touchpad-mouse-detail")),
            motion_switch().detail(tr!("pad-motion-detail")),
            Row::new(tr!("pad-speaker")).control(slider(
                scope,
                &["device", "speaker"],
                tr!("pad-speaker"),
                device.speaker,
                Unit::Percent,
            )),
        ],
        Kind::DualSense => vec![
            Row::new(tr!("pad-adaptive"))
                .detail(tr!("pad-adaptive-detail"))
                .control(adaptive(scope, profile.triggers.adaptive)),
            Row::new(tr!("pad-haptics")).control(slider(
                scope,
                &["rumble", "haptics"],
                tr!("pad-haptics"),
                rumble.haptics,
                Unit::Percent,
            )),
            Row::new(tr!("pad-player-lights")).control(choice(
                scope,
                &["device", "player"],
                tr!("pad-player-lights"),
                players(),
                device.player,
            )),
            touch_mouse(),
            Row::new(tr!("pad-microphone"))
                .detail(tr!("pad-microphone-detail"))
                .control(switch(
                    scope,
                    &["device", "microphone"],
                    tr!("pad-microphone"),
                    device.microphone,
                )),
            motion_switch(),
        ],
        Kind::SwitchPro => vec![
            nintendo_layout(tr!("pad-nintendo-layout-detail")),
            motion_switch(),
            home_light(),
            digital(),
        ],
        Kind::Switch2Pro => vec![
            nintendo_layout(tr!("pad-nintendo-layout-short")),
            Row::new(tr!("pad-c")).control(button_action(
                scope,
                kind,
                controller,
                Part::C,
                profile,
            )),
            Row::value(
                tr!("pad-back-buttons"),
                set(&[Part::Grip(1), Part::Grip(2)]),
            )
            .detail(tr!("pad-back-buttons-detail")),
            motion_switch(),
            digital(),
        ],
        Kind::Steam2015 => vec![
            pad_mode("left", tr!("pad-left-pad"), profile.pads.left)
                .detail(tr!("pad-left-pad-detail")),
            pad_mode("right", tr!("pad-right-pad"), profile.pads.right),
            haptic(scope, profile, controller),
            steam_motion(),
            Row::value(tr!("pad-grips"), set(&[Part::Grip(1), Part::Grip(2)]))
                .detail(tr!("pad-grips-two")),
            two_stage(scope, profile.triggers.two_stage),
        ],
        Kind::Steam2026 => vec![
            pad_mode("left", tr!("pad-left-pad"), profile.pads.left),
            pad_mode("right", tr!("pad-right-pad"), profile.pads.right),
            Row::new(tr!("pad-pad-sensitivity")).control(slider(
                scope,
                &["pads", "sensitivity"],
                tr!("pad-pad-sensitivity"),
                profile.pads.sensitivity,
                Unit::Percent,
            )),
            haptic(scope, profile, controller),
            steam_motion(),
            Row::value(
                tr!("pad-grips"),
                set(&[Part::Grip(1), Part::Grip(2), Part::Grip(3), Part::Grip(4)]),
            )
            .detail(tr!("pad-grips-four")),
        ],
        _ => vec![
            Row::new(tr!("pad-identify-buttons-row"))
                .detail(tr!("pad-identify-buttons-detail"))
                .control(IdentifyButtons {
                    controller: controller.clone(),
                }),
            Row::new(tr!("pad-read-as")).control(ReadAs {
                scope: scope.clone(),
                current: profile.layout,
            }),
            Row::new(tr!("pad-vibration"))
                .detail(tr!("pad-generic-rumble-detail"))
                .control(Button::new(tr!("pad-try")).on_press({
                    let controller = controller.clone();
                    move |_| play(&controller, Force::Rumble(1.0, 1.0), TEST, 1.0)
                })),
        ],
    }
}

fn not_available(title: &'static str, reason: &'static str) -> Row {
    Row::value(title, tr!("graphics-unavailable")).detail(reason)
}

fn haptic(scope: &Scope, profile: &Profile, controller: &Controller) -> Row {
    match controller.main.vibrates {
        true => Row::new(tr!("pad-haptic-steps"))
            .detail(tr!("pad-haptic-steps-detail"))
            .control(switch(
                scope,
                &["pads", "haptic-steps"],
                tr!("pad-haptic-steps"),
                profile.pads.haptic_steps,
            )),
        false => not_available(
            tr!("pad-haptic-steps"),
            tr!("pad-steam-vibration-unavailable"),
        ),
    }
}

fn travel(scope: &Scope, current: Travel) -> ScopedChoice<Travel> {
    choice(
        scope,
        &["triggers", "travel"],
        tr!("pad-trigger-travel"),
        vec![
            (Travel::Full, tr!("pad-travel-full")),
            (Travel::Short, tr!("pad-travel-short")),
            (Travel::Shortest, tr!("pad-travel-shortest")),
        ],
        current,
    )
}

fn adaptive(scope: &Scope, current: Adaptive) -> ScopedChoice<Adaptive> {
    choice(
        scope,
        &["triggers", "adaptive"],
        tr!("pad-adaptive"),
        vec![
            (Adaptive::ByGame, tr!("pad-adaptive-game")),
            (Adaptive::Soft, tr!("pad-adaptive-soft")),
            (Adaptive::Off, tr!("pad-adaptive-off")),
        ],
        current,
    )
}

fn two_stage(scope: &Scope, on: bool) -> Row {
    Row::new(tr!("pad-two-stage"))
        .detail(tr!("pad-two-stage-detail"))
        .control(switch(
            scope,
            &["triggers", "two-stage"],
            tr!("pad-two-stage"),
            on,
        ))
}

fn light_bar(scope: &Scope, current: LightBar) -> HStack {
    let colors = [
        (LightBar::Blue, 0x0078f9ffu32),
        (LightBar::Red, 0xff3b30ff),
        (LightBar::Green, 0x34c759ff),
        (LightBar::Pink, 0xff2d55ff),
        (LightBar::White, 0xf2f2f7ff),
        (LightBar::Off, 0x3a3a3cff),
    ];
    let shown = colors
        .iter()
        .find(|(bar, _)| *bar == current)
        .map_or(0x0078f9ff, |(_, color)| *color);
    HStack::new()
        .spacing(SPACE_2)
        .cross_align(Alignment::Center)
        .child(
            rect()
                .width(Size::px(18.0))
                .height(Size::px(18.0))
                .corner_radius(9.0)
                .background_style(ShapeStyle::Color(Rgba::rgb8(
                    (shown >> 24) as u8,
                    (shown >> 16) as u8,
                    (shown >> 8) as u8,
                ))),
        )
        .child(choice(
            scope,
            &["device", "light-bar"],
            tr!("pad-light-bar"),
            vec![
                (LightBar::Blue, tr!("pad-color-blue")),
                (LightBar::Red, tr!("pad-color-red")),
                (LightBar::Green, tr!("pad-color-green")),
                (LightBar::Pink, tr!("pad-color-pink")),
                (LightBar::White, tr!("pad-color-white")),
                (LightBar::Off, tr!("pad-lights-off")),
            ],
            current,
        ))
}

#[derive(PartialEq)]
struct MotionSwitch {
    scope: Scope,
    on: bool,
}

impl Component for MotionSwitch {
    fn render(&self) -> impl IntoElement {
        let scope = self.scope.clone();
        let shown = use_synced(self.on, move |on| {
            scope.store(
                &["device", "motion"],
                crate::game_controllers::key_of(if on { Motion::Always } else { Motion::Off }),
            )
        });
        Switch::new(tr!("pad-motion"), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct NintendoLayout {
    scope: Scope,
    on: bool,
}

impl Component for NintendoLayout {
    fn render(&self) -> impl IntoElement {
        let scope = self.scope.clone();
        let shown = use_synced(self.on, move |on| {
            scope.store(
                &["layout"],
                crate::game_controllers::key_of(if on {
                    PadLayout::Own
                } else {
                    PadLayout::SouthIsA
                }),
            )
        });
        Switch::new(tr!("pad-nintendo-layout"), shown).size(ControlSize::Mini)
    }
}

#[derive(PartialEq)]
struct OnboardProfile(Controller);

impl Component for OnboardProfile {
    fn render(&self) -> impl IntoElement {
        let in_use = use_profile_in_use(&self.0);
        secondary(match *in_use.read() {
            Some(0) => tr!("pad-profile-default").to_owned(),
            Some(number) => tr!("pad-profile-numbered", number = number),
            None => String::new(),
        })
    }
}

#[derive(PartialEq)]
struct ReadAs {
    scope: Scope,
    current: PadLayout,
}

impl Component for ReadAs {
    fn render(&self) -> impl IntoElement {
        let scope = self.scope.clone();
        crate::controls::choice_popup(
            tr!("pad-read-as"),
            [
                (PadLayout::Own, tr!("pad-read-standard")),
                (PadLayout::SouthIsB, tr!("pad-read-raw")),
            ],
            self.current,
            move |layout| scope.store(&["layout"], crate::game_controllers::key_of(layout)),
        )
    }
}

#[derive(PartialEq)]
struct IdentifyButtons {
    controller: Controller,
}

impl Component for IdentifyButtons {
    fn render(&self) -> impl IntoElement {
        let mut asking = use_state(|| None::<usize>);
        let live = services::gamepads::use_live(&self.controller);
        let numbered = gamepads::live::numbered(&self.controller.main);
        let names = [
            tr!("pad-a"),
            tr!("pad-b"),
            tr!("pad-x"),
            tr!("pad-y"),
            tr!("pad-lb"),
            tr!("pad-rb"),
        ];
        let step = *asking.read();
        if let (Some(index), Some(live)) = (step, *live.read()) {
            let pressed =
                (1..=numbered.len() as u8).find(|number| live.held.has(Part::Number(*number)));
            if let Some(number) = pressed {
                let key = crate::game_controllers::key_of(
                    [
                        "south",
                        "east",
                        "west",
                        "north",
                        "left-shoulder",
                        "right-shoulder",
                    ][index],
                );
                let code = numbered
                    .get(usize::from(number) - 1)
                    .copied()
                    .unwrap_or_default();
                let _ = crate::game_controllers::store(
                    &["controllers", &self.controller.key, "identified", &key],
                    i64::from(code),
                );
                asking.set((index + 1 < names.len()).then_some(index + 1));
            }
        }
        match step {
            Some(index) => secondary(tr!("pad-press-button", name = names[index])).into_element(),
            None => Button::new(tr!("pad-identify-buttons"))
                .on_press(move |_| asking.set(Some(0)))
                .into_element(),
        }
    }
}

pub fn part_glyph(kind: Kind, part: Part) -> Element {
    let (text, shape) = glyph(kind, part);
    shape.view(text)
}

fn glyph(kind: Kind, part: Part) -> (String, Glyph) {
    match part {
        Part::South | Part::East | Part::West | Part::North
            if kind.family() == Family::PlayStation =>
        {
            let symbol = match part {
                Part::South => "✕",
                Part::East => "○",
                Part::West => "□",
                _ => "△",
            };
            (symbol.to_owned(), Glyph::Round(false))
        }
        Part::South | Part::East | Part::West | Part::North => (
            piece_of(kind, part)
                .map_or("", |piece| face_letter(pad_of(kind), piece))
                .to_owned(),
            Glyph::Round(false),
        ),
        Part::LeftStick | Part::RightStick => (
            if part == Part::LeftStick { "L" } else { "R" }.to_owned(),
            Glyph::Round(true),
        ),
        Part::Number(number) => (number.to_string(), Glyph::Round(false)),
        Part::LeftShoulder | Part::RightShoulder | Part::LeftTrigger | Part::RightTrigger => {
            let names = match kind.family() {
                Family::PlayStation => ["L1", "R1", "L2", "R2"],
                Family::Nintendo => ["L", "R", "ZL", "ZR"],
                _ => ["LB", "RB", "LT", "RT"],
            };
            let index = [
                Part::LeftShoulder,
                Part::RightShoulder,
                Part::LeftTrigger,
                Part::RightTrigger,
            ]
            .iter()
            .position(|own| *own == part)
            .unwrap_or(0);
            (names[index].to_owned(), Glyph::Bumper(index >= 2))
        }
        Part::Dpad => ("✚".to_owned(), Glyph::Plain),
        Part::Touchpad | Part::LeftPad | Part::RightPad => (String::new(), Glyph::Pad),
        Part::Paddle(number) if kind == Kind::Wheel => (
            (if number == 1 {
                tr!("pad-paddle-minus")
            } else {
                tr!("pad-paddle-plus")
            })
            .to_owned(),
            Glyph::Key,
        ),
        Part::Paddle(number) => (format!("P{number}"), Glyph::Key),
        Part::Grip(number) => (
            match kind {
                Kind::Steam2015 if number == 1 => tr!("pad-key-grip-left"),
                Kind::Steam2015 => tr!("pad-key-grip-right"),
                Kind::Switch2Pro => ["GL", "GR"][usize::from(number.clamp(1, 2) - 1)],
                _ => ["L4", "L5", "R4", "R5"][usize::from(number.clamp(1, 4) - 1)],
            }
            .to_owned(),
            Glyph::Key,
        ),
        other => (key_word(kind, other).to_owned(), Glyph::Key),
    }
}

fn key_word(kind: Kind, part: Part) -> &'static str {
    match (kind, part) {
        (Kind::Xbox360, Part::Select) => "BACK",
        (Kind::Xbox360, Part::Start) => "START",
        (Kind::Xbox360, Part::Home) => tr!("pad-key-guide"),
        (Kind::DualShock4, Part::Select) => "SHARE",
        (Kind::DualSense, Part::Select) => tr!("pad-key-create"),
        (Kind::DualShock4 | Kind::DualSense, Part::Start) => "OPT",
        (Kind::SwitchPro | Kind::Switch2Pro, Part::Select) => "−",
        (Kind::SwitchPro | Kind::Switch2Pro, Part::Start) => "+",
        (Kind::Steam2015, Part::Select) => "◀",
        (Kind::Steam2015, Part::Start) => "▶",
        (_, Part::Select) => tr!("pad-key-view"),
        (_, Part::Start) => tr!("pad-key-menu"),
        (_, Part::Home) => tr!("pad-key-home"),
        (_, Part::Share) => tr!("pad-key-share"),
        (_, Part::Capture) => "CAP",
        (_, Part::Mute) => "MIC",
        (_, Part::C) => "C",
        (_, Part::QuickAccess) => "···",
        _ => "",
    }
}

enum Glyph {
    Round(bool),
    Bumper(bool),
    Key,
    Pad,
    Plain,
}

impl Glyph {
    fn view(self, text: String) -> Element {
        let ink = ShapeStyle::Role(Role::Label);
        let border = Border::new()
            .width(1.2)
            .alignment(BorderAlignment::Inner)
            .fill(color(Palette::current().label));
        let (width, height, radius) = match self {
            Glyph::Round(_) => (16.0, 16.0, 8.0),
            Glyph::Bumper(trigger) => (22.0, 14.0, if trigger { 7.0 } else { 3.0 }),
            Glyph::Key => (
                (text.chars().count() as f32 * 5.0 + 9.0).max(16.0),
                14.0,
                4.0,
            ),
            Glyph::Pad => (22.0, 12.0, 3.0),
            Glyph::Plain => (16.0, 16.0, 0.0),
        };
        let filled = matches!(self, Glyph::Round(true));
        let shape = rect()
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(radius)
            .center()
            .child(
                Text::new(text)
                    .font(Font {
                        size: if height < 16.0 { 7 } else { 9 },
                        line_height: if height < 16.0 { 9 } else { 11 },
                        weight: 700,
                        ..CAPTION_2
                    })
                    .foreground_style(if filled {
                        ShapeStyle::Role(Role::WindowBackground)
                    } else {
                        ink.clone()
                    }),
            );
        let shape = match (filled, matches!(self, Glyph::Plain)) {
            (true, _) => shape.background_style(ink),
            (false, true) => shape,
            (false, false) => shape.border(border),
        };
        rect()
            .width(Size::px(34.0))
            .height(Size::px(16.0))
            .center()
            .child(shape)
            .into_element()
    }
}

#[derive(PartialEq)]
pub struct ButtonAction {
    pub scope: Scope,
    pub kind: Kind,
    pub part: Part,
    pub current: PadAction,
    pub own: Vec<(PadAction, &'static str)>,
    pub choices: Vec<(Part, u16)>,
}

pub fn button_action(
    scope: &Scope,
    kind: Kind,
    controller: &Controller,
    part: Part,
    profile: &Profile,
) -> ButtonAction {
    ButtonAction {
        scope: scope.clone(),
        kind,
        part,
        choices: codes(kind, controller),
        current: profile
            .buttons
            .get(&part.key())
            .copied()
            .unwrap_or_default(),
        own: Vec::new(),
    }
}

type Label = fn() -> &'static str;

const ACTIONS: [(PadAction, Label); 6] = [
    (PadAction::Screenshot, || tr!("pad-do-screenshot")),
    (PadAction::Recording, || tr!("pad-do-recording")),
    (PadAction::GameMode, || tr!("pad-do-game-mode")),
    (PadAction::Haibara, || tr!("pad-do-haibara")),
    (PadAction::VolumeUp, || tr!("pad-do-volume-up")),
    (PadAction::VolumeDown, || tr!("pad-do-volume-down")),
];

#[derive(Clone, Copy, PartialEq)]
enum Entry {
    Set(PadAction),
    Shown,
    Pick(Pick),
}

impl Component for ButtonAction {
    fn render(&self) -> impl IntoElement {
        let (kind, key) = (self.kind, self.part.key());
        let picking = use_state(|| None::<Pick>);
        let specific = match self.current {
            PadAction::Button(code) => self
                .choices
                .iter()
                .find(|(_, own)| *own == code)
                .map(|(part, _)| part_label(kind, *part)),
            PadAction::Key(code) => Some(tr!("pad-key-named", name = gamepads::keys::name(code))),
            PadAction::Click(code) => Some(click_name(code).to_owned()),
            _ => None,
        };
        let mut entries: Vec<(Entry, String)> = vec![(
            Entry::Set(PadAction::Default),
            tr!("pad-default").to_owned(),
        )];
        let mut separators = vec![1];
        if let Some(specific) = specific {
            entries.push((Entry::Shown, specific));
        }
        entries.extend([
            (
                Entry::Pick(Pick::Button),
                tr!("pad-other-button").to_owned(),
            ),
            (Entry::Pick(Pick::Key), tr!("pad-a-key").to_owned()),
            (Entry::Pick(Pick::Click), tr!("pad-a-click").to_owned()),
        ]);
        separators.push(entries.len());
        entries.extend(
            self.own
                .iter()
                .map(|(action, name)| (Entry::Set(*action), (*name).to_owned())),
        );
        entries.extend(
            ACTIONS
                .iter()
                .map(|(action, name)| (Entry::Set(*action), name().to_owned())),
        );
        separators.push(entries.len());
        entries.push((
            Entry::Set(PadAction::Nothing),
            tr!("pad-no-action").to_owned(),
        ));
        let index = entries
            .iter()
            .position(|(entry, _)| match entry {
                Entry::Set(action) => *action == self.current,
                Entry::Shown => true,
                Entry::Pick(_) => false,
            })
            .unwrap_or(0);
        let (scope, stored_key, chosen_entries) = (
            self.scope.clone(),
            key.clone(),
            entries.iter().map(|(entry, _)| *entry).collect::<Vec<_>>(),
        );
        let chosen = use_synced(index, move |index: usize| match chosen_entries.get(index) {
            Some(Entry::Set(action)) => {
                let value =
                    config::StoredValue::try_from(*action).map_err(std::io::Error::other)?;
                scope.store(&["buttons", &stored_key], value)
            }
            Some(Entry::Pick(pick)) => {
                let mut picking = picking;
                picking.set(Some(*pick));
                Ok(())
            }
            _ => Ok(()),
        });
        let mut popup = PopUpButton::new(part_label(kind, self.part), chosen);
        for (index, (_, name)) in entries.into_iter().enumerate() {
            if separators.contains(&index) {
                popup = popup.separator();
            }
            popup = popup.item(name);
        }
        let scope = self.scope.clone();
        let save = move |action: PadAction| {
            if let Ok(value) = config::StoredValue::try_from(action) {
                let _ = scope.store(&["buttons", &key], value);
            }
            let mut picking = picking;
            picking.set(None);
        };
        let extra = match *picking.read() {
            Some(Pick::Button) => Some(
                MenuButton::new(
                    tr!("pad-other-button"),
                    self.choices
                        .iter()
                        .map(|(part, code)| {
                            MenuItem::action(code.to_string(), part_label(kind, *part))
                        })
                        .collect(),
                )
                .on_activate({
                    let save = save.clone();
                    move |code: String| save(PadAction::Button(code.parse().unwrap_or_default()))
                })
                .into_element(),
            ),
            Some(Pick::Click) => Some(
                MenuButton::new(
                    tr!("pad-a-click"),
                    [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE]
                        .map(|code| MenuItem::action(code.to_string(), click_name(code)))
                        .to_vec(),
                )
                .on_activate({
                    let save = save.clone();
                    move |code: String| save(PadAction::Click(code.parse().unwrap_or_default()))
                })
                .into_element(),
            ),
            Some(Pick::Key) => Some(
                rect()
                    .padding((SPACE_1, SPACE_2))
                    .corner_radius(4.0)
                    .background_style(ShapeStyle::Role(Role::SystemFill))
                    .on_key_down({
                        let save = save.clone();
                        move |event: Event<KeyboardEventData>| {
                            event.prevent_default();
                            if let Some(code) = gamepads::keys::of_code(&event.code.to_string()) {
                                save(PadAction::Key(code));
                            }
                        }
                    })
                    .child(secondary(tr!("pad-press-key")))
                    .into_element(),
            ),
            None => None,
        };
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .maybe_child(extra)
            .child(popup)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Button,
    Key,
    Click,
}

fn click_name(code: u16) -> &'static str {
    match code {
        BTN_RIGHT => tr!("pad-click-right"),
        BTN_MIDDLE => tr!("pad-click-middle"),
        _ => tr!("pad-click-left"),
    }
}

pub fn buttons_tab(form: Form, controller: &Controller, profile: &Profile, scope: &Scope) -> Form {
    let kind = controller.kind;
    let own = own_rows(kind, profile, scope, controller)
        .into_iter()
        .fold(Section::titled(tr!("pad-own")), Section::row);
    let rows = parts(kind, controller).into_iter().map(|part| {
        Row::new(part_label(kind, part))
            .icon(part_glyph(kind, part))
            .control(button_action(scope, kind, controller, part, profile))
    });
    let buttons = rows.fold(
        Section::titled(tr!("pad-buttons")).footer(tr!("pad-buttons-note")),
        Section::row,
    );
    let restore_scope = scope.clone();
    let layout = Section::new()
        .row(
            Row::new(tr!("pad-read-buttons-as"))
                .detail(tr!("pad-read-buttons-as-detail"))
                .control(choice(
                    scope,
                    &["layout"],
                    tr!("pad-read-buttons-as"),
                    vec![
                        (PadLayout::Own, tr!("pad-layout-own")),
                        (PadLayout::SouthIsA, tr!("pad-layout-south-a")),
                        (PadLayout::SouthIsB, tr!("pad-layout-south-b")),
                    ],
                    profile.layout,
                )),
        )
        .child(HStack::new().padding(SPACE_2).child(
            Button::new(tr!("pad-restore-buttons")).on_press(move |_| {
                let _ = restore(&restore_scope, "buttons");
            }),
        ));
    form.section(own).section(buttons).section(layout)
}

pub fn restore(scope: &Scope, what: &str) -> std::io::Result<()> {
    let mut full: Vec<&str> = match scope.app.is_empty() {
        true => vec!["profiles", &scope.profile],
        false => vec!["apps", &scope.app, "changes"],
    };
    full.push(what);
    crate::controls::saved(what, config::unset_controllers(&full))
}

fn stick_card(
    scope: &Scope,
    at: &'static str,
    title: &'static str,
    stick: &Stick,
    reading: (f32, f32),
) -> Section {
    let accent = accent();
    let power = stick.curve.power(stick.custom);
    let reach = reading.0.hypot(reading.1);
    let shaped = gamepads::shape::stick(reading, stick);
    let value = |name: &'static str, shown: String| {
        HStack::new()
            .width(Size::fill())
            .child(secondary(name))
            .child(Spacer::new())
            .child(Text::new(shown))
    };
    let graph = HStack::new()
        .width(Size::fill())
        .padding(SPACE_2)
        .spacing(SPACE_4)
        .child(svg_image(
            stick_graph_svg(reading.0, reading.1, stick.dead_zone, true, accent),
            GRAPH,
            GRAPH,
        ))
        .child(
            VStack::new()
                .spacing(SPACE_1)
                .child(svg_image(
                    curve_chart_svg(power, Some(reach.min(1.0)), accent),
                    CURVE,
                    CURVE,
                ))
                .child(secondary(tr!("pad-curve")).font(CAPTION)),
        )
        .child(
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Start)
                .spacing(SPACE_2)
                .child(value(tr!("pad-axis-x"), signed(shaped.0)))
                .child(value(tr!("pad-axis-y"), signed(-shaped.1)))
                .child(value(
                    tr!("pad-past-dead-zone"),
                    (if reach > stick.dead_zone {
                        tr!("yes")
                    } else {
                        tr!("no")
                    })
                    .to_owned(),
                ))
                .child(secondary(tr!("pad-dead-zone-note")).font(CAPTION)),
        );
    let base = [at];
    let mut section = Section::titled(title)
        .child(graph)
        .row(Row::new(tr!("pad-dead-zone")).control(ScopedSlider {
            range: (0.0, 0.4),
            ..slider(
                scope,
                &[at, "dead-zone"],
                tr!("pad-dead-zone"),
                stick.dead_zone,
                Unit::Percent,
            )
        }))
        .row(
            Row::new(tr!("pad-outer-zone"))
                .detail(tr!("pad-outer-zone-detail"))
                .control(ScopedSlider {
                    range: (0.5, 1.0),
                    ..slider(
                        scope,
                        &[at, "outer"],
                        tr!("pad-outer-zone"),
                        stick.outer,
                        Unit::Percent,
                    )
                }),
        );
    for row in curve_rows(scope, &base, stick.curve, stick.custom, false) {
        section = section.row(row);
    }
    section
        .row(Row::new(tr!("pad-invert-y")).control(switch(
            scope,
            &[at, "invert-y"],
            tr!("pad-invert-y"),
            stick.invert_y,
        )))
        .row(Row::new(tr!("pad-invert-x")).control(switch(
            scope,
            &[at, "invert-x"],
            tr!("pad-invert-x"),
            stick.invert_x,
        )))
}

pub fn signed(value: f32) -> String {
    format!("{value:+.2}").replace('-', "−")
}

fn trigger_names(kind: Kind) -> (&'static str, &'static str) {
    match kind.family() {
        Family::PlayStation => ("L2", "R2"),
        Family::Nintendo => ("ZL", "ZR"),
        Family::Numbered => ("L2", "R2"),
        _ => ("LT", "RT"),
    }
}

pub fn sticks_tab(
    form: Form,
    controller: &Controller,
    profile: &Profile,
    scope: &Scope,
    live: &Live,
) -> Form {
    let kind = controller.kind;
    let form = match kind {
        Kind::Steam2015 => form.section(stick_card(
            scope,
            "left-stick",
            tr!("pad-stick"),
            &profile.left_stick,
            live.left_stick,
        )),
        _ => form
            .section(stick_card(
                scope,
                "left-stick",
                tr!("pad-left-stick"),
                &profile.left_stick,
                live.left_stick,
            ))
            .section(stick_card(
                scope,
                "right-stick",
                tr!("pad-right-stick"),
                &profile.right_stick,
                live.right_stick,
            )),
    };
    let form = match kind.touchpads() == 2 {
        true => form.section(pads_card(scope, profile, controller, live)),
        false => form,
    };
    let (left, right) = trigger_names(kind);
    let title = tr!("pad-triggers-of", left = left, right = right);
    if !kind.analog_triggers() {
        return form.section(
            Section::titled(title.clone()).row(
                Row::value(title, tr!("pad-buttons-value")).detail(tr!("pad-triggers-digital")),
            ),
        );
    }
    let triggers = &profile.triggers;
    let reach = reach(kind, triggers.travel);
    let marks = [Some(triggers.start * reach), Some(triggers.end * reach)];
    let percent = |level: f32| tr!("percent", value = format!("{:.0}", level * 100.0));
    let value = |name: String, shown: String| {
        HStack::new()
            .width(Size::fill())
            .child(secondary(name))
            .child(Spacer::new())
            .child(Text::new(shown))
    };
    let graph = HStack::new()
        .width(Size::fill())
        .padding(SPACE_2)
        .spacing(SPACE_4)
        .child(meter(
            live.left_trigger,
            marks,
            accent(),
            percent(live.left_trigger),
        ))
        .child(meter(
            live.right_trigger,
            marks,
            accent(),
            percent(live.right_trigger),
        ))
        .child(
            VStack::new()
                .width(Size::flex(1.0))
                .cross_align(Alignment::Start)
                .spacing(SPACE_2)
                .child(value(
                    tr!("pad-left-of", name = left),
                    percent(live.left_trigger),
                ))
                .child(value(
                    tr!("pad-right-of", name = right),
                    percent(live.right_trigger),
                ))
                .child(secondary(tr!("pad-trigger-marks-note")).font(CAPTION)),
        );
    let mut section = Section::titled(tr!("pad-triggers-of", left = left, right = right))
        .child(graph)
        .row(Row::new(tr!("pad-starts-at")).control(ScopedSlider {
            range: (0.0, 0.5),
            ..slider(
                scope,
                &["triggers", "start"],
                tr!("pad-starts-at"),
                triggers.start,
                Unit::Percent,
            )
        }))
        .row(Row::new(tr!("pad-full-at")).control(ScopedSlider {
            range: (0.5, 1.0),
            ..slider(
                scope,
                &["triggers", "end"],
                tr!("pad-full-at"),
                triggers.end,
                Unit::Percent,
            )
        }));
    for row in curve_rows(scope, &["triggers"], triggers.curve, triggers.custom, false) {
        section = section.row(row);
    }
    section = section.row(
        Row::new(tr!("pad-triggers-as-buttons"))
            .detail(tr!("pad-triggers-as-buttons-detail"))
            .control(switch(
                scope,
                &["triggers", "as-buttons"],
                tr!("pad-triggers-as-buttons"),
                triggers.as_buttons,
            )),
    );
    section = match kind {
        Kind::DualSense => section.row(
            Row::new(tr!("pad-adaptive"))
                .detail(tr!("pad-adaptive-detail"))
                .control(adaptive(scope, triggers.adaptive)),
        ),
        Kind::Elite => section.row(
            Row::new(tr!("pad-trigger-travel"))
                .detail(tr!("pad-trigger-travel-detail"))
                .control(travel(scope, triggers.travel)),
        ),
        Kind::Steam2015 => section.row(two_stage(scope, triggers.two_stage)),
        _ => section,
    };
    form.section(section)
}

pub fn meter(level: f32, marks: [Option<f32>; 2], color: Rgba, shown: String) -> VStack {
    VStack::new()
        .spacing(SPACE_1)
        .cross_align(Alignment::Center)
        .child(svg_image(
            bar_svg(level, 22.0, 110.0, marks, color),
            30.0,
            110.0,
        ))
        .child(Text::new(shown).font(CAPTION))
}

fn pads_card(scope: &Scope, profile: &Profile, controller: &Controller, live: &Live) -> Section {
    let accent = accent();
    let pad = |name: String, reading: Option<(f32, f32)>| {
        let (x, y) = reading.unwrap_or_default();
        VStack::new()
            .spacing(SPACE_1)
            .cross_align(Alignment::Center)
            .child(secondary(name).font(CAPTION))
            .child(svg_image(
                stick_graph_svg(x, y, profile.pads.dead_zone, reading.is_some(), accent),
                GRAPH,
                GRAPH,
            ))
    };
    let untouched = |reading: Option<(f32, f32)>| reading.is_none_or(|(x, y)| x == 0.0 && y == 0.0);
    let left_name = match untouched(live.left_pad) {
        true => tr!("pad-left-pad-untouched").to_owned(),
        false => tr!("pad-left-pad").to_owned(),
    };
    Section::titled(tr!("pad-touchpads"))
        .footer(tr!("pad-touchpads-note"))
        .child(
            HStack::new()
                .width(Size::fill())
                .padding(SPACE_2)
                .main_align(Alignment::SpaceAround)
                .child(pad(left_name, live.left_pad))
                .child(pad(tr!("pad-right-pad").to_owned(), live.right_pad)),
        )
        .row(Row::new(tr!("pad-sensitivity")).control(slider(
            scope,
            &["pads", "sensitivity"],
            tr!("pad-pad-sensitivity"),
            profile.pads.sensitivity,
            Unit::Percent,
        )))
        .row(Row::new(tr!("pad-centre-dead-zone")).control(ScopedSlider {
            range: (0.0, 0.3),
            ..slider(
                scope,
                &["pads", "dead-zone"],
                tr!("pad-centre-dead-zone"),
                profile.pads.dead_zone,
                Unit::Percent,
            )
        }))
        .row(haptic(scope, profile, controller))
}

pub fn motor_name(kind: Kind, motor: Motor) -> &'static str {
    match (kind, motor) {
        (Kind::DualSense, Motor::Strong) => tr!("pad-motor-haptic-left"),
        (Kind::DualSense, Motor::Weak) => tr!("pad-motor-haptic-right"),
        (Kind::DualSense, Motor::Triggers) => tr!("pad-motor-adaptive"),
        (Kind::SwitchPro | Kind::Switch2Pro, Motor::Strong) => tr!("pad-motor-hd-left"),
        (Kind::SwitchPro | Kind::Switch2Pro, Motor::Weak) => tr!("pad-motor-hd-right"),
        (Kind::Steam2026, Motor::Strong) => tr!("pad-motor-grip-left"),
        (Kind::Steam2026, Motor::Weak) => tr!("pad-motor-grip-right"),
        (_, Motor::Strong) => tr!("pad-motor-strong"),
        (_, Motor::Weak) => tr!("pad-motor-weak"),
        (_, Motor::Triggers) => tr!("pad-motor-triggers"),
    }
}

fn motor_force(motor: Motor, strength: f32) -> Force {
    match motor {
        Motor::Strong => Force::Rumble(strength, 0.0),
        Motor::Weak => Force::Rumble(0.0, strength),
        Motor::Triggers => Force::Rumble(strength, strength),
    }
}

fn wave(samples: usize, shape: impl Fn(f32) -> f32) -> Vec<f32> {
    (0..samples)
        .map(|index| (0.5 + 0.42 * shape(index as f32 / (samples - 1) as f32)).clamp(0.0, 1.0))
        .collect()
}

pub fn rumble_tab(form: Form, controller: &Controller, profile: &Profile, scope: &Scope) -> Form {
    let kind = controller.kind;
    if kind.family() == Family::Steam && !controller.main.vibrates {
        return form.section(Section::new().row(not_available(
            tr!("pad-vibration"),
            tr!("pad-steam-vibration-unavailable"),
        )));
    }
    let rumble = &profile.rumble;
    let motors = kind.motors();
    let strength = rumble.intensity;
    let first = wave(80, |time| {
        (time * 20.0).sin() * if time < 0.5 { 1.0 } else { 0.2 }
    });
    let second = wave(80, |time| {
        (time * 60.0).sin() * if time < 0.5 { 0.2 } else { 1.0 }
    });
    let colors = [accent(), ORANGE];
    let legend = HStack::new()
        .spacing(SPACE_3)
        .children(motors.iter().take(2).zip(colors).map(|(motor, color)| {
            HStack::new()
                .spacing(SPACE_1)
                .cross_align(Alignment::Center)
                .child(
                    rect()
                        .width(Size::px(8.0))
                        .height(Size::px(8.0))
                        .corner_radius(4.0)
                        .background_style(ShapeStyle::Color(color)),
                )
                .child(secondary(motor_name(kind, *motor)).font(CAPTION))
        }));
    let graph = VStack::new()
        .width(Size::fill())
        .padding(SPACE_2)
        .spacing(SPACE_2)
        .child(svg_image(
            traces_svg(&[&first, &second], first.len(), 534.0, 96.0, &colors),
            534.0,
            96.0,
        ))
        .child(legend);
    let mut section = Section::new()
        .row(
            Row::new(tr!("pad-vibration"))
                .detail(tr!("pad-vibration-off-detail"))
                .control(switch(
                    scope,
                    &["rumble", "on"],
                    tr!("pad-vibration"),
                    rumble.on,
                )),
        )
        .row(Row::new(tr!("pad-intensity")).control(ScopedSlider {
            ends: Some((tr!("pad-soft"), tr!("pad-strong"))),
            ..slider(
                scope,
                &["rumble", "intensity"],
                tr!("pad-intensity"),
                rumble.intensity,
                Unit::Percent,
            )
        }))
        .child(graph);
    for motor in motors {
        let name = motor_name(kind, *motor);
        let own_triggers = *motor == Motor::Triggers && kind.family() == Family::Xbox;
        if own_triggers && !TriggerMotors::reachable(&controller.main) {
            section = section.row(not_available(name, tr!("pad-trigger-rumble-unavailable")));
            continue;
        }
        let controller = controller.clone();
        let motor = *motor;
        section = section.row(Row::new(name).control(Button::new(tr!("pad-try")).on_press(
            move |_| match own_triggers {
                true => play_triggers(&controller, strength, TEST),
                false => play(&controller, motor_force(motor, strength), TEST, 1.0),
            },
        )));
    }
    let everything = controller.clone();
    section = section.row(
        Row::new(tr!("pad-try-all"))
            .detail(tr!("pad-try-all-detail"))
            .control(
                Button::new(tr!("pad-try-all"))
                    .style(ButtonStyle::bordered_prominent)
                    .on_press(move |_| {
                        let controller = everything.clone();
                        std::thread::spawn(move || {
                            play(&controller, Force::Rumble(strength, 0.0), TEST, 1.0);
                            std::thread::sleep(TEST);
                            play(&controller, Force::Rumble(0.0, strength), TEST, 1.0);
                        });
                    }),
            ),
    );
    let note = match kind == Kind::Generic {
        true => tr!("pad-rumble-note-generic"),
        false => tr!("pad-rumble-note"),
    };
    form.section(section.footer(note)).section(
        Section::new()
            .row(Row::new(tr!("pad-rumble-on-connect")).control(switch(
                scope,
                &["rumble", "on-connect"],
                tr!("pad-rumble-on-connect"),
                rumble.on_connect,
            )))
            .row(
                Row::new(tr!("pad-rumble-notices"))
                    .detail(tr!("pad-rumble-notices-detail"))
                    .control(switch(
                        scope,
                        &["rumble", "with-notices"],
                        tr!("pad-rumble-notices"),
                        rumble.with_notices,
                    )),
            ),
    )
}

pub fn tile(title: String, value: String, note: String, chosen: bool) -> Element {
    let palette = Palette::current();
    let border = Border::new()
        .width(if chosen { 3.0 } else { 1.0 })
        .alignment(BorderAlignment::Inner)
        .fill(color(if chosen {
            palette.accent
        } else {
            palette.separator
        }));
    rect()
        .width(Size::flex(1.0))
        .padding((SPACE_2, SPACE_3))
        .corner_radius(9.0)
        .background_style(ShapeStyle::Role(Role::ContentBackground))
        .border(border)
        .child(one_line(secondary(title).font(CAPTION)))
        .child(one_line(Text::new(value).font(TITLE_3)))
        .child(one_line(secondary(note).font(CAPTION)))
        .into_element()
}

fn one_line(text: Text) -> Text {
    text.line_limit(1)
        .width(Size::fill())
        .text_overflow(TextOverflow::Ellipsis)
}

pub fn test_tab(form: Form, controller: &Controller, live: &Live) -> Form {
    form.section(
        Section::new()
            .footer(tr!("pad-test-note"))
            .child(TestBoard {
                controller: controller.clone(),
                live: *live,
            }),
    )
}

#[derive(PartialEq)]
struct TestBoard {
    controller: Controller,
    live: Live,
}

impl Component for TestBoard {
    fn render(&self) -> impl IntoElement {
        let controller = &self.controller;
        let kind = controller.kind;
        let live = self.live;
        let timing = use_timing(controller);
        let history = use_state(|| VecDeque::<[f32; 3]>::with_capacity(SAMPLES));
        let mut rest = use_state(|| VecDeque::<(f32, f32)>::with_capacity(SAMPLES));
        let latest = use_reactive(&live);
        let samples = use_hook(|| {
            Timers::get().every(SAMPLE_EVERY, move || {
                let (mut history, live) = (history, latest.peek());
                let mut kept = history.write();
                if kept.len() == SAMPLES {
                    kept.pop_front();
                }
                kept.push_back([live.left_stick.0, live.left_stick.1, live.left_trigger]);
            })
        });
        use_drop(move || samples.invalidate());
        if live.held.count() == 0 && live.left_stick.0.hypot(live.left_stick.1) < 0.25 {
            let mut kept = rest.write();
            if kept.len() == SAMPLES {
                kept.pop_front();
            }
            kept.push_back(live.left_stick);
        }
        let timing = *timing.read();
        let one = kind == Kind::Steam2015;
        let digital = !kind.analog_triggers();
        let (left, right) = trigger_names(kind);
        let pair = |(x, y): (f32, f32)| format!("{} · {}", signed(x), signed(-y));
        let held: Vec<String> = parts(kind, controller)
            .into_iter()
            .filter(|part| live.held.has(*part))
            .map(|part| part_label(kind, part))
            .collect();
        let trigger = |level: f32| match digital {
            true => (if level > 0.5 {
                tr!("pad-pressed")
            } else {
                tr!("pad-released")
            })
            .to_owned(),
            false => tr!("percent", value = format!("{:.0}", level * 100.0)),
        };
        let trigger_note = || {
            (if digital {
                tr!("pad-is-a-button")
            } else {
                tr!("pad-of-travel")
            })
            .to_owned()
        };
        let axes = tr!("pad-horizontal-vertical").to_owned();
        let mut items = vec![
            (
                (if one {
                    tr!("pad-stick")
                } else {
                    tr!("pad-left-stick")
                })
                .to_owned(),
                pair(live.left_stick),
                axes.clone(),
            ),
            match one {
                true => (
                    tr!("pad-right-pad").to_owned(),
                    pair(live.right_pad.unwrap_or_default()),
                    axes.clone(),
                ),
                false => (
                    tr!("pad-right-stick").to_owned(),
                    pair(live.right_stick),
                    axes.clone(),
                ),
            },
            (
                tr!("pad-held-buttons").to_owned(),
                if held.is_empty() {
                    tr!("pad-none-held").to_owned()
                } else {
                    held.join(", ")
                },
                tr!("pad-at-once", count = held.len()),
            ),
            (
                tr!("pad-left-of", name = left),
                trigger(live.left_trigger),
                trigger_note(),
            ),
            (
                tr!("pad-right-of", name = right),
                trigger(live.right_trigger),
                trigger_note(),
            ),
            (
                tr!("pad-reading").to_owned(),
                tr!("pad-times", count = timing.reports_per_second),
                tr!("pad-per-second").to_owned(),
            ),
        ];
        if kind == Kind::Steam2026 {
            let pad = |reading: Option<(f32, f32)>| match reading {
                Some((x, y)) if x != 0.0 || y != 0.0 => pair((x, y)),
                _ => tr!("pad-untouched").to_owned(),
            };
            let grips: Vec<String> = (1..=4)
                .map(Part::Grip)
                .filter(|part| live.held.has(*part))
                .map(|part| part_label(kind, part))
                .collect();
            items.extend([
                (
                    tr!("pad-left-pad").to_owned(),
                    pad(live.left_pad),
                    axes.clone(),
                ),
                (
                    tr!("pad-right-pad").to_owned(),
                    pad(live.right_pad),
                    axes.clone(),
                ),
                (
                    tr!("pad-grips").to_owned(),
                    if grips.is_empty() {
                        tr!("pad-none-held").to_owned()
                    } else {
                        grips.join(", ")
                    },
                    tr!("pad-held").to_owned(),
                ),
            ]);
        }
        let tiles = grid(
            items
                .into_iter()
                .enumerate()
                .map(|(index, (title, value, note))| tile(title, value, note, index == 0))
                .collect(),
            3,
        );
        let kept = history.read();
        let series: [Vec<f32>; 3] = [0, 1, 2].map(|axis| {
            kept.iter()
                .map(|sample| match axis {
                    0 => 0.5 + sample[0] / 2.0,
                    1 => 0.5 - sample[1] / 2.0,
                    _ => sample[2],
                })
                .collect()
        });
        let colors = [accent(), GREEN, RED];
        let stick_name = if one {
            tr!("pad-stick")
        } else {
            tr!("pad-left-stick")
        };
        let legend = HStack::new().spacing(SPACE_3).children(
            [
                tr!("pad-horizontal-of", name = stick_name),
                tr!("pad-vertical-of", name = stick_name),
                tr!("pad-left-of", name = left),
            ]
            .into_iter()
            .zip(colors)
            .map(|(name, color)| {
                HStack::new()
                    .spacing(SPACE_1)
                    .cross_align(Alignment::Center)
                    .child(
                        rect()
                            .width(Size::px(8.0))
                            .height(Size::px(8.0))
                            .corner_radius(4.0)
                            .background_style(ShapeStyle::Color(color)),
                    )
                    .child(secondary(name).font(CAPTION))
            }),
        );
        let chart = VStack::new()
            .width(Size::fill())
            .spacing(SPACE_1)
            .child(svg_image(
                traces_svg(
                    &[&series[0], &series[1], &series[2]],
                    SAMPLES,
                    474.0,
                    120.0,
                    &colors,
                ),
                474.0,
                120.0,
            ))
            .child(
                HStack::new()
                    .width(Size::px(474.0))
                    .child(
                        secondary(tr!("pad-seconds-ago", seconds = HISTORY_SECONDS)).font(CAPTION),
                    )
                    .child(Spacer::new())
                    .child(secondary(tr!("pad-now")).font(CAPTION)),
            )
            .child(legend);
        let accent = accent();
        let stick = |name: String, (x, y): (f32, f32), dead: f32| {
            VStack::new()
                .spacing(SPACE_1)
                .cross_align(Alignment::Center)
                .child(secondary(name).font(CAPTION))
                .child(svg_image(
                    stick_graph_svg(x, y, dead, true, accent),
                    GRAPH,
                    GRAPH,
                ))
        };
        let second = match one {
            true => stick(
                tr!("pad-right-pad").to_owned(),
                live.right_pad.unwrap_or_default(),
                0.06,
            ),
            false => stick(tr!("pad-right-stick").to_owned(), live.right_stick, 0.12),
        };
        let drift = gamepads::monitor::drift(&rest.read().iter().copied().collect::<Vec<_>>());
        let drift = match drift < 0.02 {
            true => tr!("pad-no-drift").to_owned(),
            false => tr!("percent", value = format!("{:.0}", drift * 100.0)),
        };
        let latency = timing.latency.map_or_else(
            || tr!("pad-not-measured").to_owned(),
            |latency| {
                tr!(
                    "pad-milliseconds",
                    value = format!("{:.0}", latency.as_secs_f32() * 1000.0)
                )
            },
        );
        let value_row = |name: &'static str, detail: &'static str, shown: String| {
            HStack::new()
                .width(Size::fill())
                .padding(SPACE_2)
                .cross_align(Alignment::Center)
                .child(
                    VStack::new()
                        .cross_align(Alignment::Start)
                        .child(Text::new(name))
                        .child(secondary(detail).font(CAPTION)),
                )
                .child(Spacer::new())
                .child(secondary(shown))
        };
        let report = self.controller.clone();
        let summary = format!(
            "{} · {} · {}",
            crate::controller_page::display_name(&report),
            latency,
            drift
        );
        VStack::new()
            .width(Size::fill())
            .spacing(SPACE_3)
            .child(tiles)
            .child(chart)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::SpaceAround)
                    .child(stick(stick_name.to_owned(), live.left_stick, 0.08))
                    .child(second),
            )
            .child(value_row(
                tr!("pad-latency"),
                tr!("pad-latency-detail"),
                latency,
            ))
            .child(value_row(tr!("pad-drift"), tr!("pad-drift-detail"), drift))
            .child(
                Button::new(tr!("pad-save-test"))
                    .on_press(move |_| crate::controller_page::save_test(&summary)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_button_glyph_is_the_letter_printed_on_it_in_every_language() {
        for (kind, printed) in [
            (Kind::Xbox360, ["A", "B", "X", "Y"]),
            (Kind::Steam2026, ["A", "B", "X", "Y"]),
            (Kind::SwitchPro, ["B", "A", "Y", "X"]),
        ] {
            let shown =
                [Part::South, Part::East, Part::West, Part::North].map(|part| glyph(kind, part).0);
            assert_eq!(shown, printed);
        }
    }
}
