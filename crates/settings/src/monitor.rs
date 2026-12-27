use std::cell::{Cell, RefCell};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use bk::canvas::{Canvas, CanvasContext};
use bk::prelude::*;
use bk::style::Palette;
use ctdesign::{BODY, Rgba, SETTINGS};
use design::{
    SETTINGS_DISPLAY_BEZEL, SETTINGS_DISPLAY_FEET, SETTINGS_DISPLAY_RIM_BOTTOM,
    SETTINGS_DISPLAY_RIM_TOP, SETTINGS_DISPLAY_STAND_BOTTOM, SETTINGS_DISPLAY_STAND_MIDDLE,
    SETTINGS_DISPLAY_STAND_TOP, SETTINGS_DISPLAY_TURN_MS,
};
use freya_engine::prelude::{
    BlurStyle, Canvas as Skia, ClipOp, Color4f, Colors, CubicResampler, Gradient, Interpolation,
    MaskFilter, Paint, PaintCap, PaintStyle, PathBuilder, RRect, SkData, SkImage, SkRect, TileMode,
    shaders,
};
use torin::prelude::Position;

pub const MENU_BAR_HEIGHT: f32 = SETTINGS.card_gap as f32;
pub const TURN: Animation = Animation::Spring {
    duration_ms: SETTINGS_DISPLAY_TURN_MS,
    bounce: 0.0,
};
const WIDEST: f32 = 16.0 / 9.0;
const SEAM: f32 = 1.0;
const RIM: f32 = 0.9;
const BEZEL_SHARE: f32 = 0.018;
const LEAST_BEZEL: f32 = 2.4;
const TELEVISION_BEZEL: f32 = 0.6;
const CORNER_SHARE: f32 = 0.03;
const LEAST_CORNER: f32 = 4.0;
const BARE_BEZEL: f32 = 4.0;
const BARE_CORNER: f32 = 6.0;
const CHIN_SHARE: f32 = 0.075;
const BASE_SHARE: f32 = 0.05;
const BASE_REACH: f32 = 1.16;
const NOTCH_SHARE: f32 = 0.18;
const FOOT_SHARE: f32 = 0.38;
const STAND_SHARE: f32 = 0.135;
const STAND_ROOM: f32 = 0.15;
const LIFTED: f32 = 0.04;
const SHADOW: f32 = 9.0;
const SHADOW_OPACITY: f32 = 0.35;
const RING_GAP: f32 = 2.0;
const RING_WIDTH: f32 = 3.0;
const LETTER_SHARE: f32 = 0.6;
const ABOVE_PANEL: i16 = 1;
const LABEL_WEIGHT: u16 = 500;
const BLACK: Rgba = Rgba::rgba8(0, 0, 0, 1.0);

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub enum Kind {
    Monitor,
    Laptop,
    AllInOne,
    Television,
    Virtual,
    Bare,
}

fn stature((width, height): (f32, f32)) -> f32 {
    width.max(height).min(width.min(height) * WIDEST)
}

pub fn stand_room(size: (f32, f32)) -> f32 {
    stature(size) * STAND_ROOM
}

pub fn foot(size: (f32, f32)) -> (f32, f32) {
    let stature = stature(size);
    ((stature * FOOT_SHARE).min(size.0), stature * STAND_SHARE)
}

pub fn stands(kind: Kind, turn: i32) -> bool {
    match kind {
        Kind::Monitor | Kind::AllInOne => true,
        Kind::Television => turn % 180 == 0,
        Kind::Laptop | Kind::Virtual | Kind::Bare => false,
    }
}

fn nearest_turn(from: i32, to: i32) -> i32 {
    let step = (to - from).rem_euclid(360);
    from + if step > 180 { step - 360 } else { step }
}

#[derive(Clone, Copy)]
struct Pose {
    drawn: (f32, f32),
    upright: (f32, f32),
    shrink: f32,
    rise: f32,
    away: f32,
}

