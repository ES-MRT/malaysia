use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bk::prelude::*;
use config::{GameControllers, HandbrakeKind, PadAction, Positions, Profile, Reverse, Shift};
use gamepads::codes::{ABS_BRAKE, ABS_GAS, ABS_RZ, ABS_Y, ABS_Z};
use gamepads::evdev::{FF_AUTOCENTER, FF_DAMPER, FF_FRICTION, FF_SPRING};
use gamepads::gearbox::{DRIVE, LOW_OR_SPORT, PARK, REVERSE, position};
use gamepads::live::{Held, Live};
use gamepads::{Kind, Part};
use services::gamepads::{Controller, Force, play, stop_forces, use_live};
use services::poll::use_polled;

use crate::controller_drawings::charts::{bar_svg, curve_chart_svg, paddles_svg, traces_svg};
use crate::controller_drawings::labels::{GateChart, SlotChart};
use crate::controller_look::{
    BLUE, GREEN, RED, accent, svg_image, use_light, wheel_drawing, wheel_style,
};
use crate::controller_page::{
    BackToList, Rows, Summary, forget, line, part_label, parts, scope_rows, tabs,
};
use crate::controller_scope::{Scope, ScopedSlider, Unit};
use crate::controller_tabs::{
    ButtonAction, button_action, choice, curve_rows, part_glyph, restore, slider, switch, tile,
};
use crate::controls::{secondary, use_synced};
use crate::game_controllers::{DOMAIN, Opened, connection, key_of, rig_parts, use_settings};
use crate::localize::tr;

const WHEEL_SIZE: f32 = 190.0;
const FORCE_SECONDS: f32 = 10.0;
const FORCE_SAMPLES: usize = 80;
const FORCE_TICK: Duration = Duration::from_millis(125);
const LIMIT: f32 = 0.96;
const FORCE_TEST: Duration = Duration::from_millis(1500);
const TEST_STRENGTH: f32 = 0.5;
const GEARS: [&str; 8] = ["R", "1", "2", "3", "4", "5", "6", "7"];
const AUTOMATIC: [&str; 4] = ["P", "R", "N", "D"];
const LETTERS: [(Positions, [&[&str]; 2]); 3] = [
    (Positions::Prnd, [&AUTOMATIC, &["P", "R", "N", "D", "M"]]),
    (
        Positions::Prndl,
        [&["P", "R", "N", "D", "L"], &["P", "R", "N", "D", "L", "M"]],
    ),
    (
        Positions::Prnds,
        [&["P", "R", "N", "D", "S"], &["P", "R", "N", "D", "S", "M"]],
    ),
];
const ROTATION_READ: Duration = Duration::from_secs(1);
const SEQUENTIAL: [&str; 3] = ["+", "N", "−"];

#[derive(PartialEq)]
pub struct WheelPage {
    pub controllers: Vec<Controller>,
    pub opened: State<Opened>,
}

impl Component for WheelPage {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings();
        let app = self.opened.read().app.clone();
        let parts: Vec<Controller> = rig_parts(&self.controllers).into_iter().cloned().collect();
        let Some(main) = parts
            .iter()
            .find(|part| part.kind == Kind::Wheel)
            .or(parts.first())
            .cloned()
        else {
            return BackToList(DOMAIN).into_element();
        };
        Rig {
            scope: Scope::of(&settings, &main.key, &app),
            profile: settings.effective(&main.key, &app),
            parts,
            main,
            settings,
            opened: self.opened,
        }
        .into_element()
    }
}

#[derive(PartialEq)]
struct Rig {
    parts: Vec<Controller>,
    main: Controller,
    profile: Profile,
    scope: Scope,
    settings: GameControllers,
    opened: State<Opened>,
}

#[derive(Clone, Copy, Default)]
struct Reading {
    live: Live,
    lever: Held,
    shifter: Held,
}

fn reading(parts: &[Controller], lives: &[State<Option<Live>>], gears_on_wheel: bool) -> Reading {
    let mut reading = Reading::default();
    for (part, live) in parts.iter().zip(lives) {
        let Some(live) = *live.read() else { continue };
        match part.kind {
            Kind::Wheel => {
                reading.live.steering = live.steering;
                reading.live.held = live.held;
                reading.live.dpad = live.dpad;
                if pedals_in_base(part) {
                    (
                        reading.live.throttle,
                        reading.live.brake,
                        reading.live.clutch,
                    ) = (live.throttle, live.brake, live.clutch);
                }
            }
            Kind::Pedals => {
                (
                    reading.live.throttle,
                    reading.live.brake,
                    reading.live.clutch,
                ) = (live.throttle, live.brake, live.clutch)
            }
            Kind::Shifter => reading.lever = live.held,
            _ => {}
        }
    }
    reading.shifter = match gears_on_wheel {
        true => reading.live.held,
        false => reading.lever,
    };
    reading
}

fn pedals_in_base(wheel: &Controller) -> bool {
    [ABS_Y, ABS_Z, ABS_RZ, ABS_GAS, ABS_BRAKE]
        .iter()
        .any(|code| wheel.main.axes.contains(code))
}

fn gear_of(held: Held, buttons: [u8; 8]) -> Option<usize> {
    buttons
        .iter()
        .position(|number| *number > 0 && held.has(Part::Number(*number)))
}

fn gear_heard(
    (gear, mut found): (usize, [u8; 8]),
    held: Held,
    gears: usize,
) -> Option<(Option<usize>, [u8; 8])> {
    found[gear] =
        (1..=32u8).find(|number| held.has(Part::Number(*number)) && !found.contains(number))?;
    let next = match gear {
        0 => None,
        last if last == gears => Some(0),
        _ => Some(gear + 1),
    };
    Some((next, found))
}

