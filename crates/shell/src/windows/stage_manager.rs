use std::f32::consts::PI;
use std::time::{Duration, Instant};

use bk::WindowGlass;
use bk::animation::{Spring, use_reduced_motion};
use bk::app::{Shortcut, use_animation_timeline};
use bk::canvas::Canvas;
use bk::platform::RunError;
use bk::prelude::*;
use bk::style::text;
use bk::theme::resolved;
use bk::titlebar::use_window_drag;
use config::StageManager;
use ctdesign::{BODY, HAIRLINE, LARGE_TITLE, Rgba, smoothstep};
use design::pointers::{self, ARROW};
use design::{
    STAGE_WELCOME_ACTS, STAGE_WELCOME_APPS, STAGE_WELCOME_BUTTON_GAP, STAGE_WELCOME_BUTTONS_GAP,
    STAGE_WELCOME_CLOUD_INKS, STAGE_WELCOME_CLOUDS, STAGE_WELCOME_DESKTOP, STAGE_WELCOME_DISTANCE,
    STAGE_WELCOME_DRAWING, STAGE_WELCOME_DRAWING_GAP, STAGE_WELCOME_DRAWING_RADIUS,
    STAGE_WELCOME_FILES, STAGE_WELCOME_GLIDE_SECONDS, STAGE_WELCOME_HOMEWARD_SECONDS,
    STAGE_WELCOME_ICON, STAGE_WELCOME_ICON_INKS, STAGE_WELCOME_INKS, STAGE_WELCOME_PADDING,
    STAGE_WELCOME_PAPER, STAGE_WELCOME_POINTER_HOME, STAGE_WELCOME_PRESS,
    STAGE_WELCOME_PRESS_SECONDS, STAGE_WELCOME_RADIUS, STAGE_WELCOME_RIM_INK,
    STAGE_WELCOME_SETTINGS, STAGE_WELCOME_SHADOW, STAGE_WELCOME_STAGE, STAGE_WELCOME_STRIP,
    STAGE_WELCOME_STRIP_SCALE, STAGE_WELCOME_STRIP_STEP, STAGE_WELCOME_STRIP_TURN,
    STAGE_WELCOME_SWAP_SECONDS, STAGE_WELCOME_TERMINAL, STAGE_WELCOME_TEXT_GAP,
    STAGE_WELCOME_TEXT_WIDTH, STAGE_WELCOME_WIDTH, STAGE_WELCOME_WINDOW,
};
use freya_engine::prelude::{
    BlurStyle, Canvas as SkCanvas, ClipOp, Colors, Gradient, Interpolation, M44, MaskFilter, Paint,
    RRect, SkPath, SkRect, TileMode, V3, shaders,
};
use torin::prelude::Gaps;

use crate::localize::tr;
use crate::shared::look::panel;
use crate::shared::player::turntable::{filled, line, tint};

const APP_ID: &str = "org.malaysia.StageManager";
const WINDOWS: [&[[f32; 6]]; 4] = [
    &STAGE_WELCOME_FILES,
    &STAGE_WELCOME_TERMINAL,
    &STAGE_WELCOME_SETTINGS,
    &STAGE_WELCOME_APPS,
];
const FILES: usize = 0;
const TERMINAL: usize = 1;
const SETTINGS: usize = 2;
const APPS: usize = 3;
const SWAP: Spring = Spring::new(STAGE_WELCOME_SWAP_SECONDS, 0.0);

pub fn run() -> Result<(), RunError> {
    if let Ok(bk::app::Launch::Forwarded) = bk::app::launch(APP_ID) {
        return Ok(());
    }
    panel::open(APP_ID, tr!("cc-stage-manager").to_owned(), welcome)
}

fn turn_on() {
    if let Err(error) = StageManager::store_enabled(true) {
        eprintln!("Stage Manager was not turned on: {error}");
    }
    std::process::exit(0);
}