impl Pose {
    fn new(size: (f32, f32), degrees: f32, standing: f32) -> Pose {
        let sine = degrees.to_radians().sin();
        let quarter = sine * sine;
        let reach = bounds(size, degrees);
        let upright = (
            size.0 + (size.1 - size.0) * quarter,
            size.1 + (size.0 - size.1) * quarter,
        );
        let shrink = (upright.0 / reach.0)
            .min(upright.1 / reach.1)
            .min(1.0)
            .sqrt();
        Pose {
            drawn: size,
            upright,
            shrink,
            rise: (reach.1 * shrink - upright.1).max(0.0) / 2.0 * standing,
            away: quarter.min(1.0 - quarter),
        }
    }
}

fn bounds((width, height): (f32, f32), degrees: f32) -> (f32, f32) {
    let (sine, cosine) = degrees.to_radians().sin_cos();
    let (sine, cosine) = (sine.abs(), cosine.abs());
    (
        width * cosine + height * sine,
        width * sine + height * cosine,
    )
}

struct Glass {
    panel: SkRect,
    corner: f32,
    screen: SkRect,
    screen_corner: f32,
}

fn glass(kind: Kind, size: (f32, f32)) -> Glass {
    let stature = stature(size);
    let (base, width) = match kind {
        Kind::Laptop => (size.0 * BASE_SHARE, size.0 / BASE_REACH),
        _ => (0.0, size.0 - 2.0 * SEAM),
    };
    let height = size.1 - base - 2.0 * SEAM;
    let panel = SkRect::from_xywh(-width / 2.0, SEAM - size.1 / 2.0, width, height);
    let thick = match kind {
        Kind::Television => TELEVISION_BEZEL,
        _ => 1.0,
    };
    let (inset, corner) = match kind {
        Kind::Bare => (BARE_BEZEL, BARE_CORNER),
        _ => (
            (stature * BEZEL_SHARE).max(LEAST_BEZEL) * thick + RIM,
            (stature * CORNER_SHARE).max(LEAST_CORNER),
        ),
    };
    let chin = match kind {
        Kind::AllInOne => height * CHIN_SHARE,
        _ => 0.0,
    };
    Glass {
        panel,
        corner,
        screen: SkRect::new(
            panel.left + inset,
            panel.top + inset,
            panel.right - inset,
            panel.bottom - inset - chin,
        ),
        screen_corner: (corner - inset).max(1.5),
    }
}

pub fn bare_screen(size: (f32, f32)) -> ([f32; 4], f32) {
    let glass = glass(Kind::Bare, size);
    let screen = glass.screen;
    let (left, top) = (screen.left + size.0 / 2.0, screen.top + size.1 / 2.0);
    (
        [left, top, screen.width(), screen.height()],
        glass.screen_corner,
    )
}

fn paint(color: Rgba) -> Paint {
    let mut paint = Paint::new(Color4f::new(color.r, color.g, color.b, color.a), None);
    paint.set_anti_alias(true);
    paint
}

fn shaded(top: f32, bottom: f32, colors: &[Rgba]) -> Paint {
    let colors: Vec<Color4f> = colors
        .iter()
        .map(|color| Color4f::new(color.r, color.g, color.b, color.a))
        .collect();
    let gradient = Gradient::new(
        Colors::new_evenly_spaced(&colors, TileMode::Clamp, None),
        Interpolation::default(),
    );
    let mut paint = paint(BLACK);
    paint.set_shader(shaders::linear_gradient(
        ((0.0, top), (0.0, bottom)),
        &gradient,
        None,
    ));
    paint
}

fn metal(top: f32, bottom: f32) -> Paint {
    shaded(
        top,
        bottom,
        &[
            SETTINGS_DISPLAY_STAND_TOP,
            SETTINGS_DISPLAY_STAND_MIDDLE,
            SETTINGS_DISPLAY_STAND_BOTTOM,
        ],
    )
}

