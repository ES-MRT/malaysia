use config::{LOCK_ROW_SLOTS, LockCustom, Widget, WidgetKind};
use design::{
    LOCK_CEILING, LOCK_CELL, LOCK_CLEARANCE, LOCK_EDITOR_ROW_REACH, LOCK_PLAYER_WAVEFORM_LEAST,
    LOCK_PLAYER_WAVEFORM_STEP, LOCK_ROW_ABOVE_USER, LOCK_ROW_BELOW_CLOCK, WIDGET_GAP,
};
use services::lock_layout::{Placed, at, nearest_cell, widget_points};
use torin::prelude::{Area, Point2D, Size2D};

pub(super) fn is_record(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Vinyl | WidgetKind::Cover)
}

pub(super) fn same(one: &Widget, other: &Widget) -> bool {
    (one.kind, one.size) == (other.kind, other.size) || is_record(one.kind) && is_record(other.kind)
}

pub(super) fn contains(custom: &LockCustom, widget: &Widget) -> bool {
    let mut widgets = custom.row.iter().chain(&custom.loose);
    widgets.any(|kept| (kept.kind, kept.size) == (widget.kind, widget.size))
}

pub(super) fn removed(custom: &LockCustom, widget: &Widget) -> LockCustom {
    let mut custom = custom.clone();
    custom.row.retain(|kept| !same(kept, widget));
    custom.loose.retain(|kept| !same(kept, widget));
    custom
}

fn fits_row(custom: &LockCustom, widget: &Widget) -> bool {
    custom.row_slots() + widget.size.lock_slots() <= LOCK_ROW_SLOTS
}

fn row_target(placed: &Placed, at_foot: bool) -> Option<Area> {
    placed.row.or_else(|| {
        let width = LOCK_ROW_SLOTS as f32 * (LOCK_CELL + WIDGET_GAP) - WIDGET_GAP;
        let clock = placed.clock.filter(|_| !at_foot).map(|clock| {
            let top = clock.area.max_y() + LOCK_ROW_BELOW_CLOCK * placed.growth;
            (clock.area.center().x, top)
        });
        let user = placed.user.map(|(user, _)| {
            let top = user.min_y() - LOCK_ROW_ABOVE_USER - LOCK_CELL;
            (user.center().x, top)
        });
        let (center, top) = clock.or(user)?;
        Some(at(center - width / 2.0, top, width, LOCK_CELL))
    })
}

fn others<'a>(
    widgets: &'a [Widget],
    areas: &'a [Option<Area>],
    widget: &'a Widget,
) -> impl Iterator<Item = Area> + 'a {
    let areas = areas.iter().copied().chain(std::iter::repeat(None));
    let others = widgets.iter().zip(areas);
    others.filter_map(|(kept, area)| area.filter(|_| !same(kept, widget)))
}

fn obstacles(custom: &LockCustom, placed: &Placed, widget: &Widget) -> Vec<Area> {
    let row = others(&custom.row, &placed.row_widgets, widget).next();
    [
        placed.date,
        placed.clock.map(|clock| clock.area),
        placed.user.map(|(user, _)| user),
        placed.foot,
        placed.song.map(|(song, _)| song),
        placed.row.filter(|_| row.is_some()),
    ]
    .into_iter()
    .chain(placed.desktop.iter().copied())
    .flatten()
    .chain(others(&custom.loose, &placed.loose, widget))
    .collect()
}

fn loosened(
    custom: &LockCustom,
    placed: &Placed,
    widget: Widget,
    wanted: Point2D,
    screen: Size2D,
) -> LockCustom {
    let obstacles = obstacles(custom, placed, &widget);
    let size = widget_points(widget.size);
    let cell = nearest_cell(wanted.to_tuple(), size, screen, &obstacles);
    let mut custom = removed(custom, &widget);
    custom.loose.push(Widget {
        at: cell.map_or(wanted, |cell| cell.origin).to_tuple(),
        ..widget
    });
    custom
}