impl Component for Rig {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(
            &self
                .parts
                .iter()
                .map(|part| part.key.as_str())
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    fn render(&self) -> impl IntoElement {
        let lives: Vec<State<Option<Live>>> = self.parts.iter().map(use_live).collect();
        let tab = use_state(|| 0usize);
        let pulses = use_state(VecDeque::<Pulse>::new);
        let light = use_light();
        let reading = reading(&self.parts, &lives, self.profile.shifter.gears_on_wheel);
        let wheel = &self.profile.wheel;
        let main = self.main.main.clone();
        let read = move || main.rotation();
        let driver = use_polled(ROTATION_READ, read.clone(), read)
            .read()
            .unwrap_or(wheel.rotation);
        let angle = (reading.live.steering - wheel.center) * f32::from(driver) / 2.0;
        let rotation = match wheel.game_chooses {
            true => driver,
            false => wheel.rotation,
        };
        let turned = (angle * 2.0 / f32::from(rotation)).clamp(-1.0, 1.0);
        let summary = Summary {
            drawing: wheel_drawing(angle, WHEEL_SIZE, wheel_style(self.main.main.id), light)
                .into_element(),
            name: tr!("pad-wheel-title").to_owned(),
            line: line(&self.main),
            battery: tr!("pad-powered").to_owned(),
            player: Some(tr!("pad-rig-player").to_owned()),
            controller: self.main.clone(),
        };
        let names = [
            tr!("pad-tab-wheel"),
            tr!("pad-tab-pedals"),
            tr!("pad-tab-shifter"),
            tr!("pad-tab-force"),
            tr!("pad-tab-buttons"),
        ];
        let form = Form::new()
            .section(Section::new().child(summary.view()).rows(scope_rows(
                &self.settings,
                &self.scope,
                self.opened,
            )))
            .section(Section::new().child(tabs(tab, &names)));
        let shown = *tab.read();
        let form = match shown {
            0 => self.wheel_tab(form, angle, turned, reading.live.steering),
            1 => form.section(Section::new().child(PedalsLive {
                live: reading.live,
                profile: self.profile.clone(),
                scope: self.scope.clone(),
            })),
            2 => self.shifter_tab(form, &reading),
            3 => self.force_tab(form, pulses),
            _ => self.buttons_tab(form),
        };
        let form = match shown {
            1 => pedals_tab(form, &self.profile, &self.scope),
            _ => form,
        };
        let held = parts(Kind::Wheel, &self.main)
            .into_iter()
            .find(|part| reading.live.held.has(*part));
        let form = match (shown, held) {
            (4, Some(part)) => form.highlighted(Some(part_label(Kind::Wheel, part).into())),
            _ => form,
        };
        form.section(forget(&self.main, tr!("pad-forget-wheel")))
    }
}

fn state(connected: bool) -> HStack {
    let color = match connected {
        true => ShapeStyle::System(SystemColor::Green),
        false => ShapeStyle::Role(Role::TertiaryLabel),
    };
    HStack::new()
        .spacing(SPACE_1)
        .cross_align(Alignment::Center)
        .child(
            rect()
                .width(Size::px(8.0))
                .height(Size::px(8.0))
                .corner_radius(4.0)
                .background_style(color),
        )
        .child(secondary(if connected {
            tr!("pad-connected")
        } else {
            tr!("pad-not-connected")
        }))
}

fn reading_line(title: String, value: String) -> HStack {
    HStack::new()
        .width(Size::fill())
        .child(secondary(title))
        .child(Spacer::new())
        .child(Text::new(value))
}

impl Rig {
    fn has(&self, kind: Kind) -> Option<&Controller> {
        self.parts.iter().find(|part| part.kind == kind)
    }

    fn piece(&self, kind: Kind, title: &'static str, detail: &'static str) -> Row {
        let present =
            self.has(kind).is_some() || kind == Kind::Pedals && pedals_in_base(&self.main);
        let detail = match (self.has(kind), present) {
            (Some(part), _) => format!("{} · {detail}", connection(part)),
            (None, true) => tr!("pad-in-base").to_owned(),
            (None, false) => tr!("pad-none-connected").to_owned(),
        };
        Row::new(title).detail(detail).control(state(present))
    }