fn round(rect: SkRect, corner: f32) -> RRect {
    RRect::new_rect_xy(rect, corner, corner)
}

fn paint_panel(canvas: &Skia, kind: Kind, pose: Pose, degrees: f32, lift: f32, look: &Look) {
    let (width, height) = pose.drawn;
    let glass = glass(kind, pose.drawn);
    let scale = pose.shrink * (1.0 + LIFTED * lift);
    if lift > 0.0 {
        let mut shadow = paint(Rgba {
            a: SHADOW_OPACITY * lift,
            ..BLACK
        });
        shadow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, SHADOW * lift, None));
        canvas.save();
        canvas.translate((0.0, SHADOW * lift));
        canvas.rotate(degrees, None);
        canvas.scale((scale, scale));
        canvas.draw_rrect(round(glass.panel, glass.corner), &shadow);
        canvas.restore();
    }
    canvas.rotate(degrees, None);
    canvas.scale((scale, scale));
    if kind == Kind::Laptop {
        let (left, base) = (SEAM - width / 2.0, width * BASE_SHARE);
        let top = height / 2.0 - base - SEAM;
        let mut path = PathBuilder::new();
        path.move_to((left, top))
            .r_line_to((-2.0 * left, 0.0))
            .r_quad_to((0.0, base), (-base, base))
            .r_line_to((2.0 * (left + base), 0.0))
            .r_quad_to((-base, 0.0), (-base, -base));
        canvas.draw_path(&path.detach(), &metal(top, top + base));
        let notch = width * NOTCH_SHARE;
        canvas.draw_rect(
            SkRect::from_xywh(-notch / 2.0, top, notch, base * 0.3),
            &paint(SETTINGS_DISPLAY_STAND_BOTTOM),
        );
    }
    let rim = [SETTINGS_DISPLAY_RIM_TOP, SETTINGS_DISPLAY_RIM_BOTTOM];
    canvas.draw_rrect(
        round(glass.panel, glass.corner),
        &shaded(glass.panel.top, glass.panel.bottom, &rim),
    );
    canvas.draw_rrect(
        round(glass.panel.with_inset((RIM, RIM)), glass.corner - RIM),
        &paint(SETTINGS_DISPLAY_BEZEL),
    );
    let screen = round(glass.screen, glass.screen_corner);
    canvas.draw_rrect(screen, &paint(look.ground));
    canvas.draw_rrect(screen, &paint(look.fill));
    canvas.clip_rrect(screen, ClipOp::Intersect, true);
    let center = glass.screen.center();
    canvas.translate((center.x, center.y));
    canvas.rotate(-degrees, None);
    if let Some(picture) = &look.picture {
        let reach = bounds((glass.screen.width(), glass.screen.height()), degrees);
        let own = (picture.width() as f32, picture.height() as f32);
        let cover = (reach.0 / own.0).max(reach.1 / own.1);
        canvas.scale((cover, cover));
        canvas.draw_image_with_sampling_options(
            picture,
            (-own.0 / 2.0, -own.1 / 2.0),
            CubicResampler::mitchell(),
            None,
        );
    }
}