fn welcome() -> impl IntoElement {
    let title = tr!("cc-stage-manager");
    let ink = Palette::current().label;
    let [top, side] = STAGE_WELCOME_PADDING;
    let centred = |content: &'static str, font| {
        text(content, font, ink)
            .width(Size::px(STAGE_WELCOME_TEXT_WIDTH))
            .max_lines(None)
            .text_align(TextAlign::Center)
    };
    let [width, height] = STAGE_WELCOME_DRAWING;
    let content = VStack::new()
        .spacing(0.0)
        .width(Size::px(STAGE_WELCOME_WIDTH))
        .padding(Gaps::new(top, side, side, side))
        .a11y_role(AccessibilityRole::Dialog)
        .a11y_alt(title)
        .a11y_focusable(true)
        .a11y_auto_focus(true)
        .on_mouse_down(use_window_drag(true))
        .child(centred(
            title,
            Font {
                weight: 700,
                ..LARGE_TITLE
            },
        ))
        .child(centred(tr!("stage-welcome-detail"), BODY).margin(Gaps::new(
            STAGE_WELCOME_TEXT_GAP,
            0.0,
            STAGE_WELCOME_DRAWING_GAP,
            0.0,
        )))
        .child(
            rect()
                .width(Size::px(width))
                .height(Size::px(height))
                .a11y_role(AccessibilityRole::Image)
                .a11y_alt(tr!("stage-welcome-picture"))
                .child(match *use_reduced_motion().read() {
                    true => picture(0, 0.0),
                    false => Moving.into_element(),
                }),
        )
        .child(
            HStack::new()
                .spacing(STAGE_WELCOME_BUTTON_GAP)
                .width(Size::fill())
                .main_align(Alignment::End)
                .margin(Gaps::new(STAGE_WELCOME_BUTTONS_GAP, 0.0, 0.0, 0.0))
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .child(
                    Button::new(tr!("not-now"))
                        .size(ControlSize::Large)
                        .keyboard_shortcut(Shortcut::CANCEL_ACTION)
                        .on_press(|_| std::process::exit(0)),
                )
                .child(
                    Button::new(tr!("stage-welcome-turn-on"))
                        .style(|button| button.bordered_prominent())
                        .size(ControlSize::Large)
                        .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                        .on_press(|_| turn_on()),
                ),
        );
    WindowGlass::new(content)
}

#[derive(PartialEq)]
struct Moving;

impl Component for Moving {
    fn render(&self) -> impl IntoElement {
        let mut playing = use_state(|| (0, Instant::now()));
        use_hook(move || {
            spawn(async move {
                loop {
                    let act = playing.peek().0;
                    let [moves, rests] = STAGE_WELCOME_ACTS[act];
                    async_io::Timer::after(Duration::from_secs_f32(moves + rests)).await;
                    playing.set(((act + 1) % STAGE_WELCOME_ACTS.len(), Instant::now()));
                }
            })
        });
        let (act, since) = *playing.read();
        let [moves, _] = STAGE_WELCOME_ACTS[act];
        let elapsed = since.elapsed().as_secs_f32();
        use_animation_timeline(elapsed < moves);
        picture(act, elapsed.min(moves))
    }
}

fn picture(act: usize, elapsed: f32) -> Element {
    let dark = usize::from(resolved().scheme.is_dark());
    let revision = (act as u64) << 33 | u64::from(elapsed.to_bits()) << 1 | dark as u64;
    Canvas::new(revision, move |context| {
        draw(context.canvas, dark, &moment(act, elapsed));
    })
    .into()
}

struct Moment {
    swapped: f32,
    reached: f32,
    pressed: f32,
    files_in_front: bool,
}

fn moment(act: usize, elapsed: f32) -> Moment {
    let glided = |since: f32| smoothstep((since / STAGE_WELCOME_GLIDE_SECONDS).clamp(0.0, 1.0));
    let pressed = (PI * (elapsed / STAGE_WELCOME_PRESS_SECONDS).min(1.0)).sin();
    let since_click = (elapsed - STAGE_WELCOME_PRESS_SECONDS / 2.0).max(0.0);
    let swapped = SWAP.value(1.0, 0.0, f64::from(since_click)) as f32;
    match act {
        0 => Moment {
            swapped: 0.0,
            reached: glided(elapsed),
            pressed: 0.0,
            files_in_front: false,
        },
        1 => Moment {
            swapped,
            reached: 1.0,
            pressed,
            files_in_front: false,
        },
        _ => Moment {
            swapped: 1.0 - swapped,
            reached: 1.0 - glided(elapsed - STAGE_WELCOME_HOMEWARD_SECONDS),
            pressed,
            files_in_front: true,
        },
    }
}

fn mix(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from) * by
}

fn faded(ink: Rgba, share: f32) -> Rgba {
    Rgba {
        a: ink.a * share,
        ..ink
    }
}

fn rounded([x, y, width, height]: [f32; 4], radius: f32) -> RRect {
    RRect::new_rect_xy(SkRect::from_xywh(x, y, width, height), radius, radius)
}

fn draw(canvas: &SkCanvas, dark: usize, moment: &Moment) {
    let [width, height] = STAGE_WELCOME_DRAWING;
    let edge = rounded([0.0, 0.0, width, height], STAGE_WELCOME_DRAWING_RADIUS);
    canvas.clip_rrect(edge, ClipOp::Intersect, true);
    canvas.draw_paint(&filled(STAGE_WELCOME_PAPER[dark]));
    for ([x, y, reach], inks) in STAGE_WELCOME_CLOUDS
        .into_iter()
        .zip(STAGE_WELCOME_CLOUD_INKS)
    {
        let fade = [1.0, 0.0].map(|share| tint(faded(inks[dark], share)));
        let gradient = Gradient::new(
            Colors::new(&fade, None, TileMode::Clamp, None),
            Interpolation::default(),
        );
        let mut cloud = Paint::default();
        cloud.set_shader(shaders::radial_gradient(((x, y), reach), &gradient, None));
        canvas.draw_paint(&cloud);
    }
    shapes(canvas, &STAGE_WELCOME_DESKTOP, dark);
    window(canvas, SETTINGS, 1.0, 0.0, dark);
    window(canvas, APPS, 2.0, 0.0, dark);
    let mut swapping = [(FILES, 1.0 - moment.swapped), (TERMINAL, moment.swapped)];
    if moment.files_in_front {
        swapping.reverse();
    }
    for (kind, staged) in swapping {
        window(canvas, kind, 0.0, staged, dark);
    }
    pointer(canvas, moment);
}

