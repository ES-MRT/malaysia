use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use ::config::{EdgeBackground, EdgeSurface, Expansion, FrameDock, ScreenFrame};
use ctdesign::Rgba;
use smithay::backend::renderer::gles::{GlesError, GlesRenderer, GlesTexProgram};
use smithay::output::Output;
use smithay::utils::{FrameExtents, Logical, Physical, Point, Rectangle, Size};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::wlr_layer::{Anchor, Layer};

use super::blur::{self, Material, ring};
use super::{Effects, pixels, placed};
use crate::capture::transformed_size;
use crate::layers::{drawn_at, shell_layer};
use crate::protocols::effects::committed;
use crate::state::{Element, Row, State};
use crate::workspaces::axis::Axis;
use crate::workspaces::desktops::stride;

pub const GROUNDS: usize = 7;
const OMEGA: f64 = design::TILE_OMEGA as f64;
const DAMPING: f64 = design::TILE_DAMPING as f64;
const NO_COPY: f32 = f32::MAX;

#[derive(Clone, Copy, PartialEq)]
pub struct Bump {
    pub area: Rectangle<i32, Physical>,
    pub radius: f32,
    pub joint: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Outline {
    screen: Size<i32, Physical>,
    hollow: Rectangle<i32, Physical>,
    radius: f32,
    corner: i32,
    copies: [Option<i32>; 2],
    bump: Option<Bump>,
    strip: Option<Rectangle<i32, Physical>>,
    axis: Axis,
}

pub struct Edges {
    program: GlesTexProgram,
    frame: ScreenFrame,
    pub shown: Cell<f64>,
    expansion: EdgeSurface,
    material: Material,
    pub strip: Material,
    pub strip_inks: StripInks,
}

#[derive(Clone, Copy)]
pub struct StripInks {
    pub label: Rgba,
    pub add: Rgba,
    pub pill: [f32; 4],
}

const INKS_OVER_DARK: StripInks = StripInks {
    label: design::SPACES_LABEL_COLOR,
    add: design::SPACES_ADD_COLOR,
    pill: {
        let lift = design::SPACES_LABEL_PILL_LIFT;
        [lift, lift, lift, 0.0]
    },
};

impl Edges {
    pub fn new(renderer: &mut GlesRenderer) -> Result<Edges, GlesError> {
        Ok(Edges {
            program: ring::compile(renderer)?,
            frame: ScreenFrame::default(),
            shown: Cell::default(),
            expansion: EdgeSurface::default(),
            material: blur::STRIP,
            strip: blur::STRIP,
            strip_inks: INKS_OVER_DARK,
        })
    }

    pub fn restyle(&mut self, appearance: &ctappearance::Resolved) {
        self.frame = ScreenFrame::load();
        self.frame.surface = self.frame.surface.in_use();
        self.expansion = Expansion::load().surface.in_use();
        let wallpaper = ctappearance::load_dominant();
        let material = |surface: &EdgeSurface| {
            blur::edge(
                surface.tint(appearance.accent, wallpaper, appearance.reduce_transparency),
                surface.chosen_color(appearance.accent, wallpaper).is_some(),
                surface.background == EdgeBackground::Blurred,
            )
        };
        self.material = material(&self.frame.surface);
        let plain = !self.frame.shown && self.expansion == EdgeSurface::default();
        self.strip = match plain {
            true => blur::STRIP,
            false => material(&self.expansion),
        };
        let level = ctappearance::load_bar_luma().unwrap_or_default();
        let seen = self.strip.luma_over(Rgba {
            r: level,
            g: level,
            b: level,
            a: 1.0,
        });
        self.strip_inks = match !plain && seen > design::SCREEN_FRAME_DARK_INK_ABOVE {
            true => StripInks {
                label: design::MENUBAR_INK_OVER_LIGHT,
                add: design::MENUBAR_INK_OVER_LIGHT,
                pill: design::MENUBAR_TITLE_OPEN_OVER_LIGHT.premultiplied(),
            },
            false => INKS_OVER_DARK,
        };
    }