fn paint_stand(canvas: &Skia, kind: Kind, pose: Pose) {
    let stature = stature(pose.drawn);
    let width = pose.upright.0;
    let ground = stature * STAND_SHARE;
    let shade = |opacity| {
        paint(Rgba {
            a: opacity,
            ..BLACK
        })
    };
    let shadow = |reach: f32, ground: f32| {
        let height = stature * 0.014;
        let oval = SkRect::new(-reach, ground - height, reach, ground + height);
        canvas.draw_oval(oval, &shade(0.16));
    };
    match kind {
        Kind::Monitor => {
            let (neck, foot) = (stature * 0.085, stature * FOOT_SHARE / 2.0);
            shadow(stature * 0.23, ground);
            let top = -pose.rise - pose.upright.1 / 2.0;
            canvas.draw_rect(
                SkRect::new(-neck, top, neck, stature * 0.115),
                &metal(0.0, ground),
            );
            canvas.draw_rect(
                SkRect::new(-neck, -pose.rise, neck, stature * 0.022 - pose.rise),
                &shade(0.22),
            );
            canvas.draw_rrect(
                round(
                    SkRect::new(-foot, stature * 0.103, foot, stature * 0.133),
                    stature * 0.013,
                ),
                &metal(stature * 0.103, stature * 0.133),
            );
        }
        Kind::AllInOne => {
            let (reach, ground) = (stature * FOOT_SHARE / 2.0, ground * 0.7);
            shadow(stature * 0.25, ground);
            let mut path = PathBuilder::new();
            path.move_to((-reach * 0.8, -pose.rise - 2.0))
                .line_to((reach * 0.8, -pose.rise - 2.0))
                .line_to((reach, ground - 1.0))
                .line_to((-reach, ground - 1.0))
                .close();
            canvas.draw_path(&path.detach(), &metal(0.0, ground));
            canvas.draw_rrect(
                round(
                    SkRect::new(-reach, ground - stature * 0.02, reach, ground),
                    stature * 0.01,
                ),
                &paint(SETTINGS_DISPLAY_FEET),
            );
        }
        Kind::Television => {
            let mut leg = paint(SETTINGS_DISPLAY_FEET);
            leg.set_style(PaintStyle::Stroke);
            leg.set_stroke_width(stature * 0.02);
            leg.set_stroke_cap(PaintCap::Round);
            for side in [-1.0, 1.0] {
                canvas.draw_line(
                    (side * width * 0.3, -pose.upright.1 * 0.1),
                    (side * (width * 0.3 + stature * 0.05), stature * 0.09),
                    &leg,
                );
            }
        }
        Kind::Laptop | Kind::Virtual | Kind::Bare => {}
    }
}

#[derive(Clone)]
struct Look {
    ground: Rgba,
    fill: Rgba,
    picture: Option<SkImage>,
}

fn revision(kind: Kind, numbers: &[f32], look: Option<&Look>) -> u64 {
    let mut hasher = DefaultHasher::new();
    kind.hash(&mut hasher);
    let tones = look.iter().flat_map(|look| [look.ground, look.fill]);
    for number in numbers
        .iter()
        .copied()
        .chain(tones.flat_map(|tone| [tone.r, tone.g, tone.b, tone.a]))
    {
        number.to_bits().hash(&mut hasher);
    }
    look.and_then(|look| look.picture.as_ref())
        .map(SkImage::unique_id)
        .hash(&mut hasher);
    hasher.finish()
}

type Drawn = (Option<Vec<u8>>, Option<SkImage>);

fn use_picture(png: &Option<Vec<u8>>) -> Option<SkImage> {
    let drawn = use_hook(|| Rc::new(RefCell::new((None, None) as Drawn)));
    let mut drawn = drawn.borrow_mut();
    if drawn.0 != *png {
        *drawn = (
            png.clone(),
            png.as_deref()
                .and_then(|png| SkImage::from_encoded(SkData::new_copy(png))),
        );
    }
    drawn.1.clone()
}

fn label_size(label: &str, width: f32) -> f32 {
    let longest = label.split(' ').map(|word| word.chars().count()).max();
    (width / (longest.unwrap_or(1).max(1) as f32 * LETTER_SHARE)).min(BODY.size as f32)
}

fn at(center: (f32, f32), size: (f32, f32)) -> Rect {
    rect()
        .position(
            Position::new_absolute()
                .left(center.0 - size.0 / 2.0)
                .top(center.1 - size.1 / 2.0),
        )
        .width(Size::px(size.0))
        .height(Size::px(size.1))
}

fn paint_ring(canvas: &Skia, size: (f32, f32), accent: Rgba) {
    let glass = glass(Kind::Bare, size);
    let away = RING_GAP + RING_WIDTH / 2.0;
    let mut ring = paint(accent);
    ring.set_style(PaintStyle::Stroke);
    ring.set_stroke_width(RING_WIDTH);
    let edge = glass.panel.with_outset((away, away));
    canvas.draw_rrect(round(edge, glass.corner + away), &ring);
}

