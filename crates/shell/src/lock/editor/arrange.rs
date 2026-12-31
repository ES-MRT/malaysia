use bk::animation::use_animated;
use bk::app::Shortcut;
use bk::gesture::{DragGesture, DragValue, Point};
use bk::prelude::*;
use config::PlayerPieces;
use design::{
    CONTROL_CENTER_REFLOW_MS, LOCK_CEILING, LOCK_EDITOR_NUDGE, LOCK_EDITOR_SNAP,
    LOCK_PLAYER_WAVEFORM_TOP, WIDGET_GAP,
};
use services::lock_layout::{PlacedPlayer, at};
use torin::prelude::{Area, Content, Point2D, Position, Vector2D};

use super::bound::{segments, use_choice};
use super::gallery::{plate, use_backdrop};
use super::handles::Piece;
use super::plan::{Edge, stretched};
use super::{Grab, Held, Stage};
use crate::localize::tr;
use crate::shared::base::layer::StripHandle;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Part {
    Art,
    Facts,
    Waveform,
}

impl Part {
    pub(super) fn label(self) -> &'static str {
        match self {
            Part::Art => tr!("lock-edit-art"),
            Part::Facts => tr!("lock-edit-facts"),
            Part::Waveform => tr!("lock-edit-waveform"),
        }
    }
}

fn in_hand(player: &PlacedPlayer) -> PlayerPieces {
    let kept = |(index, area): (usize, Area)| (index, area.min_x(), area.min_y());
    let Area { origin, size, .. } = player.waveform;
    PlayerPieces {
        art: kept(player.art),
        facts: kept(player.facts),
        waveform: [origin.x, origin.y, size.width, size.height],
    }
}

impl Stage {
    fn displays(self) -> Vec<Size2D> {
        let screens = self.screens.read();
        let own = *self.screen.peek();
        let span = self.span.peek();
        span.iter()
            .map(|display| screens.get(display).copied().unwrap_or(own))
            .collect()
    }

    fn before(self, index: usize) -> f32 {
        let displays = self.displays();
        displays.iter().take(index).map(|one| one.width).sum()
    }

    fn on_span(self, player: &PlacedPlayer, part: Part) -> Area {
        let (index, area) = match part {
            Part::Art => player.art,
            Part::Facts => player.facts,
            Part::Waveform => return player.waveform,
        };
        area.translate(Vector2D::new(self.before(index), 0.0))
    }

    fn here(self, player: &PlacedPlayer, part: Part) -> Area {
        let origin = Vector2D::new(self.before(self.index), 0.0);
        self.on_span(player, part).translate(-origin)
    }

    fn settled_player(self) -> Option<PlacedPlayer> {
        match &*self.grab.read() {
            Grab::Held(held) => held.player.clone(),
            _ => self.player.read().clone(),
        }
    }

    pub(super) fn parts(self) -> Vec<(Piece, Area)> {
        let Some((player, settled)) = self.player.read().clone().zip(self.settled_player()) else {
            return Vec::new();
        };
        let width = self.screen.read().width;
        let wide = self.draft.read().custom.player.wide_waveform;
        let mut parts = vec![Part::Art, Part::Facts];
        if wide {
            parts.insert(0, Part::Waveform);
        }
        parts
            .into_iter()
            .filter(|part| {
                let area = self.here(&settled, *part);
                area.min_x() < width && area.max_x() > 0.0
            })
            .map(|part| (Piece::Part(part), self.here(&player, part)))
            .collect()
    }

    pub(super) fn reaches(self, edge: Edge) -> bool {
        let width = self.screen.read().width;
        let within = |x: f32| (0.0..=width).contains(&x);
        self.settled_player().is_some_and(|player| {
            let area = self.here(&player, Part::Waveform);
            match edge {
                Edge::Left => within(area.min_x()),
                Edge::Right => within(area.max_x()),
                _ => true,
            }
        })
    }