    fn wheel_tab(&self, form: Form, angle: f32, turned: f32, steering: f32) -> Form {
        let (scope, wheel) = (&self.scope, &self.profile.wheel);
        let form = match scope.app.is_empty() {
            true => form,
            false => {
                let mut opened = self.opened;
                let controller = self.main.key.clone();
                form.section(
                    Section::new().row(
                        Row::new(tr!(
                            "pad-app-own",
                            app = crate::apps::named(&scope.app).name
                        ))
                        .detail(tr!("pad-app-own-detail"))
                        .control(
                            Button::new(tr!("pad-back-to-general")).on_press(move |_| {
                                opened.set(Opened {
                                    controller: controller.clone(),
                                    app: String::new(),
                                })
                            }),
                        ),
                    ),
                )
            }
        };
        let pieces = Section::titled(tr!("pad-rig-parts"))
            .row(self.piece(
                Kind::Wheel,
                tr!("pad-rig-wheel"),
                tr!("pad-rig-wheel-detail"),
            ))
            .row(self.piece(
                Kind::Pedals,
                tr!("pad-rig-pedals"),
                tr!("pad-rig-pedals-detail"),
            ))
            .row(self.piece(
                Kind::Shifter,
                tr!("pad-rig-shifter"),
                tr!("pad-rig-shifter-detail"),
            ))
            .row(self.piece(
                Kind::Handbrake,
                tr!("pad-rig-handbrake"),
                tr!("pad-rig-handbrake-detail"),
            ))
            .row(
                Row::new(tr!("pad-join"))
                    .detail(tr!("pad-join-detail"))
                    .control(switch(
                        scope,
                        &["wheel", "joined"],
                        tr!("pad-join"),
                        wheel.joined,
                    )),
            )
            .footer(tr!("pad-rig-parts-note"));
        let share = turned.abs();
        let side = match turned < 0.0 {
            true => tr!("pad-to-left", percent = format!("{:.0}", share * 100.0)),
            false => tr!("pad-to-right", percent = format!("{:.0}", share * 100.0)),
        };
        let graph = HStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_4)
            .child(
                VStack::new()
                    .spacing(SPACE_1)
                    .child(svg_image(
                        curve_chart_svg(wheel.curve.power(wheel.custom), Some(share), accent()),
                        96.0,
                        96.0,
                    ))
                    .child(secondary(tr!("pad-steer-response")).font(CAPTION)),
            )
            .child(
                VStack::new()
                    .width(Size::flex(1.0))
                    .cross_align(Alignment::Start)
                    .spacing(SPACE_2)
                    .child(reading_line(
                        tr!("pad-now").to_owned(),
                        tr!("pad-degrees", value = format!("{angle:.0}")),
                    ))
                    .child(reading_line(tr!("pad-of-rotation").to_owned(), side))
                    .child(secondary(tr!("pad-turn-end-to-end")).font(CAPTION)),
            );
        let center_scope = scope.clone();
        let rotation = ScopedSlider {
            range: (
                f32::from(GameControllers::ROTATIONS.0),
                f32::from(GameControllers::ROTATIONS.1),
            ),
            ends: Some((tr!("pad-rotation-min"), tr!("pad-rotation-max"))),
            ..slider(
                scope,
                &["wheel", "rotation"],
                tr!("pad-rotation"),
                f32::from(wheel.rotation),
                Unit::Degrees,
            )
        };
        let turn = Section::titled(tr!("pad-turn"))
            .child(graph)
            .row(
                Row::new(tr!("pad-rotation"))
                    .detail(tr!("pad-rotation-detail"))
                    .control(rotation),
            )
            .row(
                Row::new(tr!("pad-game-chooses"))
                    .detail(tr!("pad-game-chooses-detail"))
                    .control(switch(
                        scope,
                        &["wheel", "game-chooses"],
                        tr!("pad-game-chooses"),
                        wheel.game_chooses,
                    )),
            )
            .row(
                Row::new(tr!("pad-center"))
                    .detail(tr!("pad-center-detail"))
                    .control(Button::new(tr!("pad-center-now")).on_press(move |_| {
                        let _ = center_scope.store(
                            &["wheel", "center"],
                            f64::from((steering * 100.0).round() / 100.0),
                        );
                    })),
            )
            .row(Row::new(tr!("pad-center-dead-zone")).control(slider(
                scope,
                &["wheel", "dead-zone"],
                tr!("pad-center-dead-zone"),
                wheel.dead_zone,
                Unit::Percent,
            )))
            .rows(curve_rows(
                scope,
                &["wheel"],
                wheel.curve,
                wheel.custom,
                false,
            ))
            .row(
                Row::new(tr!("pad-soft-stop"))
                    .detail(tr!("pad-soft-stop-detail"))
                    .control(switch(
                        scope,
                        &["wheel", "soft-stop"],
                        tr!("pad-soft-stop"),
                        wheel.soft_stop,
                    )),
            )
            .row(Row::new(tr!("pad-invert-steering")).control(switch(
                scope,
                &["wheel", "invert"],
                tr!("pad-invert-steering"),
                wheel.invert,
            )));
        form.section(pieces).section(turn)
    }