fn shapes(canvas: &SkCanvas, rows: &[[f32; 6]], dark: usize) {
    for &[x, y, width, height, radius, ink] in rows {
        let ink = STAGE_WELCOME_INKS[ink as usize][dark];
        canvas.draw_rrect(rounded([x, y, width, height], radius), &filled(ink));
    }
}

fn window(canvas: &SkCanvas, kind: usize, slot: f32, staged: f32, dark: usize) {
    let [strip_x, strip_y] = STAGE_WELCOME_STRIP;
    let slot_y = strip_y + STAGE_WELCOME_STRIP_STEP * slot;
    let [stage_x, stage_y] = STAGE_WELCOME_STAGE;
    let [width, height] = STAGE_WELCOME_WINDOW;
    let scale = mix(STAGE_WELCOME_STRIP_SCALE, 1.0, staged);
    let turn = mix(STAGE_WELCOME_STRIP_TURN, 0.0, staged).to_radians();
    let mut seen = M44::translate(
        mix(strip_x, stage_x, staged),
        mix(slot_y, stage_y, staged),
        0.0,
    );
    let mut perspective = M44::new_identity();
    perspective.set_rc(3, 2, -1.0 / STAGE_WELCOME_DISTANCE);
    seen.pre_concat(&perspective)
        .pre_concat(&M44::rotate(V3::new(0.0, 1.0, 0.0), turn))
        .pre_concat(&M44::scale(scale, scale, 1.0))
        .pre_concat(&M44::translate(-width / 2.0, -height / 2.0, 0.0));
    let [card_radius, window_radius] = STAGE_WELCOME_RADIUS;
    let radius = mix(card_radius, window_radius, staged) / scale;
    let frame = rounded([0.0, 0.0, width, height], radius);
    canvas.save();
    canvas.concat_44(&seen);
    let below = STAGE_WELCOME_SHADOW;
    let mut shadow = filled(faded(pointers::BLACK, below.opacity));
    shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, below.sigma, None));
    canvas.draw_rrect(frame.with_offset((0.0, below.y_offset)), &shadow);
    canvas.save();
    canvas.clip_rrect(frame, ClipOp::Intersect, true);
    shapes(canvas, WINDOWS[kind], dark);
    canvas.restore();
    let rim = STAGE_WELCOME_INKS[STAGE_WELCOME_RIM_INK][dark];
    canvas.draw_rrect(frame, &line(rim, HAIRLINE / scale));
    canvas.restore();
    let [icon_x, icon_y, side, icon_radius] = STAGE_WELCOME_ICON;
    let ink = STAGE_WELCOME_INKS[STAGE_WELCOME_ICON_INKS[kind]][dark];
    canvas.draw_rrect(
        rounded([strip_x + icon_x, slot_y + icon_y, side, side], icon_radius),
        &filled(faded(ink, 1.0 - staged)),
    );
}

fn pointer(canvas: &SkCanvas, moment: &Moment) {
    let [home_x, home_y] = STAGE_WELCOME_POINTER_HOME;
    let [thumbnail_x, thumbnail_y] = STAGE_WELCOME_STRIP;
    let (hotspot_x, hotspot_y) = ARROW.hotspot;
    let scale = mix(1.0, STAGE_WELCOME_PRESS, moment.pressed);
    canvas.translate((
        mix(home_x, thumbnail_x, moment.reached),
        mix(home_y, thumbnail_y, moment.reached),
    ));
    canvas.scale((scale, scale));
    canvas.translate((-hotspot_x as f32, -hotspot_y as f32));
    for layer in ARROW.layers {
        let ink = match layer.paint {
            pointers::Paint::Outline => ARROW.outline,
            _ => ARROW.fill,
        };
        let Some(shape) = SkPath::from_svg(layer.path) else {
            continue;
        };
        canvas.draw_path(&shape, &filled(ink));
        canvas.draw_path(&shape, &line(ink, layer.line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_act_starts_where_the_last_one_rested() {
        for (act, [moves, _]) in STAGE_WELCOME_ACTS.into_iter().enumerate() {
            let rested = moment(act, moves);
            let next = moment((act + 1) % STAGE_WELCOME_ACTS.len(), 0.0);
            assert!((rested.swapped - next.swapped).abs() < 0.002);
            assert!((rested.reached - next.reached).abs() < 0.002);
            assert!(rested.pressed.abs() < 0.002);
        }
    }
}