    pub(super) fn carry_part(mut self, part: Part, held: &Held, (dx, dy): Point, snaps: bool) {
        let Some(player) = &held.player else {
            return;
        };
        let displays = self.displays();
        let [reach, wide_reach] = LOCK_EDITOR_SNAP;
        let area = self.on_span(player, part);
        let mut pieces = in_hand(player);
        let mut guides = [None; 2];
        let mut left = area.min_x() + dx;
        let mut top = area.min_y() + dy;
        let middle = area.width() / 2.0;
        let mut stop = |left: &mut f32, center: f32, reach: f32| {
            let near = snaps && (*left + middle - center).abs() < reach;
            if near && guides[0].is_none() {
                *left = center - middle;
                guides[0] = Some(center - self.before(self.index));
            }
        };
        let screen = displays[0];
        match part {
            Part::Waveform => {
                let whole: f32 = displays.iter().map(|one| one.width).sum();
                left = left.min(whole - area.width()).max(0.0);
                if area.width() < whole {
                    stop(&mut left, whole / 2.0, wide_reach);
                    for (index, display) in displays.iter().enumerate() {
                        let center = self.before(index) + display.width / 2.0;
                        stop(&mut left, center, wide_reach);
                    }
                }
                let signs_in = usize::from(held.placed.user.is_some());
                let levels = [
                    (screen.height - area.height()) / 2.0,
                    LOCK_PLAYER_WAVEFORM_TOP[signs_in] * player.growth,
                ];
                let level = levels
                    .into_iter()
                    .find(|level| snaps && (level - top).abs() < reach);
                top = level.unwrap_or(top.min(screen.height - area.height()).max(0.0));
                guides[1] = level.map(|level| level + area.height() / 2.0);
                pieces.waveform = [left, top, area.width(), area.height()];
            }
            Part::Art | Part::Facts => {
                let center = left + middle;
                let on = (1..displays.len())
                    .rev()
                    .find(|index| center >= self.before(*index))
                    .unwrap_or_default();
                let level = displays[on].height / 2.0;
                stop(&mut left, self.before(on) + displays[on].width / 2.0, reach);
                if snaps && (top + area.height() / 2.0 - level).abs() < reach {
                    top = level - area.height() / 2.0;
                    guides[1] = Some(level);
                }
                let kept = (on, left - self.before(on), top.max(LOCK_CEILING));
                match part {
                    Part::Art => pieces.art = kept,
                    _ => pieces.facts = kept,
                }
            }
        }
        self.guides.set_if_modified(guides);
        self.customize(|custom| custom.player.pieces = Some(pieces));
    }

    pub(super) fn nudge_part(self, part: Part, now: &Held, (x, y): Point) {
        let Some(player) = &now.player else {
            return;
        };
        let [step, _] = LOCK_EDITOR_NUDGE;
        let area = self.on_span(player, part);
        let by = match part {
            Part::Waveform => 2.0 * step * x,
            Part::Art | Part::Facts => {
                let (on, _) = match part {
                    Part::Art => player.art,
                    _ => player.facts,
                };
                let (start, end) = (self.before(on), self.before(on + 1));
                let left = area.min_x() + step * x;
                if x > 0.0
                    && left + area.width() > end - WIDGET_GAP
                    && on + 1 < self.displays().len()
                {
                    end + WIDGET_GAP - area.min_x()
                } else if x < 0.0 && left < start + WIDGET_GAP && on > 0 {
                    start - WIDGET_GAP - area.max_x()
                } else {
                    step * x
                }
            }
        };
        self.carry_part(part, now, (by, step * y), false);
    }

    pub(super) fn stretch(self, edge: Edge, held: &Held, (dx, dy): Point) {
        let Some(player) = &held.player else {
            return;
        };
        let displays = self.displays();
        let whole = displays.iter().map(|one| one.width).sum();
        let mut others = vec![
            self.on_span(player, Part::Art),
            self.on_span(player, Part::Facts),
        ];
        if self.index == 0 {
            others.extend(held.placed.user.map(|(user, _)| user));
            others.extend(held.placed.foot);
        }
        let by = if edge.is_side() { dx } else { dy };
        let whole = Size2D::new(whole, displays[0].height);
        let Area { origin, size, .. } = stretched(player.waveform, edge, by, &others, whole);
        let mut pieces = in_hand(player);
        pieces.waveform = [origin.x, origin.y, size.width, size.height];
        self.customize(|custom| custom.player.pieces = Some(pieces));
    }
}

#[derive(PartialEq)]
pub(super) struct Bar {
    pub(super) stage: Stage,
    pub(super) strip: StripHandle,
}