    fn shifter_tab(&self, form: Form, reading: &Reading) -> Form {
        let (scope, shifter) = (&self.scope, &self.profile.shifter);
        let accent = accent();
        let gear = gear_of(reading.shifter, shifter.gear_buttons);
        let kinds = [
            (
                Shift::Paddles,
                tr!("pad-shift-paddles"),
                tr!("pad-shift-paddles-detail"),
                svg_image(paddles_svg(accent), 100.0, 150.0).into_element(),
            ),
            (
                Shift::Sequential,
                tr!("pad-shift-sequential"),
                tr!("pad-shift-sequential-detail"),
                SlotChart {
                    letters: &SEQUENTIAL,
                    selected: 1,
                    accent,
                }
                .into_element(),
            ),
            (
                Shift::Pattern,
                tr!("pad-shift-pattern"),
                tr!("pad-shift-pattern-detail"),
                GateChart {
                    gear: gear.map_or("N", |gear| GEARS[gear]),
                    scale: 0.56,
                    accent,
                }
                .into_element(),
            ),
            (
                Shift::Automatic,
                tr!("pad-shift-automatic"),
                tr!("pad-shift-automatic-detail"),
                SlotChart {
                    letters: &AUTOMATIC,
                    selected: 3,
                    accent,
                }
                .into_element(),
            ),
        ];
        let tiles = HStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .children(kinds.into_iter().map(|(shift, title, detail, drawing)| {
                let scope = scope.clone();
                ShiftTile {
                    chosen: shift == shifter.shift,
                    title,
                    detail,
                    drawing,
                }
                .view()
                .on_press(move |_| {
                    let _ = scope.store(&["shifter", "shift"], key_of(shift));
                })
                .into_element()
            }));
        let form = form.section(
            Section::titled(tr!("pad-shift-kind"))
                .child(tiles)
                .footer(tr!("pad-shift-kind-detail")),
        );
        let form = match shifter.shift {
            Shift::Automatic => {
                let letters = LETTERS
                    .iter()
                    .find(|(positions, _)| *positions == shifter.positions)
                    .map_or(&AUTOMATIC[..], |(_, letters)| {
                        letters[usize::from(shifter.manual_mode)]
                    });
                let (selected, position_name) = match position(shifter, gear) {
                    Some(PARK) => (0, tr!("pad-auto-p")),
                    Some(REVERSE) => (1, tr!("pad-auto-r")),
                    None => (2, tr!("pad-auto-n")),
                    Some(DRIVE) => (3, tr!("pad-auto-d")),
                    Some(LOW_OR_SPORT) if shifter.positions == Positions::Prndl => {
                        (4, tr!("pad-auto-l"))
                    }
                    Some(LOW_OR_SPORT) => (4, tr!("pad-auto-s")),
                    Some(_) => (letters.len() - 1, tr!("pad-auto-m")),
                };
                let board = HStack::new()
                    .width(Size::fill())
                    .padding(SPACE_2)
                    .spacing(SPACE_4)
                    .child(SlotChart {
                        letters,
                        selected,
                        accent,
                    })
                    .child(
                        VStack::new()
                            .width(Size::flex(1.0))
                            .cross_align(Alignment::Start)
                            .spacing(SPACE_2)
                            .child(reading_line(
                                tr!("pad-position-now").to_owned(),
                                position_name.to_owned(),
                            ))
                            .child(secondary(tr!("pad-auto-note")).font(CAPTION)),
                    );
                let positions = vec![
                    (Positions::Prnd, tr!("pad-prnd")),
                    (Positions::Prndl, tr!("pad-prndl")),
                    (Positions::Prnds, tr!("pad-prnds")),
                ];
                form.section(
                    Section::titled(tr!("pad-shift-automatic-title"))
                        .child(board)
                        .row(Row::new(tr!("pad-positions")).control(choice(
                            scope,
                            &["shifter", "positions"],
                            tr!("pad-positions"),
                            positions,
                            shifter.positions,
                        )))
                        .row(
                            Row::new(tr!("pad-manual-mode"))
                                .detail(tr!("pad-manual-mode-detail"))
                                .control(switch(
                                    scope,
                                    &["shifter", "manual-mode"],
                                    tr!("pad-manual-mode"),
                                    shifter.manual_mode,
                                )),
                        )
                        .row(Row::new(tr!("pad-brake-leave-park")).control(switch(
                            scope,
                            &["shifter", "brake-to-leave-park"],
                            tr!("pad-brake-leave-park"),
                            shifter.brake_to_leave_park,
                        )))
                        .row(
                            Row::new(tr!("pad-creep"))
                                .detail(tr!("pad-creep-detail"))
                                .control(switch(
                                    scope,
                                    &["shifter", "creep"],
                                    tr!("pad-creep"),
                                    shifter.creep,
                                )),
                        ),
                )
            }
            Shift::Pattern => {
                let clutch = match reading.live.clutch > 0.5 {
                    true => tr!("pad-clutch-down"),
                    false => tr!("pad-clutch-up"),
                };
                let board = HStack::new()
                    .width(Size::fill())
                    .padding(SPACE_2)
                    .spacing(SPACE_4)
                    .child(GateChart {
                        gear: gear.map_or("N", |gear| GEARS[gear]),
                        scale: 1.0,
                        accent,
                    })
                    .child(
                        VStack::new()
                            .width(Size::flex(1.0))
                            .cross_align(Alignment::Start)
                            .spacing(SPACE_2)
                            .child(reading_line(
                                tr!("pad-gear-now").to_owned(),
                                gear_name(gear),
                            ))
                            .child(reading_line(
                                tr!("pad-clutch").to_owned(),
                                clutch.to_owned(),
                            ))
                            .child(secondary(tr!("pad-gears-note")).font(CAPTION))
                            .child(IdentifyGears {
                                scope: scope.clone(),
                                held: match self.has(Kind::Shifter) {
                                    Some(_) => reading.lever,
                                    None => reading.live.held,
                                },
                                gears: shifter.gears,
                                on_wheel: self.has(Kind::Shifter).is_none(),
                            }),
                    );
                let gears = (4..=7)
                    .map(|count: u8| {
                        (
                            count,
                            [
                                tr!("pad-gears-4"),
                                tr!("pad-gears-5"),
                                tr!("pad-gears-6"),
                                tr!("pad-gears-7"),
                            ][usize::from(count - 4)],
                        )
                    })
                    .collect();
                let reverses = vec![
                    (Reverse::OwnPosition, tr!("pad-reverse-own")),
                    (Reverse::PushAndFirst, tr!("pad-reverse-push")),
                ];
                form.section(
                    Section::titled(tr!("pad-shift-pattern-title"))
                        .child(board)
                        .row(Row::new(tr!("pad-gears")).control(choice(
                            scope,
                            &["shifter", "gears"],
                            tr!("pad-gears"),
                            gears,
                            shifter.gears,
                        )))
                        .row(Row::new(tr!("pad-reverse")).control(choice(
                            scope,
                            &["shifter", "reverse"],
                            tr!("pad-reverse"),
                            reverses,
                            shifter.reverse,
                        )))
                        .row(
                            Row::new(tr!("pad-clutch-required"))
                                .detail(tr!("pad-clutch-required-detail"))
                                .control(switch(
                                    scope,
                                    &["shifter", "clutch-required"],
                                    tr!("pad-clutch-required"),
                                    shifter.clutch_required,
                                )),
                        )
                        .row(Row::new(tr!("pad-neutral-release")).control(switch(
                            scope,
                            &["shifter", "neutral-on-release"],
                            tr!("pad-neutral-release"),
                            shifter.neutral_on_release,
                        )))
                        .row(Row::new(tr!("pad-paddles-too")).control(switch(
                            scope,
                            &["shifter", "paddles-too"],
                            tr!("pad-paddles-too"),
                            shifter.paddles_too,
                        ))),
                )
            }
            Shift::Sequential => {
                let held = reading.live.held;
                let lever = gear.filter(|gear| *gear > 0).map(|gear| gear % 2 == 1);
                let selected = match lever {
                    Some(forward) if forward => 0,
                    Some(_) => 2,
                    None if held.has(Part::Paddle(2)) => 0,
                    None if held.has(Part::Paddle(1)) => 2,
                    None => 1,
                };
                form.section(
                    Section::titled(tr!("pad-shift-sequential")).child(
                        HStack::new()
                            .padding(SPACE_2)
                            .spacing(SPACE_4)
                            .child(SlotChart {
                                letters: &SEQUENTIAL,
                                selected,
                                accent,
                            })
                            .child(secondary(tr!("pad-sequential-note")).font(CAPTION)),
                    ),
                )
            }
            Shift::Paddles => form.section(Section::new().footer(tr!("pad-paddles-note"))),
        };
        let handbrake_detail = match self.has(Kind::Handbrake) {
            Some(part) => connection(part).to_owned(),
            None => tr!("pad-handbrake-none").to_owned(),
        };
        let kinds = vec![
            (HandbrakeKind::Button, tr!("pad-handbrake-button")),
            (HandbrakeKind::Axis, tr!("pad-handbrake-axis")),
        ];
        let handbrake = Section::titled(tr!("pad-rig-handbrake")).row(
            Row::new(tr!("pad-handbrake-in-game"))
                .detail(handbrake_detail)
                .control(HandbrakeButton {
                    scope: scope.clone(),
                    count: gamepads::live::numbered(&self.main.main).len(),
                    current: shifter.handbrake_button,
                }),
        );
        form.section(match self.has(Kind::Handbrake) {
            Some(_) => handbrake.row(Row::new(tr!("pad-handbrake-kind")).control(choice(
                scope,
                &["shifter", "handbrake-kind"],
                tr!("pad-handbrake-kind"),
                kinds,
                shifter.handbrake_kind,
            ))),
            None => handbrake,
        })
    }

