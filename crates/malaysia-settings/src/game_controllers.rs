use bk::patterns::settings::Pane;
use bk::prelude::*;
use cursetools::gamepads::{Button as Key, Gamepad, Input, use_battery, use_input};
use torin::prelude::Position;

use crate::controls::{GRAY, embedded, pane_form};
use crate::localize::tr;

const DRAWING: &[u8] = include_bytes!("symbols/gamepad.svg");
const DRAWING_WIDTH: f32 = 240.0;
const DRAWING_HEIGHT: f32 = 164.0;
const STICK_RADIUS: f32 = 17.0;
const DOT_RADIUS: f32 = 5.0;

type Spot = (f32, f32, f32, f32);

const LEFT_TRIGGER: Spot = (44.0, 2.0, 44.0, 10.0);
const RIGHT_TRIGGER: Spot = (152.0, 2.0, 44.0, 10.0);
const LEFT_STICK: Spot = (75.0, 85.0, 34.0, 34.0);
const RIGHT_STICK: Spot = (131.0, 85.0, 34.0, 34.0);
const BUTTONS: [(Key, Spot); 15] = [
    (Key::South, (169.0, 73.0, 14.0, 14.0)),
    (Key::East, (183.0, 59.0, 14.0, 14.0)),
    (Key::North, (169.0, 45.0, 14.0, 14.0)),
    (Key::West, (155.0, 59.0, 14.0, 14.0)),
    (Key::LeftShoulder, (40.0, 18.0, 52.0, 8.0)),
    (Key::RightShoulder, (148.0, 18.0, 52.0, 8.0)),
    (Key::Select, (98.0, 53.0, 12.0, 6.0)),
    (Key::Start, (130.0, 53.0, 12.0, 6.0)),
    (Key::Mode, (114.0, 68.0, 12.0, 12.0)),
    (Key::LeftStick, LEFT_STICK),
    (Key::RightStick, RIGHT_STICK),
    (Key::Up, (59.0, 48.0, 10.0, 13.0)),
    (Key::Down, (59.0, 71.0, 10.0, 13.0)),
    (Key::Left, (46.0, 61.0, 13.0, 10.0)),
    (Key::Right, (69.0, 61.0, 13.0, 10.0)),
];

pub fn pane(gamepads: Vec<Gamepad>) -> Pane {
    Pane::new(
        "game-controllers",
        tr!("game-controllers"),
        Symbol::Named("gamecontroller"),
        GRAY,
        pane_form(Controllers { gamepads }),
    )
}

#[derive(PartialEq)]
struct Controllers {
    gamepads: Vec<Gamepad>,
}

impl Component for Controllers {
    fn render(&self) -> impl IntoElement {
        VStack::new()
            .width(Size::fill())
            .spacing(FormStyle::tengen().section_spacing)
            .children(self.gamepads.iter().cloned().map(Controller))
    }
}

#[derive(PartialEq)]
struct Controller(Gamepad);

impl Component for Controller {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.0)
    }

    fn render(&self) -> impl IntoElement {
        let battery = use_battery(&self.0);
        let input = use_input(&self.0);
        let readable = use_memo(move || input.read().is_some());
        let mut section = Section::titled(self.0.name.clone()).illustration(LiveDrawing { input });
        if let Some(battery) = *battery.read() {
            let level = Row::value(tr!("battery"), format!("{} %", battery.percentage));
            section = section.row(match battery.charging {
                true => level.detail(tr!("controller-charging")),
                false => level,
            });
        }
        if !*readable.read() {
            section = section.row(Row::new(tr!("controller-unreadable")));
        }
        embedded(Form::new().section(section))
    }
}

#[derive(PartialEq)]
struct LiveDrawing {
    input: State<Option<Input>>,
}

impl Component for LiveDrawing {
    fn render(&self) -> impl IntoElement {
        let input = self.input.read().unwrap_or_default();
        let drawing = rect()
            .width(Size::px(DRAWING_WIDTH))
            .height(Size::px(DRAWING_HEIGHT))
            .a11y_role(AccessibilityRole::Image)
            .a11y_alt(tr!("controller-drawing"))
            .child(
                rect().position(Position::new_absolute()).child(
                    Image::data(DRAWING)
                        .rendering_mode(TemplateRenderingMode::Template)
                        .size(DRAWING_WIDTH),
                ),
            )
            .children(
                BUTTONS
                    .into_iter()
                    .filter(|(key, _)| input.held(*key))
                    .map(|(_, spot)| filled(spot, ShapeStyle::Accent)),
            )
            .child(level(LEFT_TRIGGER, input.left_trigger))
            .child(level(RIGHT_TRIGGER, input.right_trigger))
            .child(dot(LEFT_STICK, input.left_stick))
            .child(dot(RIGHT_STICK, input.right_stick));
        rect()
            .width(Size::fill())
            .padding(SPACE_4)
            .center()
            .child(drawing)
    }
}

fn filled((left, top, width, height): Spot, style: ShapeStyle) -> Element {
    rect()
        .position(Position::new_absolute().left(left).top(top))
        .width(Size::px(width))
        .height(Size::px(height))
        .corner_radius(width.min(height) / 2.0)
        .background_style(style)
        .into_element()
}

fn level((left, top, width, height): Spot, level: f32) -> Element {
    filled((left, top, width * level, height), ShapeStyle::Accent)
}

fn dot((left, top, ..): Spot, (x, y): (f32, f32)) -> Element {
    let reach = (STICK_RADIUS - DOT_RADIUS) / x.hypot(y).max(1.0);
    let corner = STICK_RADIUS - DOT_RADIUS;
    let side = 2.0 * DOT_RADIUS;
    filled(
        (
            left + corner + x * reach,
            top + corner + y * reach,
            side,
            side,
        ),
        ShapeStyle::Role(Role::Label),
    )
}