impl Component for Bar {
    fn render(&self) -> impl IntoElement {
        let stage = self.stage;
        let desk = stage.desk;
        let palette = Palette::system();
        let player = desk.draft.read().custom.player.clone();
        let screen = *stage.screen.read();
        let mut measured = use_state(Size2D::default);
        let mut across = use_state(|| 0.0);
        let mut moved = use_state(|| None::<Point2D>);
        let mut start = use_state(|| None::<Point2D>);
        let size = *measured.read();
        let center = (screen.width - size.width) / 2.0;
        let floor = screen.height - size.height;
        let user = stage.placed.read().user.map(|(user, _)| user);
        let parts = stage.parts().into_iter().map(|(_, area)| area);
        let crowd: Vec<Area> = parts.chain(user).collect();
        let hidden = |top: f32| -> f32 {
            let bar = at(center, top, size.width, size.height);
            let shared = crowd.iter().filter_map(|area| area.intersection(&bar));
            shared.map(|shared| shared.area()).sum()
        };
        let edges = [LOCK_CEILING, floor - WIDGET_GAP];
        let [above, below] = edges.map(hidden);
        let home = if above <= below { edges[0] } else { edges[1] };
        let place = moved.read().unwrap_or(Point2D::new(center, home));
        let top = match (desk.is_held(), place.y < floor / 2.0) {
            (false, _) => place.y,
            (true, true) => -size.height,
            (true, false) => screen.height,
        };
        let motion = match start.read().is_some() {
            true => Animation::None,
            false => Animation::Spring {
                duration_ms: CONTROL_CENTER_REFLOW_MS,
                bounce: 0.0,
            },
        };
        let area = at(place.x, use_animated(top, motion), size.width, size.height);
        use_backdrop(&self.strip, [area]);
        let carry = DragGesture::new()
            .on_changed(move |value: DragValue| {
                let from = start.peek().unwrap_or(place);
                start.set_if_modified(Some(from));
                let (x, y) = value.translation;
                moved.set(Some(Point2D::new(
                    (from.x + x).min(2.0 * center).max(0.0),
                    (from.y + y).min(floor).max(0.0),
                )));
            })
            .on_ended(move |_| start.set(None));
        let spread = use_choice(desk, &[false, true], player.spread, |draft, spread| {
            draft.custom.player.spread = spread;
            draft.custom.player.pieces = None;
        });
        let vinyl = use_choice(desk, &[false, true], player.vinyl, |draft, vinyl| {
            draft.custom.player.vinyl = vinyl;
        });
        let wide = use_choice(desk, &[false, true], player.wide_waveform, |draft, wide| {
            draft.custom.player.wide_waveform = wide;
        });
        let tinted = use_choice(desk, &[true, false], player.tinted, |draft, tinted| {
            draft.custom.player.tinted = tinted;
        });
        let hint = match (*desk.failed.read(), player.wide_waveform) {
            (true, _) => tr!("lock-edit-failed"),
            (_, true) => tr!("lock-edit-arrange-hint-wide"),
            _ => tr!("lock-edit-arrange-hint"),
        };
        let spreads = stage.span.read().len() > 1;
        let row = || {
            rect()
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(WIDGET_GAP)
        };
        let choices = row()
            .max_width(Size::px(screen.width - 4.0 * WIDGET_GAP))
            .content(Content::wrap_spacing(WIDGET_GAP))
            .on_sized(move |event: Event<SizedEventData>| {
                across.set_if_modified(event.area.width());
            })
            .maybe_child(spreads.then(|| {
                segments(
                    tr!("lock-edit-arrangement"),
                    spread,
                    &[tr!("lock-edit-together"), tr!("lock-edit-spread")],
                )
            }))
            .child(segments(
                tr!("lock-edit-player-look"),
                vinyl,
                &[tr!("widget-cover"), tr!("widget-vinyl")],
            ))
            .child(segments(
                tr!("lock-edit-waveform-size"),
                wide,
                &[
                    tr!("lock-edit-waveform-small"),
                    tr!("lock-edit-waveform-wide"),
                ],
            ))
            .child(segments(
                tr!("lock-edit-player-background"),
                tinted,
                &[
                    tr!("lock-edit-tinted-wallpaper"),
                    tr!("lock-edit-own-wallpaper"),
                ],
            ));
        let actions = row()
            .width(Size::px(*across.read()))
            .content(Content::flex())
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .child(text(hint, BODY, palette.secondary_label)),
            )
            .child(Button::new(tr!("cancel")).on_press(move |_| desk.cancel()))
            .child(
                Button::new(tr!("cc-done"))
                    .style(ButtonStyle::glass_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| desk.finish()),
            );
        let panel = rect()
            .padding(WIDGET_GAP)
            .spacing(WIDGET_GAP)
            .on_sized(move |event: Event<SizedEventData>| {
                measured.set_if_modified(event.area.size);
            })
            .gesture(carry)
            .child(choices)
            .child(actions);
        rect()
            .position(
                Position::new_absolute()
                    .left(area.min_x())
                    .top(area.min_y()),
            )
            .layer(Layer::OverlayLevel(2))
            .child(plate(size, panel))
    }
}