    fn force_tab(&self, form: Form, pulses: State<VecDeque<Pulse>>) -> Form {
        let (scope, force) = (&self.scope, &self.profile.force);
        let strength = |label: &'static str, at: &'static str, detail: &'static str, value: f32| {
            Row::new(label).detail(detail).control(slider(
                scope,
                &["force", at],
                label,
                value,
                Unit::Percent,
            ))
        };
        let offered = &self.main.main.forces;
        let centers = offered.contains(&FF_SPRING) || offered.contains(&FF_AUTOCENTER);
        let damps = offered.contains(&FF_DAMPER);
        let rubs = offered.contains(&FF_FRICTION);
        let own = [
            centers.then(|| {
                strength(
                    tr!("pad-force-centering"),
                    "centering",
                    tr!("pad-force-centering-detail"),
                    force.centering,
                )
            }),
            damps.then(|| {
                strength(
                    tr!("pad-force-damping"),
                    "damping",
                    tr!("pad-force-damping-detail"),
                    force.damping,
                )
            }),
            rubs.then(|| {
                strength(
                    tr!("pad-force-friction"),
                    "friction",
                    tr!("pad-force-friction-detail"),
                    force.friction,
                )
            }),
        ];
        let forces = Section::titled(tr!("pad-forces"))
            .row(strength(
                tr!("pad-force-total"),
                "total",
                tr!("pad-force-total-detail"),
                force.total,
            ))
            .rows(own.into_iter().flatten().collect())
            .row(strength(
                tr!("pad-force-minimum"),
                "minimum",
                tr!("pad-force-minimum-detail"),
                force.minimum,
            ))
            .row(strength(
                tr!("pad-force-road"),
                "road",
                tr!("pad-force-road-detail"),
                force.road,
            ))
            .row(
                Row::new(tr!("pad-force-invert"))
                    .detail(tr!("pad-force-invert-detail"))
                    .control(switch(
                        scope,
                        &["force", "invert"],
                        tr!("pad-force-invert"),
                        force.invert,
                    )),
            );
        let forces = match centers && damps && rubs {
            true => forces,
            false => forces.footer(tr!("pad-force-not-offered")),
        };
        form.section(
            Section::new()
                .row(
                    Row::new(tr!("pad-force-feedback"))
                        .detail(tr!("pad-force-feedback-detail"))
                        .control(switch(
                            scope,
                            &["force", "on"],
                            tr!("pad-force-feedback"),
                            force.on,
                        )),
                )
                .child(ForceBoard { pulses }),
        )
        .section(forces)
        .section(force_tests(&self.main, force.total, force.invert, pulses))
    }

    fn buttons_tab(&self, form: Form) -> Form {
        let (scope, profile) = (&self.scope, &self.profile);
        let own = vec![
            (PadAction::ShiftDown, tr!("pad-shift-down")),
            (PadAction::ShiftUp, tr!("pad-shift-up")),
            (PadAction::Handbrake, tr!("pad-rig-handbrake")),
        ];
        let rows = parts(Kind::Wheel, &self.main).into_iter().map(|part| {
            let fallback = match part {
                Part::Paddle(1) => PadAction::ShiftDown,
                Part::Paddle(_) => PadAction::ShiftUp,
                Part::Number(number) if u16::from(number) == profile.shifter.handbrake_button => {
                    PadAction::Handbrake
                }
                _ => PadAction::Default,
            };
            let action = button_action(scope, Kind::Wheel, &self.main, part, profile);
            Row::new(part_label(Kind::Wheel, part))
                .icon(part_glyph(Kind::Wheel, part))
                .control(ButtonAction {
                    current: profile
                        .buttons
                        .get(&part.key())
                        .copied()
                        .unwrap_or(fallback),
                    own: own.clone(),
                    ..action
                })
        });
        let restore_scope = scope.clone();
        form.section(
            Section::new()
                .footer(tr!("pad-wheel-buttons-note"))
                .rows(rows.collect()),
        )
        .section(
            Section::new().child(Button::new(tr!("pad-restore-buttons")).on_press(move |_| {
                let _ = restore(&restore_scope, "buttons");
            })),
        )
    }
}