pub(super) fn set_down(
    custom: &LockCustom,
    placed: &Placed,
    widget: Widget,
    center: Point2D,
    screen: Size2D,
) -> LockCustom {
    let mut kept = removed(custom, &widget);
    let reach = LOCK_EDITOR_ROW_REACH;
    let over_row = row_target(placed, custom.row_at_foot)
        .is_some_and(|row| row.inflate(reach, reach).contains(center));
    if over_row && fits_row(&kept, &widget) {
        let before = others(&custom.row, &placed.row_widgets, &widget)
            .filter(|other| other.center().x < center.x)
            .count();
        kept.row.insert(before.min(kept.row.len()), widget);
        return kept;
    }
    let wanted = center - widget_points(widget.size).to_vector() / 2.0;
    loosened(custom, placed, widget, wanted, screen)
}

pub(super) fn added(
    custom: &LockCustom,
    placed: &Placed,
    widget: Widget,
    screen: Size2D,
) -> LockCustom {
    let mut kept = removed(custom, &widget);
    if fits_row(&kept, &widget) {
        kept.row.push(widget);
        return kept;
    }
    let replaced = custom.loose.iter().find(|kept| same(kept, &widget));
    let wanted = replaced.map_or((WIDGET_GAP, LOCK_CEILING), |kept| kept.at);
    loosened(custom, placed, widget, wanted.into(), screen)
}