    pub fn joins_dock(&self) -> bool {
        self.frame.dock == FrameDock::PartOfFrame
    }
}

fn whole(shown: bool) -> f64 {
    f64::from(u8::from(shown))
}

impl State {
    pub fn reload_screen_frame(&mut self) {
        let was = whole(self.screen_frame.shown);
        self.screen_frame = ScreenFrame::load();
        if whole(self.screen_frame.shown) != was {
            let now = self.start_time.elapsed();
            self.frame_shown.retarget(OMEGA, DAMPING, was, now);
        }
        self.restyle(false);
        self.fit_to_work_area();
        self.rearrange_expansion();
    }

    pub fn advance_screen_frame(&mut self, now: Duration) {
        let target = whole(self.screen_frame.shown);
        let shades = f64::from(u8::MAX);
        let moving = self
            .frame_shown
            .advance(OMEGA, DAMPING, target, now, shades);
        self.needs_redraw |= moving.is_some();
    }
}

pub fn framed(
    width: i32,
    screen: Rectangle<i32, Logical>,
    free: Rectangle<i32, Logical>,
) -> Rectangle<i32, Logical> {
    free.intersection(screen + FrameExtents::new(-width, -width, -width, -width))
        .unwrap_or(free)
}

fn mix(from: f64, to: f64, share: f64) -> f64 {
    from + (to - from) * share
}

fn bump(
    plate: Rectangle<i32, Physical>,
    edge: Option<Anchor>,
    outline: &Outline,
    (radius, joint): (f32, f32),
) -> Option<Bump> {
    let (hollow, screen) = (outline.hollow, outline.screen);
    let (raised, past_the_edge) = match edge {
        Some(Anchor::LEFT) => (
            plate.loc.x + plate.size.w - hollow.loc.x,
            FrameExtents::new(screen.w, 0, 0, 0),
        ),
        Some(Anchor::RIGHT) => (
            hollow.loc.x + hollow.size.w - plate.loc.x,
            FrameExtents::new(0, screen.w, 0, 0),
        ),
        _ => (
            hollow.loc.y + hollow.size.h - plate.loc.y,
            FrameExtents::new(0, 0, 0, screen.h),
        ),
    };
    let fits = (raised as f32 / (radius + joint)).min(1.0);
    (raised > 0 && !plate.is_empty()).then(|| Bump {
        area: plate + past_the_edge,
        radius: radius * fits,
        joint: joint * fits,
    })
}

fn far_edge(axis: Axis, strip: Rectangle<i32, Physical>) -> i32 {
    axis.across(strip.loc) + axis.breadth(strip.size)
}

impl Outline {
    fn cut(&self, areas: &mut ring::Areas) {
        let Outline {
            screen,
            hollow,
            corner,
            ..
        } = *self;
        areas.clear();
        let bottom = hollow.loc.y + hollow.size.h;
        let right = hollow.loc.x + hollow.size.w;
        let corner = corner.min(hollow.size.w / 2).min(hollow.size.h / 2);
        let rows = [
            (0, 0, screen.w, hollow.loc.y),
            (0, bottom, screen.w, screen.h - bottom),
            (0, hollow.loc.y, hollow.loc.x, hollow.size.h),
            (right, hollow.loc.y, screen.w - right, hollow.size.h),
            (hollow.loc.x, hollow.loc.y, corner, corner),
            (right - corner, hollow.loc.y, corner, corner),
            (hollow.loc.x, bottom - corner, corner, corner),
            (right - corner, bottom - corner, corner, corner),
        ];
        let whole = Rectangle::from_size(screen);
        for start in self.copies.into_iter().flatten() {
            let copy: Point<i32, Physical> = self.axis.point(start, 0);
            areas.extend(rows.iter().filter_map(|(left, top, width, height)| {
                Rectangle::new(copy + Point::from((*left, *top)), (*width, *height).into())
                    .intersection(whole)
            }));
        }
        if let Some(bump) = self.bump {
            let joint = bump.joint.ceil() as i32;
            let raised = bump.area + FrameExtents::new(joint, joint, joint, joint);
            let added = raised.intersection(whole).into_iter().collect();
            let added = Rectangle::subtract_rects_many_in_place(added, areas.iter().copied());
            areas.extend(added);
        }
        areas.retain(|area| !area.is_empty());
    }