#[derive(PartialEq)]
pub struct BareScreens {
    pub areas: Vec<[f32; 4]>,
    pub chosen: Option<usize>,
}

impl Component for BareScreens {
    fn render(&self) -> impl IntoElement {
        let palette = Palette::current();
        let accent = palette.accent;
        let look = Look {
            ground: palette.content_background,
            fill: palette.system_fill,
            picture: None,
        };
        let (areas, chosen) = (self.areas.clone(), self.chosen);
        let mut numbers = areas.concat();
        numbers.extend([accent.r, accent.g, accent.b]);
        numbers.extend(chosen.map(|index| index as f32));
        Element::from(Canvas::new(
            revision(Kind::Bare, &numbers, Some(&look)),
            move |context: &mut CanvasContext| {
                let canvas = context.canvas;
                for (index, &[x, y, width, height]) in areas.iter().enumerate() {
                    let size = (width, height);
                    canvas.save();
                    canvas.translate((x + width / 2.0, y + height / 2.0));
                    if chosen == Some(index) {
                        paint_ring(canvas, size, accent);
                    }
                    let pose = Pose::new(size, 0.0, 0.0);
                    paint_panel(canvas, Kind::Bare, pose, 0.0, 0.0, &look);
                    canvas.restore();
                }
            },
        ))
    }
}

#[derive(PartialEq)]
pub struct Device {
    pub kind: Kind,
    pub size: (f32, f32),
    pub turn: i32,
    pub center: (f32, f32),
    pub standing: bool,
    pub held: bool,
    pub layer: i16,
    pub chosen: bool,
    pub picture: Option<Vec<u8>>,
    pub bar: Option<Element>,
    pub label: Option<String>,
}