pub(super) fn nudged(
    custom: &LockCustom,
    placed: &Placed,
    widget: Widget,
    from: Area,
    (x, y): (f32, f32),
    screen: Size2D,
) -> Option<LockCustom> {
    let obstacles = obstacles(custom, placed, &widget);
    let step = LOCK_CELL + WIDGET_GAP;
    let steps = (screen.width.max(screen.height) / step).ceil() as usize;
    let cell = (1..=steps).find_map(|count| {
        let away = count as f32 * step;
        let wanted = (from.min_x() + x * away, from.min_y() + y * away);
        let cell = nearest_cell(wanted, from.size, screen, &obstacles)?;
        let moved = cell.origin - from.origin;
        let (along, across) = (moved.x * x + moved.y * y, moved.x * y + moved.y * x);
        (along > LOCK_CLEARANCE && across.abs() < LOCK_CELL).then_some(cell)
    })?;
    let mut custom = removed(custom, &widget);
    custom.loose.push(Widget {
        at: cell.origin.to_tuple(),
        ..widget
    });
    Some(custom)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub(super) const ALL: [Edge; 4] = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];

    pub(super) fn is_side(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

pub(super) fn stretched(
    waveform: Area,
    edge: Edge,
    by: f32,
    others: &[Area],
    whole: Size2D,
) -> Area {
    let [least_width, least_height] = LOCK_PLAYER_WAVEFORM_LEAST;
    let [step, _] = LOCK_PLAYER_WAVEFORM_STEP;
    let (mut left, mut right) = (waveform.min_x(), waveform.max_x());
    let (mut top, mut bottom) = (waveform.min_y(), waveform.max_y());
    let shares_column = |other: &&Area| other.min_x() < right && left < other.max_x();
    let shares_line = |other: &&Area| {
        other.min_y() < bottom + LOCK_CLEARANCE && top < other.max_y() + LOCK_CLEARANCE
    };
    let across = (by / step).round() * step;
    let walls = others.iter();
    match edge {
        Edge::Top => {
            let above = walls.filter(shares_column).map(|wall| wall.max_y());
            let above = above.filter(|wall| *wall <= top);
            let wall = above.map(|wall| wall + LOCK_CLEARANCE).fold(0.0, f32::max);
            top = (top + by).min(bottom - least_height).max(wall);
        }
        Edge::Bottom => {
            let below = walls.filter(shares_column).map(|wall| wall.min_y());
            let below = below.filter(|wall| *wall >= bottom);
            let wall = below
                .map(|wall| wall - LOCK_CLEARANCE)
                .fold(whole.height, f32::min);
            bottom = (bottom + by).max(top + least_height).min(wall);
        }
        Edge::Left => {
            let before = walls.filter(shares_line).map(|wall| wall.max_x());
            let before = before.filter(|wall| *wall <= left);
            let wall = before
                .map(|wall| (wall / step).ceil() * step)
                .fold(0.0, f32::max);
            left = (left + across).min(right - least_width).max(wall);
            left = right - ((right - left) / step).floor() * step;
        }
        Edge::Right => {
            let after = walls.filter(shares_line).map(|wall| wall.min_x());
            let after = after.filter(|wall| *wall >= right);
            let wall = after
                .map(|wall| (wall / step).floor() * step)
                .fold(whole.width, f32::min);
            right = (right + across).max(left + least_width).min(wall);
            right = left + ((right - left) / step).floor() * step;
        }
    }
    at(left, top, right - left, bottom - top)
}

#[cfg(test)]
mod tests {
    use config::WidgetSize;

    use super::*;

    const SCREEN: Size2D = Size2D::new(1920.0, 1080.0);

    #[test]
    fn a_widget_enters_the_row_where_it_is_dropped_and_goes_loose_when_the_row_is_full() {
        let circle = |kind| Widget::new(kind, WidgetSize::Circle);
        let (sun, uv) = (
            circle(WidgetKind::SunriseAndSunset),
            circle(WidgetKind::UvIndex),
        );
        let rectangle = Widget::new(WidgetKind::Battery, WidgetSize::Rectangle);
        let custom = LockCustom {
            row: vec![sun, uv],
            ..LockCustom::default()
        };
        let placed = Placed {
            growth: 1.0,
            row: Some(at(878.0, 400.0, 164.0, LOCK_CELL)),
            row_widgets: vec![
                Some(at(878.0, 400.0, LOCK_CELL, LOCK_CELL)),
                Some(at(968.0, 400.0, LOCK_CELL, LOCK_CELL)),
            ],
            ..Placed::default()
        };
        let between = Point2D::new(960.0, 430.0);
        let entered = set_down(&custom, &placed, rectangle, between, SCREEN);
        assert_eq!(entered.row, [sun, rectangle, uv]);

        let city = circle(WidgetKind::City);
        let full = LockCustom {
            row: vec![sun, rectangle, uv],
            ..LockCustom::default()
        };
        let refused = set_down(&full, &placed, city, between, SCREEN);
        assert_eq!(refused.row, full.row);
        assert_eq!(refused.loose.len(), 1);

        let far = Point2D::new(300.0, 800.0);
        let left = set_down(&full, &placed, uv, far, SCREEN);
        assert_eq!(left.row, [sun, rectangle]);
        assert_eq!(left.loose[0].kind, uv.kind);

        let vinyl = Widget::new(WidgetKind::Vinyl, WidgetSize::Medium);
        let cover = Widget::new(WidgetKind::Cover, WidgetSize::Small);
        let turned = added(
            &added(&full, &placed, vinyl, SCREEN),
            &placed,
            cover,
            SCREEN,
        );
        assert_eq!(turned.loose.len(), 1);
        assert_eq!(turned.loose[0].kind, cover.kind);
    }

    #[test]
    fn the_waveform_keeps_its_least_size_and_stops_before_another_piece() {
        let waveform = at(400.0, 500.0, 800.0, 200.0);
        let art = at(500.0, 100.0, 300.0, 300.0);
        let facts = at(1330.0, 480.0, 360.0, 222.0);
        let pulled = |edge, by| stretched(waveform, edge, by, &[art, facts], SCREEN);
        assert_eq!(pulled(Edge::Top, -500.0).min_y(), 408.0);
        assert_eq!(pulled(Edge::Top, 500.0), at(400.0, 640.0, 800.0, 60.0));
        assert_eq!(pulled(Edge::Bottom, 900.0).max_y(), SCREEN.height);
        assert_eq!(pulled(Edge::Right, 900.0), at(400.0, 500.0, 920.0, 200.0));
        assert_eq!(pulled(Edge::Left, 900.0), at(1000.0, 500.0, 200.0, 200.0));
        assert_eq!(pulled(Edge::Left, -55.0).min_x(), 360.0);
    }
}