fn gear_name(gear: Option<usize>) -> String {
    match gear {
        Some(0) => tr!("pad-gear-reverse").to_owned(),
        Some(gear) => tr!("pad-gear", number = gear),
        None => tr!("pad-gear-neutral").to_owned(),
    }
}

struct ShiftTile {
    chosen: bool,
    title: &'static str,
    detail: &'static str,
    drawing: Element,
}

impl ShiftTile {
    fn view(self) -> Rect {
        let palette = Palette::current();
        let border = Border::new()
            .width(if self.chosen { 3.0 } else { 1.0 })
            .alignment(BorderAlignment::Inner)
            .fill(color(if self.chosen {
                palette.accent
            } else {
                palette.separator
            }));
        rect()
            .width(Size::flex(1.0))
            .height(Size::px(206.0))
            .padding(SPACE_2)
            .corner_radius(9.0)
            .background_style(ShapeStyle::Role(Role::ContentBackground))
            .border(border)
            .cross_align(Alignment::Center)
            .child(rect().height(Size::px(150.0)).center().child(self.drawing))
            .child(Text::new(self.title).font(HEADLINE))
            .child(secondary(self.detail).font(CAPTION))
    }
}

#[derive(PartialEq)]
struct IdentifyGears {
    scope: Scope,
    held: Held,
    gears: u8,
    on_wheel: bool,
}

impl Component for IdentifyGears {
    fn render(&self) -> impl IntoElement {
        let mut asking = use_state(|| None::<(usize, [u8; 8])>);
        let (on_wheel, gears) = (self.on_wheel, usize::from(self.gears).clamp(1, 7));
        let scope = self.scope.clone();
        use_side_effect_with_deps(&self.held, move |held| {
            let asked = *asking.read();
            let Some((next, found)) = asked.and_then(|asked| gear_heard(asked, *held, gears))
            else {
                return;
            };
            if next.is_none() {
                let stored: Vec<i64> = found.map(i64::from).to_vec();
                let _ = scope
                    .store(&["shifter", "gear-buttons"], stored)
                    .and_then(|()| scope.store(&["shifter", "gears-on-wheel"], on_wheel));
            }
            asking.set(next.map(|gear| (gear, found)));
        });
        match *asking.read() {
            Some((gear, _)) => VStack::new()
                .cross_align(Alignment::Start)
                .spacing(SPACE_1)
                .child(Text::new(tr!("pad-put-gear", gear = GEARS[gear])))
                .child(Button::new(tr!("pad-cancel")).on_press(move |_| asking.set(None)))
                .into_element(),
            None => Button::new(tr!("pad-identify-gears"))
                .on_press(move |_| asking.set(Some((1, [0; 8]))))
                .into_element(),
        }
    }
}

#[derive(PartialEq)]
struct HandbrakeButton {
    scope: Scope,
    count: usize,
    current: u16,
}

impl Component for HandbrakeButton {
    fn render(&self) -> impl IntoElement {
        let scope = self.scope.clone();
        let index = usize::from(self.current.saturating_sub(1)).min(self.count.saturating_sub(1));
        let chosen = use_synced(index, move |index: usize| {
            scope.store(&["shifter", "handbrake-button"], index as i64 + 1)
        });
        (1..=self.count.max(1)).fold(
            PopUpButton::new(tr!("pad-rig-handbrake"), chosen),
            |popup, number| popup.item(tr!("pad-numbered", number = number)),
        )
    }
}

#[derive(PartialEq)]
struct PedalsLive {
    live: Live,
    profile: Profile,
    scope: Scope,
}

impl Component for PedalsLive {
    fn render(&self) -> impl IntoElement {
        let mut seen = use_state(|| None::<[(f32, f32); 3]>);
        let levels = [self.live.clutch, self.live.brake, self.live.throttle];
        use_side_effect_with_deps(&levels, move |levels| {
            let Some(mut ranges) = *seen.read() else {
                return;
            };
            let mut grew = false;
            for (range, level) in ranges.iter_mut().zip(levels) {
                if *level < range.0 || *level > range.1 {
                    *range = (range.0.min(*level), range.1.max(*level));
                    grew = true;
                }
            }
            if grew {
                seen.set(Some(ranges));
            }
        });
        let pedals = &self.profile.pedals;
        let marks = [pedals.clutch, pedals.brake, pedals.throttle]
            .map(|pedal| [Some(pedal.start), Some(pedal.end)]);
        let names = [tr!("pad-clutch"), tr!("pad-brake"), tr!("pad-throttle")];
        let bars = [BLUE, RED, GREEN]
            .into_iter()
            .zip(levels)
            .zip(marks)
            .zip(names)
            .map(|(((color, level), marks), name)| {
                VStack::new()
                    .width(Size::px(110.0))
                    .spacing(SPACE_1)
                    .cross_align(Alignment::Center)
                    .child(svg_image(
                        bar_svg(level, 44.0, 124.0, marks, color),
                        52.0,
                        124.0,
                    ))
                    .child(Text::new(name).font(CAPTION).bold(true))
                    .child(Text::new(format!("{:.0} %", level * 100.0)))
                    .into_element()
            });
        let scope = self.scope.clone();
        let calibrating = seen.read().is_some();
        let action = match calibrating {
            false => {
                Button::new(tr!("pad-calibrate")).on_press(move |_| seen.set(Some([(1.0, 0.0); 3])))
            }
            true => Button::new(tr!("pad-calibrate-done")).on_press(move |_| {
                if let Some(ranges) = *seen.peek() {
                    for (at, (low, high)) in ["clutch", "brake", "throttle"].into_iter().zip(ranges)
                    {
                        if high > low {
                            let _ = scope.store(
                                &["pedals", at, "start"],
                                f64::from(((low + 0.02).min(1.0) * 100.0).round() / 100.0),
                            );
                            let _ = scope.store(
                                &["pedals", at, "end"],
                                f64::from(((high - 0.02).max(0.0) * 100.0).round() / 100.0),
                            );
                        }
                    }
                }
                seen.set(None);
            }),
        };
        let note = match calibrating {
            true => tr!("pad-calibrating-note"),
            false => tr!("pad-pedals-note"),
        };
        HStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .children(bars)
            .child(
                VStack::new()
                    .width(Size::flex(1.0))
                    .cross_align(Alignment::Start)
                    .spacing(SPACE_3)
                    .child(secondary(note).font(CAPTION))
                    .child(action),
            )
    }
}