    fn cut_strip(&self, strip: Rectangle<i32, Physical>, areas: &mut ring::Areas) {
        let [hollow, strip] = [self.hollow, strip].map(|area| self.axis.turned(area));
        let corner = self.corner.min(hollow.size.w / 2);
        let below = strip.loc.y + strip.size.h;
        areas.clear();
        areas.extend(
            [
                (hollow.loc.x, strip.loc.y, hollow.size.w, strip.size.h),
                (hollow.loc.x, below, corner, corner),
                (hollow.loc.x + hollow.size.w - corner, below, corner, corner),
            ]
            .into_iter()
            .filter_map(|(x, y, width, height)| {
                self.axis
                    .turned(Rectangle::new((x, y).into(), (width, height).into()))
                    .intersection(Rectangle::from_size(self.screen))
            }),
        );
    }

    fn grounds(&self) -> [Rectangle<i32, Physical>; GROUNDS] {
        let whole = Rectangle::from_size(self.screen);
        let [screen, hollow] = [whole, self.hollow].map(|area| self.axis.turned(area));
        let screen = screen.size;
        let seen = |x: i32, y: i32, width: i32, height: i32| {
            self.axis
                .turned(Rectangle::new((x, y).into(), (width, height).into()))
                .intersection(whole)
                .unwrap_or_default()
        };
        let covered = self
            .strip
            .map_or(0, |strip| far_edge(self.axis, strip))
            .max(hollow.loc.y);
        let bottom = hollow.loc.y + hollow.size.h;
        let right = hollow.loc.x + hollow.size.w;
        let columns = self.copies.map(|copy| {
            copy.map_or_else(Default::default, |start| {
                [
                    seen(start, covered, hollow.loc.x, bottom - covered),
                    seen(start + right, covered, screen.w - right, bottom - covered),
                ]
            })
        });
        let raised = self
            .bump
            .and_then(|bump| bump.area.intersection(self.hollow))
            .unwrap_or_default();
        [
            seen(0, 0, screen.w, covered),
            seen(0, bottom, screen.w, screen.h - bottom),
            columns[0][0],
            columns[0][1],
            columns[1][0],
            columns[1][1],
            raised,
        ]
    }
}

impl Effects {
    fn screen_outline(
        &self,
        row: &Row,
        screen: Size<i32, Physical>,
        strip: Option<Rectangle<i32, Physical>>,
        scale: f64,
    ) -> Option<Outline> {
        let shell = row.shell_shown;
        let axis = row.expansion.strip.axis;
        let spread = row.expansion.progress.value.clamp(0.0, 1.0);
        let (copies, reveal) = match spread > 0.0 {
            true => ([Some(0), None], shell.dock.max(spread)),
            false => {
                let stride = f64::from(stride(axis.length(screen), scale));
                let copies = shell.per_desktop.map(|(offset, shown)| {
                    (shown > 0.0 && shell.dock > 0.0).then(|| (offset * stride).round() as i32)
                });
                (copies, 1.0)
            }
        };
        if copies.iter().all(Option::is_none) {
            return None;
        }
        let shown = self.edges.shown.get().clamp(0.0, 1.0);
        let reveal = reveal * shown;
        let width = f64::from(design::SCREEN_FRAME_WIDTH) * reveal;
        let side = pixels(width, scale);
        let bar = (f64::from(row.layers.non_exclusive_zone().loc.y) * shown).max(width);
        let joined = self.edges.frame.surface == self.edges.expansion;
        let covered = strip.map_or(0, |strip| far_edge(axis, strip));
        let covering: Point<i32, Physical> = axis.point(0, if joined { covered } else { 0 });
        let left = side.max(covering.x);
        let top = pixels(mix(bar, width, spread), scale).max(covering.y);
        let hollow = Rectangle::new(
            (left, top).into(),
            (
                (screen.w - left - side).max(0),
                (screen.h - top - side).max(0),
            )
                .into(),
        );
        let radius = design::SCREEN_FRAME_RADIUS * (scale * reveal) as f32;
        let mut outline = Outline {
            screen,
            hollow,
            radius,
            corner: (radius * self.curve.reach()).ceil() as i32,
            copies,
            bump: None,
            strip: strip.filter(|_| !joined && covered > axis.across(hollow.loc)),
            axis,
        };
        if self.edges.joins_dock()
            && let Some(dock) = shell_layer(row.layers, Layer::Top, "dock")
            && let Some(at) = drawn_at(dock, row.layers, shell)
        {
            let at = at.to_physical_precise_round(scale);
            let (plate, rounded) = with_states(dock.wl_surface(), |states| {
                let effect = committed(states);
                (effect.rects[0], effect.radii[0] as f32)
            });
            outline.bump = bump(
                placed(plate, at, at, scale, 1.0),
                dock.cached_state().exclusive_edge,
                &outline,
                (
                    rounded * scale as f32,
                    design::SCREEN_FRAME_DOCK_JOINT_RADIUS * scale as f32,
                ),
            );
        }
        Some(outline)
    }