impl Component for Device {
    fn render(&self) -> impl IntoElement {
        let kind = self.kind;
        let travel = match self.held {
            true => Animation::None,
            false => TURN,
        };
        let turn = use_hook(|| Rc::new(Cell::new(self.turn)));
        turn.set(nearest_turn(turn.get(), self.turn));
        let degrees = use_animated(turn.get() as f32, TURN);
        let left = use_animated(self.center.0, travel) - self.center.0;
        let top = use_animated(self.center.1, travel) - self.center.1;
        let size = (
            use_animated(self.size.0, TURN),
            use_animated(self.size.1, TURN),
        );
        let standing = use_animated(f32::from(u8::from(self.standing)), TURN);
        let lift = use_animated(f32::from(u8::from(self.held)), TURN);
        let picture = use_picture(&self.picture);
        let palette = Palette::current();
        let look = Look {
            ground: palette.content_background,
            fill: match self.chosen {
                true => palette.selected_content,
                false => palette.system_fill,
            },
            picture,
        };

        let pose = Pose::new(size, degrees, standing);
        let slot = match self.turn % 180 {
            0 => self.size,
            _ => (self.size.1, self.size.0),
        };
        let settled = (slot.0 / 2.0 + left, slot.1 / 2.0 + top);
        let middle = (settled.0, settled.1 - pose.rise);
        let span = size.0.hypot(size.1) * (1.0 + LIFTED) + 6.0 * SHADOW;
        let panel = Canvas::new(
            revision(
                kind,
                &[size.0, size.1, degrees, standing, lift],
                Some(&look),
            ),
            move |context: &mut CanvasContext| {
                context.canvas.translate((span / 2.0, span / 2.0));
                paint_panel(context.canvas, kind, pose, degrees, lift, &look);
            },
        );

        let stature = stature(size);
        let hidden = (1.0 - standing) * stature * STAND_SHARE;
        let line = settled.1 + pose.upright.1 / 2.0 - hidden;
        let below = 2.0 * (pose.upright.1 / 2.0 + stature * STAND_ROOM);
        let stand = (stands(kind, self.turn) || standing > 0.0).then(|| {
            at((settled.0, line), (pose.upright.0 + stature, below))
                .interactive(false)
                .opacity((standing * 1.6 - 0.6).clamp(0.0, 1.0))
                .child(Element::from(Canvas::new(
                    revision(kind, &[size.0, size.1, pose.upright.1, pose.rise], None),
                    move |context: &mut CanvasContext| {
                        let (width, height) = (context.width, context.height);
                        context.canvas.translate((width / 2.0, height / 2.0));
                        paint_stand(context.canvas, kind, pose);
                    },
                )))
        });

        let screen = glass(kind, size).screen;
        let (sine, cosine) = degrees.to_radians().sin_cos();
        let offset = (screen.center().x, screen.center().y);
        let screen_center = (
            middle.0 + (offset.0 * cosine - offset.1 * sine) * pose.shrink,
            middle.1 + (offset.0 * sine + offset.1 * cosine) * pose.shrink,
        );
        let quarter = sine * sine;
        let screen = (
            screen.width() + (screen.height() - screen.width()) * quarter,
            screen.height() + (screen.width() - screen.height()) * quarter,
        );
        let menu_bar = self.bar.clone().map(|bar| {
            let top = screen_center.1 - (screen.1 - MENU_BAR_HEIGHT) / 2.0;
            at((screen_center.0, top), (screen.0, MENU_BAR_HEIGHT))
                .layer(ABOVE_PANEL)
                .opacity((1.0 - 5.0 * pose.away).max(0.0))
                .child(bar)
        });
        let below = self.bar.as_ref().map_or(0.0, |_| MENU_BAR_HEIGHT / 2.0);
        let label = self.label.as_ref().map(|label| {
            let role = match self.chosen {
                true => Role::OnSelectedContent,
                false => Role::Label,
            };
            let width = screen.0 * 0.9;
            at(
                (screen_center.0, screen_center.1 + below),
                (width, screen.1),
            )
            .layer(ABOVE_PANEL)
            .interactive(false)
            .main_align(Alignment::Center)
            .child(
                Text::new(label.clone())
                    .line_limit(2)
                    .font(Font {
                        weight: LABEL_WEIGHT,
                        size: label_size(label, width) as _,
                        ..BODY
                    })
                    .width(Size::fill())
                    .text_align(TextAlign::Center)
                    .foreground_style(ShapeStyle::Role(role)),
            )
        });

        rect()
            .width(Size::px(slot.0))
            .height(Size::px(slot.1))
            .maybe_child(stand)
            .child(
                rect()
                    .layer(self.layer)
                    .position(Position::new_absolute().left(0.0).top(0.0))
                    .child(
                        at(middle, (span, span))
                            .interactive(false)
                            .child(Element::from(panel)),
                    )
                    .maybe_child(menu_bar)
                    .maybe_child(label),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_turns_the_short_way_round() {
        assert_eq!(nearest_turn(0, 90), 90);
        assert_eq!(nearest_turn(0, 270), -90);
        assert_eq!(nearest_turn(-90, 180), -180);
        assert_eq!(nearest_turn(360, 270), 270);
        assert_eq!(nearest_turn(450, 90), 450);
    }

    #[test]
    fn a_turning_display_ends_upright_at_full_size_and_never_reaches_below_its_line() {
        let size = (160.0, 90.0);
        for degrees in 0..=90 {
            let pose = Pose::new(size, degrees as f32, 1.0);
            let bottom = bounds(size, degrees as f32).1 * pose.shrink / 2.0 - pose.rise;
            assert!(bottom <= pose.upright.1 / 2.0 + 0.01);
        }
        let turned = Pose::new(size, 90.0, 1.0);
        assert!((turned.shrink - 1.0).abs() < 0.001);
        assert!((turned.upright.0 - 90.0).abs() < 0.001);
    }
}