fn pedal_section(
    scope: &Scope,
    at: &'static str,
    title: &'static str,
    pedal: config::Pedal,
    extra: Vec<Row>,
) -> Section {
    Section::titled(title)
        .row(Row::new(tr!("pad-pedal-start")).control(slider(
            scope,
            &["pedals", at, "start"],
            tr!("pad-pedal-start"),
            pedal.start,
            Unit::Percent,
        )))
        .row(Row::new(tr!("pad-pedal-end")).control(slider(
            scope,
            &["pedals", at, "end"],
            tr!("pad-pedal-end"),
            pedal.end,
            Unit::Percent,
        )))
        .rows(curve_rows(
            scope,
            &["pedals", at],
            pedal.curve,
            pedal.custom,
            true,
        ))
        .rows(extra)
        .row(Row::new(tr!("pad-invert")).control(switch(
            scope,
            &["pedals", at, "invert"],
            tr!("pad-invert"),
            pedal.invert,
        )))
}

fn pedals_tab(form: Form, profile: &Profile, scope: &Scope) -> Form {
    let pedals = &profile.pedals;
    let brake_force = Row::new(tr!("pad-brake-force"))
        .detail(tr!("pad-brake-force-detail"))
        .control(ScopedSlider {
            range: (0.1, 1.0),
            ..slider(
                scope,
                &["pedals", "brake-force"],
                tr!("pad-brake-force"),
                pedals.brake_force,
                Unit::Percent,
            )
        });
    let bite = Row::new(tr!("pad-bite-point"))
        .detail(tr!("pad-bite-point-detail"))
        .control(slider(
            scope,
            &["pedals", "bite-point"],
            tr!("pad-bite-point"),
            pedals.bite_point,
            Unit::Percent,
        ));
    form.section(pedal_section(
        scope,
        "throttle",
        tr!("pad-throttle"),
        pedals.throttle,
        Vec::new(),
    ))
    .section(pedal_section(
        scope,
        "brake",
        tr!("pad-brake"),
        pedals.brake,
        vec![brake_force],
    ))
    .section(pedal_section(
        scope,
        "clutch",
        tr!("pad-clutch"),
        pedals.clutch,
        vec![bite],
    ))
    .section(
        Section::titled(tr!("pad-options"))
            .row(
                Row::new(tr!("pad-combined"))
                    .detail(tr!("pad-combined-detail"))
                    .control(switch(
                        scope,
                        &["pedals", "combined"],
                        tr!("pad-combined"),
                        pedals.combined,
                    )),
            )
            .row(
                Row::new(tr!("pad-auto-clutch"))
                    .detail(tr!("pad-auto-clutch-detail"))
                    .control(switch(
                        scope,
                        &["pedals", "automatic-clutch"],
                        tr!("pad-auto-clutch"),
                        pedals.automatic_clutch,
                    )),
            ),
    )
}

#[derive(Clone, Copy, PartialEq)]
struct Pulse {
    started: Instant,
    length: Duration,
    level: f32,
}

fn sent_at(pulses: &VecDeque<Pulse>, moment: Instant) -> f32 {
    pulses
        .iter()
        .filter(|pulse| moment >= pulse.started && moment < pulse.started + pulse.length)
        .map(|pulse| pulse.level)
        .sum()
}

#[derive(PartialEq)]
struct ForceBoard {
    pulses: State<VecDeque<Pulse>>,
}