    pub fn push_screen_frame(
        &self,
        row: &Row,
        output: &Output,
        strip: Option<Rectangle<i32, Physical>>,
        frame: &mut Vec<Element>,
    ) -> bool {
        let waits_for_the_strip = strip.is_none()
            && row.primary
            && row.expansion.app.is_none()
            && row.expansion.strip_shift().is_some();
        let scale = output.current_scale().fractional_scale();
        let outline = transformed_size(output)
            .filter(|_| self.edges.shown.get() > 0.0 && !waits_for_the_strip)
            .and_then(|screen| self.screen_outline(row, screen, strip, scale));
        if let Some(outline) = outline {
            let revealed = row.expansion.desktop_revealed();
            self.push_outline(outline, revealed, output, scale, frame);
        }
        outline.is_some()
    }

    fn push_outline(
        &self,
        outline: Outline,
        desktop_revealed: f32,
        output: &Output,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let kept = output
            .user_data()
            .get_or_insert(|| Rc::new(ring::Kept::new()))
            .clone();
        let seen = Some((outline, self.style, desktop_revealed));
        if kept.unsettled.take() | (kept.seen.replace(seen) != seen) {
            let mut commit = kept.commit.get();
            commit.increment();
            kept.commit.set(commit);
            for piece in &kept.rings {
                piece.areas.swap(&piece.areas_before);
            }
            outline.cut(&mut kept.rings[0].areas.borrow_mut());
            let mut inside = kept.rings[1].areas.borrow_mut();
            match outline.strip {
                Some(strip) => outline.cut_strip(strip, &mut inside),
                None => inside.clear(),
            }
        }
        let grounds = outline.grounds();
        let pass = self.backdrop.as_ref().map(|programs| &programs.gathered);
        let shown = self.edges.shown.get().clamp(0.0, 1.0) as f32;
        let ring = |piece: usize, hollow, bump, copies: [Option<i32>; 2], material: Material| {
            let gathered = pass.filter(|_| material.blurs()).cloned();
            let seen = if material.blur > 0.0 {
                1.0
            } else {
                material.veil.a
            };
            let veil = Rgba {
                a: gathered.as_ref().map_or(1.0, |_| material.veil.a),
                ..material.veil
            };
            let [first, second] = copies.map(|copy| copy.map(|start| start as f32));
            Element::Ring(ring::Ring {
                piece,
                commit: kept.commit.get(),
                screen: Rectangle::from_size(outline.screen),
                hollow: self.shape(hollow, outline.radius),
                copies: [
                    first.or(second).unwrap_or_default(),
                    first.and(second).unwrap_or(NO_COPY),
                ],
                axis: outline.axis,
                bump,
                grounds,
                corner: outline.corner,
                material: Material { veil, ..material },
                opacity: shown * seen,
                scale,
                kept: kept.clone(),
                program: self.edges.program.clone(),
                gathered,
                probing: self.probing.clone(),
            })
        };
        let shade = design::EXPANSION_REVEAL_FRAME_COLOR;
        let plain = self.edges.material;
        let material = Material {
            veil: plain
                .veil
                .blend(Rgba { a: 1.0, ..shade }, shade.a * desktop_revealed),
            ..plain
        };
        frame.push(ring(
            0,
            outline.hollow,
            outline.bump,
            outline.copies,
            material,
        ));
        if let Some(strip) = outline.strip {
            let axis = outline.axis;
            let below = far_edge(axis, strip) - axis.across(outline.hollow.loc);
            let past: Point<i32, Physical> = axis.point(0, -below);
            let hollow = outline.hollow + FrameExtents::new(past.x, 0, past.y, 0);
            frame.push(ring(1, hollow, None, outline.copies, self.edges.strip));
        }
        let blurred = material.blurs() || outline.strip.is_some() && self.edges.strip.blurs();
        if let Some(programs) = self.backdrop.as_ref().filter(|_| blurred) {
            frame.extend(
                grounds
                    .into_iter()
                    .zip(&kept.grounds)
                    .filter(|(area, _)| !area.is_empty())
                    .map(|(area, id)| {
                        Element::Ground(ring::Ground {
                            id: id.clone(),
                            area,
                            kept: kept.clone(),
                            blur: programs.blur.clone(),
                        })
                    }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display() -> Size<i32, Physical> {
        (1280, 800).into()
    }

    fn outline(side: i32, top: i32) -> Outline {
        Outline {
            screen: display(),
            hollow: Rectangle::new(
                (side, top).into(),
                (display().w - 2 * side, display().h - top - side).into(),
            ),
            radius: 20.0,
            corner: 32,
            copies: [Some(0), None],
            bump: None,
            strip: None,
            axis: Axis::Horizontal,
        }
    }

    fn cut(outline: &Outline) -> ring::Areas {
        let mut areas = Vec::new();
        outline.cut(&mut areas);
        areas
    }

    fn overlapping(areas: &[Rectangle<i32, Physical>]) -> bool {
        areas
            .iter()
            .enumerate()
            .any(|(at, area)| areas[at + 1..].iter().any(|other| area.overlaps(*other)))
    }

    fn covers(areas: &[Rectangle<i32, Physical>], x: i32, y: i32) -> bool {
        areas.iter().any(|area| area.contains((x, y)))
    }

    #[test]
    fn the_frame_leaves_its_width_free_on_every_side_and_nothing_more_beside_the_bar_and_the_dock()
    {
        let screen = Rectangle::new((1280, 0).into(), (1280, 800).into());
        let free = Rectangle::new((1280, 32).into(), (1280, 679).into());
        assert_eq!(framed(0, screen, free), free);
        assert_eq!(
            framed(8, screen, free),
            Rectangle::new((1288, 32).into(), (1264, 679).into())
        );
        assert_eq!(
            framed(8, screen, screen),
            Rectangle::new((1288, 8).into(), (1264, 784).into())
        );
        let beside_dock = Rectangle::new((1369, 32).into(), (1191, 768).into());
        assert_eq!(
            framed(8, screen, beside_dock),
            Rectangle::new((1369, 32).into(), (1183, 760).into())
        );
    }

    #[test]
    fn what_is_drawn_never_overlaps_and_leaves_the_middle_of_the_screen_alone() {
        let mut frame = outline(8, 32);
        let plate = Rectangle::new((300, 716).into(), (680, 79).into());
        frame.bump = bump(plate, Some(Anchor::BOTTOM), &frame, (21.0, 22.0));
        let areas = cut(&frame);
        assert!(!overlapping(&areas));
        for (x, y) in [
            (0, 0),
            (640, 31),
            (7, 400),
            (1272, 400),
            (640, 799),
            (9, 33),
            (640, 750),
            (290, 790),
        ] {
            assert!(covers(&areas, x, y), "{x} {y}");
        }
        for (x, y) in [(640, 400), (100, 33), (40, 400), (640, 690)] {
            assert!(!covers(&areas, x, y), "{x} {y}");
        }
    }

    #[test]
    fn each_copy_of_a_sliding_frame_is_drawn_where_its_desktop_is() {
        let mut frame = outline(8, 32);
        frame.copies = [Some(-500), Some(800)];
        let areas = cut(&frame);
        assert!(!overlapping(&areas));
        assert!(covers(&areas, 779, 400) && covers(&areas, 800, 400));
        assert!(!covers(&areas, 790, 10) && !covers(&areas, 0, 400));
        frame.copies = [None, Some(800)];
        assert!(!covers(&cut(&frame), 100, 10));
    }

    #[test]
    fn the_dock_raises_the_frame_from_its_own_edge_and_not_at_all_once_it_is_hidden() {
        let frame = outline(8, 32);
        let corners = (21.0, 22.0);
        let below = Rectangle::new((300, 716).into(), (680, 79).into());
        let raised = bump(below, Some(Anchor::BOTTOM), &frame, corners).unwrap();
        assert_eq!((raised.area.loc, raised.area.size.w), (below.loc, 680));
        assert!(raised.area.loc.y + raised.area.size.h > display().h + 100);
        assert_eq!((raised.radius, raised.joint), corners);
        let hiding = Rectangle::new((300, 770).into(), below.size);
        let raised = bump(hiding, Some(Anchor::BOTTOM), &frame, corners).unwrap();
        assert!((raised.radius + raised.joint - 22.0).abs() < 0.001);
        let hidden = Rectangle::new((300, 800).into(), below.size);
        assert!(bump(hidden, Some(Anchor::BOTTOM), &frame, corners).is_none());
        let left = Rectangle::new((5, 200).into(), (79, 400).into());
        let raised = bump(left, Some(Anchor::LEFT), &frame, corners).unwrap();
        assert!(raised.area.loc.x < -100);
        assert_eq!(raised.area.loc.x + raised.area.size.w, 84);
        let right = Rectangle::new((1196, 200).into(), (79, 400).into());
        let raised = bump(right, Some(Anchor::RIGHT), &frame, corners).unwrap();
        assert_eq!(raised.area.loc.x, 1196);
        assert!(raised.area.loc.x + raised.area.size.w > display().w + 100);
    }

    #[test]
    fn only_what_the_frame_and_the_strip_cover_is_captured_to_blur() {
        let mut frame = outline(8, 8);
        frame.strip = Some(Rectangle::from_size((display().w, 146).into()));
        let [top, bottom, left, right, third, fourth, raised] = frame.grounds();
        assert_eq!(top, Rectangle::from_size((1280, 146).into()));
        assert_eq!(bottom, Rectangle::new((0, 792).into(), (1280, 8).into()));
        assert_eq!(left, Rectangle::new((0, 146).into(), (8, 646).into()));
        assert_eq!(right, Rectangle::new((1272, 146).into(), (8, 646).into()));
        assert!([third, fourth, raised].iter().all(Rectangle::is_empty));
    }

    #[test]
    fn with_the_bar_of_expansion_down_the_side_the_frame_is_the_same_one_turned() {
        let turned = |area| Axis::Vertical.turned(area);
        let strip = Rectangle::from_size((display().w, 146).into());
        let across = Outline {
            copies: [Some(-500), Some(800)],
            strip: Some(strip),
            ..outline(8, 8)
        };
        let down = Outline {
            screen: turned(Rectangle::from_size(across.screen)).size,
            hollow: turned(across.hollow),
            strip: Some(turned(strip)),
            axis: Axis::Vertical,
            ..across
        };
        assert_eq!(down.grounds(), across.grounds().map(turned));
        let [mut whole, mut aside] = [Vec::new(), Vec::new()];
        across.cut_strip(strip, &mut whole);
        down.cut_strip(turned(strip), &mut aside);
        assert!(!aside.is_empty() && aside.into_iter().map(turned).eq(whole));
        let pixels = |areas: &ring::Areas| {
            areas
                .iter()
                .map(|area| area.size.w * area.size.h)
                .sum::<i32>()
        };
        assert_eq!(pixels(&cut(&down)), pixels(&cut(&across)));
    }

    #[test]
    fn an_edge_left_as_it_comes_is_the_bar_of_expansion_as_it_was() {
        let edge = blur::edge(
            EdgeSurface::default().tint(Rgba::TRANSPARENT, None, false),
            false,
            true,
        );
        assert_eq!(
            (edge.veil, edge.cap, edge.blur, edge.saturation),
            (
                blur::STRIP.veil,
                blur::STRIP.cap,
                blur::STRIP.blur,
                blur::STRIP.saturation
            )
        );
    }
}