impl Component for ForceBoard {
    fn render(&self) -> impl IntoElement {
        let now = *use_polled(FORCE_TICK, Instant::now, Instant::now).read();
        let kept = self.pulses.read();
        let step = FORCE_SECONDS / (FORCE_SAMPLES - 1) as f32;
        let sent: Vec<f32> = (0..FORCE_SAMPLES)
            .map(|index| {
                let ago = FORCE_SECONDS - step * index as f32;
                let level = now
                    .checked_sub(Duration::from_secs_f32(ago))
                    .map_or(0.0, |moment| sent_at(&kept, moment));
                (0.5 + level.clamp(-1.0, 1.0) / 2.0).clamp(0.0, 1.0)
            })
            .collect();
        let recent =
            |pulse: &&Pulse| now.duration_since(pulse.started).as_secs_f32() < FORCE_SECONDS;
        let current = sent_at(&kept, now);
        let peak = kept
            .iter()
            .filter(recent)
            .map(|pulse| pulse.level.abs())
            .fold(0.0, f32::max);
        let clipped = kept
            .iter()
            .filter(recent)
            .filter(|pulse| pulse.level.abs() > 1.0)
            .count();
        let direction = match current < 0.0 {
            true => tr!("pad-force-to-left"),
            false => tr!("pad-force-to-right"),
        };
        let legend = HStack::new().spacing(SPACE_3).children(
            [(BLUE, tr!("pad-force-sent")), (RED, tr!("pad-force-limit"))]
                .into_iter()
                .map(|(color, name)| {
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
                        .into_element()
                }),
        );
        let tiles = HStack::new()
            .width(Size::fill())
            .spacing(SPACE_2)
            .child(tile(
                tr!("pad-force-now").to_owned(),
                format!("{:.0} %", current.abs() * 100.0),
                direction.to_owned(),
                false,
            ))
            .child(tile(
                tr!("pad-force-peak").to_owned(),
                format!("{:.0} %", peak * 100.0),
                tr!("pad-of-limit").to_owned(),
                false,
            ))
            .child(tile(
                tr!("pad-force-clipped").to_owned(),
                match clipped {
                    0 => tr!("pad-none-clipped").to_owned(),
                    count => count.to_string(),
                },
                tr!("pad-in-ten-seconds").to_owned(),
                false,
            ));
        VStack::new()
            .width(Size::fill())
            .padding(SPACE_2)
            .spacing(SPACE_2)
            .child(
                HStack::new()
                    .width(Size::fill())
                    .spacing(SPACE_2)
                    .child(svg_image(
                        traces_svg(
                            &[&sent, &[LIMIT; FORCE_SAMPLES]],
                            FORCE_SAMPLES,
                            396.0,
                            110.0,
                            &[BLUE, RED],
                        ),
                        396.0,
                        110.0,
                    ))
                    .child(
                        VStack::new()
                            .width(Size::fill())
                            .height(Size::px(110.0))
                            .child(secondary(tr!("pad-right")).font(CAPTION))
                            .child(Spacer::new())
                            .child(secondary("0").font(CAPTION))
                            .child(Spacer::new())
                            .child(secondary(tr!("pad-left")).font(CAPTION)),
                    ),
            )
            .child(
                HStack::new()
                    .width(Size::fill())
                    .child(secondary(tr!("pad-ten-seconds-ago")).font(CAPTION))
                    .child(Spacer::new())
                    .child(secondary(tr!("pad-now")).font(CAPTION)),
            )
            .child(legend)
            .child(tiles)
    }
}

fn force_tests(
    wheel: &Controller,
    gain: f32,
    invert: bool,
    mut pulses: State<VecDeque<Pulse>>,
) -> Section {
    let sign = if invert { -1.0 } else { 1.0 };
    let button = |label: &'static str, force: Force, level: f32| {
        let wheel = wheel.clone();
        Button::new(label).on_press(move |_| {
            play(&wheel, force, FORCE_TEST, gain);
            let mut kept = pulses.write();
            kept.retain(|pulse| pulse.started.elapsed().as_secs_f32() < FORCE_SECONDS);
            kept.push_back(Pulse {
                started: Instant::now(),
                length: FORCE_TEST,
                level: level * gain,
            });
        })
    };
    let stopping = wheel.clone();
    Section::titled(tr!("pad-force-try"))
        .row(
            Row::new(tr!("pad-turn-alone")).control(
                HStack::new()
                    .spacing(SPACE_2)
                    .child(button(
                        tr!("pad-to-the-left"),
                        Force::Constant(-TEST_STRENGTH * sign),
                        -TEST_STRENGTH,
                    ))
                    .child(button(
                        tr!("pad-to-the-right"),
                        Force::Constant(TEST_STRENGTH * sign),
                        TEST_STRENGTH,
                    )),
            ),
        )
        .row(
            Row::new(tr!("pad-force-centering"))
                .detail(tr!("pad-centering-try-detail"))
                .control(button(
                    tr!("pad-try"),
                    Force::Spring(TEST_STRENGTH),
                    TEST_STRENGTH,
                )),
        )
        .row(
            Row::new(tr!("pad-vibration"))
                .detail(tr!("pad-bumps-detail"))
                .control(button(
                    tr!("pad-try"),
                    Force::Bumps(TEST_STRENGTH),
                    TEST_STRENGTH,
                )),
        )
        .row(
            Row::new(tr!("pad-stop-forces")).control(
                Button::new(tr!("pad-stop"))
                    .style(ButtonStyle::bordered_prominent)
                    .on_press(move |_| {
                        let _ = stop_forces(&stopping);
                        pulses.write().clear();
                    }),
            ),
        )
        .footer(tr!("pad-force-try-note"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gear_is_the_one_whose_button_is_held_and_reverse_comes_first() {
        let mut held = Held::default();
        held.set(Part::Number(3));
        assert_eq!(gear_of(held, [7, 1, 2, 3, 4, 5, 6, 0]), Some(3));
        let mut held = Held::default();
        held.set(Part::Number(7));
        assert_eq!(gear_of(held, [7, 1, 2, 3, 4, 5, 6, 0]), Some(0));
        assert_eq!(gear_of(Held::default(), [7, 1, 2, 3, 4, 5, 6, 0]), None);
    }

    #[test]
    fn the_gears_are_learnt_from_first_to_the_last_the_lever_has_and_then_reverse() {
        let mut asked = (1, [0; 8]);
        for number in [11, 12, 13, 14, 15] {
            let mut held = Held::default();
            held.set(Part::Number(number));
            let (next, found) = gear_heard(asked, held, 5).unwrap();
            asked = (next.unwrap(), found);
            assert_eq!(gear_heard(asked, held, 5), None);
        }
        let mut held = Held::default();
        held.set(Part::Number(11));
        held.set(Part::Number(20));
        assert_eq!(
            gear_heard(asked, held, 5),
            Some((None, [20, 11, 12, 13, 14, 15, 0, 0]))
        );
    }
}
