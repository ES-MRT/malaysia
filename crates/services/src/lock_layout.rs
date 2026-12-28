use bk::menu::measure_wrapped;
use bk::prelude::*;
use config::{
    ClockSide, LockCustom, LockScreen, PlayerPieces, SongPlace, Widget, WidgetKind, WidgetSize,
    Widgets,
};
use design::{
    LOCK_BANNER_MARGIN, LOCK_BANNER_TOP, LOCK_BANNER_WIDTH, LOCK_CEILING, LOCK_CELL,
    LOCK_CLEARANCE, LOCK_CLOCK_FLOOR, LOCK_CLOCK_HEIGHT, LOCK_CLOCK_MARGIN, LOCK_CLOCK_ROOM,
    LOCK_DATE_FONT, LOCK_DATE_TOP, LOCK_FIELD_BOTTOM, LOCK_FIELD_FONT, LOCK_FIELD_HEIGHT,
    LOCK_FOOT_BOTTOM, LOCK_FOOT_GAP, LOCK_FOOT_WIDTH, LOCK_MESSAGE_WIDTH, LOCK_NAME_FONT,
    LOCK_NAME_GAP, LOCK_OPEN_CLOCK_SIZE, LOCK_OPEN_SONG, LOCK_OPEN_SONG_SCALES, LOCK_PICTURE,
    LOCK_PICTURE_GAP, LOCK_PLAYER_ART, LOCK_PLAYER_FACTS, LOCK_PLAYER_GAP, LOCK_PLAYER_MIDDLE,
    LOCK_PLAYER_MIDDLE_SIGNING_IN, LOCK_PLAYER_SCALE, LOCK_PLAYER_SCALE_SIGNING_IN,
    LOCK_PLAYER_WAVEFORM_HEIGHT, LOCK_PLAYER_WAVEFORM_LEAST, LOCK_PLAYER_WAVEFORM_STEP,
    LOCK_PLAYER_WAVEFORM_TOP, LOCK_POWER_BUTTON, LOCK_POWER_FONT, LOCK_POWER_GAP,
    LOCK_REFERENCE_HEIGHT, LOCK_ROW_ABOVE_USER, LOCK_ROW_BELOW_CLOCK, LOCK_SIDE_MARGIN, LOCK_SONG,
    LOCK_USER_ROOM, LOCK_USER_WIDTH, WIDGET_GAP, WIDGET_SMALL,
};
use torin::prelude::{Area, Point2D, Position};

pub const MESSAGE_LINES: usize = 3;
const STEP: f32 = LOCK_CELL + WIDGET_GAP;
const COLUMN: f32 = WIDGET_SMALL + WIDGET_GAP;
const DATE_ABOVE_CLOCK: f32 = LOCK_DATE_FONT.line_height as f32 + LOCK_CLOCK_MARGIN[0];
pub const CLOCK_TOP: f32 = LOCK_DATE_TOP + DATE_ABOVE_CLOCK;

pub struct Scene<'a> {
    pub screen: Size2D,
    pub settings: &'a LockScreen,
    pub custom: &'a LockCustom,
    pub clock_width: &'a dyn Fn(f32) -> f32,
    pub date_width: f32,
    pub message_lines: usize,
    pub signs_in: bool,
    pub song_plays: bool,
    pub song_open: bool,
    pub desktop_widgets: &'a [Widget],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    pub growth: f32,
    pub date: Option<Area>,
    pub clock: Option<PlacedClock>,
    pub user: Option<(Area, f32)>,
    pub foot: Option<Area>,
    pub row: Option<Area>,
    pub row_widgets: Vec<Option<Area>>,
    pub loose: Vec<Option<Area>>,
    pub desktop: Vec<Option<Area>>,
    pub song: Option<(Area, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedClock {
    pub area: Area,
    pub height: f32,
    pub stretch: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedPlayer {
    pub growth: f32,
    pub scale: f32,
    pub art: (usize, Area),
    pub facts: (usize, Area),
    pub waveform: Area,
}

pub fn at(left: f32, top: f32, width: f32, height: f32) -> Area {
    Area::new(Point2D::new(left, top), Size2D::new(width, height))
}

pub fn put(area: Area) -> Rect {
    rect()
        .position(
            Position::new_absolute()
                .left(area.min_x())
                .top(area.min_y()),
        )
        .width(Size::px(area.width()))
        .height(Size::px(area.height()))
}

pub fn message_lines(message: &str) -> usize {
    let Font { size, weight, .. } = LOCK_FIELD_FONT;
    let weight = FontWeight::from(i32::from(weight));
    let (_, lines) = measure_wrapped(message, size as f32, weight, LOCK_MESSAGE_WIDTH);
    lines.min(MESSAGE_LINES)
}

pub fn collide(one: &Area, other: &Area, room: f32) -> bool {
    one.min_x() < other.max_x() + room
        && other.min_x() < one.max_x() + room
        && one.min_y() < other.max_y() + room
        && other.min_y() < one.max_y() + room
}

pub fn placed_on(widgets: &Widgets, display: &str) -> Vec<Widget> {
    let placed = widgets.displays.get(display).cloned();
    placed.unwrap_or_else(|| {
        let first = [
            (WidgetKind::Calendar, WidgetSize::Small, [0.0, 0.0]),
            (WidgetKind::Forecast, WidgetSize::Small, [COLUMN, 0.0]),
            (WidgetKind::Photos, WidgetSize::Medium, [0.0, COLUMN]),
        ];
        let placed = first.map(|(kind, size, [left, top])| Widget {
            at: (WIDGET_GAP + left, WIDGET_GAP + top),
            ..Widget::new(kind, size)
        });
        placed.to_vec()
    })
}

pub fn widget_points(size: WidgetSize) -> Size2D {
    let double = 2.0 * WIDGET_SMALL + WIDGET_GAP;
    match size {
        WidgetSize::Circle => Size2D::new(LOCK_CELL, LOCK_CELL),
        WidgetSize::Rectangle => Size2D::new(WIDGET_SMALL, LOCK_CELL),
        WidgetSize::Small => Size2D::new(WIDGET_SMALL, WIDGET_SMALL),
        WidgetSize::Medium => Size2D::new(double, WIDGET_SMALL),
        WidgetSize::Large => Size2D::new(double, double),
        WidgetSize::ExtraLarge => Size2D::new(2.0 * double + WIDGET_GAP, double),
    }
}

fn cells(size: Size2D, screen: Size2D) -> impl Iterator<Item = Area> {
    let columns = ((screen.width - WIDGET_GAP) / COLUMN).floor();
    let half = (columns / 2.0).ceil() * COLUMN - WIDGET_GAP;
    let steps = |start: f32, end: f32| {
        (0..)
            .map(move |step| start + step as f32 * STEP)
            .take_while(move |place| *place <= end)
    };
    steps(LOCK_CEILING, screen.height - WIDGET_GAP - size.height).flat_map(move |top| {
        [WIDGET_GAP, screen.width - WIDGET_GAP - half]
            .into_iter()
            .flat_map(move |start| steps(start, start + half - size.width))
            .map(move |left| at(left, top, size.width, size.height))
    })
}

pub fn nearest_cell(
    wanted: (f32, f32),
    size: Size2D,
    screen: Size2D,
    others: &[Area],
) -> Option<Area> {
    let wanted = Point2D::from(wanted);
    let distance = |cell: &Area| (cell.origin - wanted).square_length();
    cells(size, screen)
        .filter(|cell| {
            !others
                .iter()
                .any(|other| collide(cell, other, LOCK_CLEARANCE))
        })
        .min_by(|one, other| distance(one).total_cmp(&distance(other)))
}

fn nearest_free(
    wanted: Area,
    others: &[Area],
    width: f32,
    floor: f32,
    keeps_column: bool,
) -> Option<Area> {
    let beside: Vec<Point2D> = others
        .iter()
        .flat_map(|other| {
            [
                (wanted.min_x(), other.min_y() - wanted.height() - WIDGET_GAP),
                (wanted.min_x(), other.max_y() + WIDGET_GAP),
                (other.min_x() - wanted.width() - WIDGET_GAP, wanted.min_y()),
                (other.max_x() + WIDGET_GAP, wanted.min_y()),
            ]
        })
        .map(Point2D::from)
        .collect();
    let crossed = beside
        .iter()
        .flat_map(|one| beside.iter().map(|other| Point2D::new(one.x, other.y)));
    let free = |place: &Area| {
        (!keeps_column || (place.min_x() - wanted.min_x()).abs() < 1.0)
            && place.min_x() >= WIDGET_GAP
            && place.max_x() <= width - WIDGET_GAP
            && place.min_y() >= LOCK_CEILING
            && place.max_y() <= floor - LOCK_CLEARANCE
            && !others
                .iter()
                .any(|other| collide(place, other, LOCK_CLEARANCE))
    };
    let distance = |place: &Area| (place.origin - wanted.origin).square_length();
    std::iter::once(wanted.origin)
        .chain(beside.iter().copied())
        .chain(crossed)
        .map(|origin| Area::new(origin, wanted.size))
        .filter(free)
        .min_by(|one, other| distance(one).total_cmp(&distance(other)))
}

fn centered(center: f32, width: f32, screen: Size2D) -> f32 {
    (center - width / 2.0)
        .min(screen.width - WIDGET_GAP - width)
        .max(WIDGET_GAP)
}

fn user_height(settings: &LockScreen) -> f32 {
    let person =
        LOCK_PICTURE + LOCK_PICTURE_GAP + LOCK_NAME_FONT.line_height as f32 + LOCK_NAME_GAP;
    LOCK_FIELD_HEIGHT + if settings.show_user { person } else { 0.0 }
}

fn foot_height(settings: &LockScreen, message_lines: usize) -> Option<f32> {
    let message = message_lines as f32 * LOCK_FIELD_FONT.line_height as f32;
    let power = LOCK_POWER_BUTTON + LOCK_POWER_GAP + LOCK_POWER_FONT.line_height as f32;
    let shown = [
        (message_lines > 0).then_some(message),
        settings.show_power_buttons.then_some(power),
    ];
    let shown: Vec<f32> = shown.into_iter().flatten().collect();
    let gaps = shown.len() as f32 * LOCK_FOOT_GAP;
    (!shown.is_empty()).then(|| shown.iter().sum::<f32>() + gaps + LOCK_FOOT_BOTTOM)
}

pub fn place(scene: &Scene) -> Placed {
    let Scene {
        screen,
        settings,
        custom,
        ..
    } = *scene;
    let growth = screen.height / LOCK_REFERENCE_HEIGHT;
    let mut placed = Placed {
        growth,
        ..Placed::default()
    };
    let (stretch, clock_size) = match scene.song_open {
        true => (1.0, custom.clock_size.min(LOCK_OPEN_CLOCK_SIZE)),
        false => (custom.clock_stretch, custom.clock_size),
    };
    let foot = foot_height(settings, scene.message_lines).filter(|_| scene.signs_in);
    let floor = screen.height - foot.unwrap_or(0.0);
    placed.foot = foot.map(|height| {
        let left = (screen.width - LOCK_FOOT_WIDTH) / 2.0;
        at(left, floor, LOCK_FOOT_WIDTH, height)
    });
    let user_scale = custom.user_size;
    let user_size = Size2D::new(LOCK_USER_WIDTH, user_height(settings)) * user_scale;
    let user_moved = custom.user_at.filter(|_| scene.signs_in);
    let mut user = scene.signs_in.then(|| {
        let (left, top) = match user_moved {
            Some((center, top)) => (
                centered(center, user_size.width, screen),
                top.min(floor - WIDGET_GAP - user_size.height)
                    .max(LOCK_CEILING),
            ),
            None => (
                (screen.width - user_size.width) / 2.0,
                screen.height - foot.unwrap_or(0.0).max(LOCK_FIELD_BOTTOM) - user_size.height,
            ),
        };
        Area::new(Point2D::new(left, top), user_size)
    });
    let mut taken: Vec<Area> = placed.foot.into_iter().collect();
    if let Some(user) = user.filter(|_| user_moved.is_none()) {
        taken.push(at(
            user.min_x() - LOCK_USER_ROOM,
            user.min_y(),
            user.width() + 2.0 * LOCK_USER_ROOM,
            screen.height,
        ));
    }
    let side = match custom.clock_at {
        Some(_) => ClockSide::Center,
        None => custom.clock_side,
    };
    let beside_edge = |width: f32, center: f32| match side {
        ClockSide::Left => LOCK_SIDE_MARGIN,
        ClockSide::Right => screen.width - LOCK_SIDE_MARGIN - width,
        ClockSide::Center => centered(center, width, screen),
    };
    let has_row = !custom.row.is_empty();
    if settings.show_large_clock {
        let height = LOCK_CLOCK_HEIGHT * growth * clock_size;
        let below = match has_row {
            true => LOCK_CELL + LOCK_CLOCK_ROOM,
            false => WIDGET_GAP,
        };
        let dated = scene.date_width > 0.0;
        let highest = LOCK_CEILING
            + match dated {
                true => DATE_ABOVE_CLOCK * growth,
                false => 0.0,
            };
        let asked = custom.clock_at.map_or(CLOCK_TOP * growth, |(_, top)| top);
        let plain = (scene.clock_width)(1.0) * height;
        let center = match (custom.clock_at, side) {
            (Some((center, _)), _) => center,
            _ => beside_edge(plain, screen.width / 2.0) + plain / 2.0,
        };
        let across = ((scene.clock_width)(stretch) * height).max(scene.date_width);
        let stops = user.filter(|user| {
            let apart = (user.center().x - center).abs() - (user.width() + across) / 2.0;
            match user_moved {
                None => custom.clock_at.is_none() || apart < LOCK_USER_ROOM + WIDGET_GAP,
                Some(_) => {
                    apart < WIDGET_GAP
                        && user.center().y > asked + height
                        && user.min_y() - below - height >= highest
                }
            }
        });
        let ground = match (stops, scene.signs_in) {
            (Some(user), _) => user.min_y(),
            (None, true) => floor - WIDGET_GAP,
            (None, false) => screen.height - LOCK_CLOCK_FLOOR,
        };
        let top = asked.min(ground - below - height).max(highest);
        let stretch = stretch.min((ground - below - top) / height).max(1.0);
        let width = (scene.clock_width)(stretch) * height;
        let left = beside_edge(width, center);
        let area = at(left, top, width, height * stretch);
        placed.clock = Some(PlacedClock {
            area,
            height,
            stretch,
        });
        taken.push(area);
        if dated {
            let date = at(
                beside_edge(scene.date_width, area.center().x),
                top - DATE_ABOVE_CLOCK * growth,
                scene.date_width,
                LOCK_DATE_FONT.line_height as f32 * growth,
            );
            placed.date = Some(date);
            taken.push(date);
        }
    }
    if let Some(moved) = user.as_mut().filter(|_| user_moved.is_some()) {
        *moved = nearest_free(*moved, &taken, screen.width, floor, false).unwrap_or(*moved);
        taken.push(*moved);
    }
    placed.user = user.map(|user| (user, user_scale));
    let sizes: Vec<Size2D> = custom
        .row
        .iter()
        .map(|widget| widget_points(widget.size))
        .collect();
    let fixed = taken.clone();
    if has_row {
        let width = sizes
            .iter()
            .map(|size| size.width + WIDGET_GAP)
            .sum::<f32>()
            - WIDGET_GAP;
        let clock = placed.clock.map(|clock| clock.area);
        let left = beside_edge(
            width,
            clock.map_or(screen.width / 2.0, |clock| clock.center().x),
        );
        let base = match user.filter(|_| user_moved.is_none()) {
            Some(user) => user.min_y(),
            None => floor,
        };
        let foot = base - LOCK_CELL - LOCK_ROW_ABOVE_USER;
        let below = clock.map_or(foot, |clock| clock.max_y() + LOCK_ROW_BELOW_CLOCK * growth);
        let above = placed
            .date
            .or(clock)
            .map_or(LOCK_CEILING, |top| top.min_y());
        let above = above - LOCK_CELL - WIDGET_GAP;
        let places = match custom.row_at_foot || clock.is_none() {
            true => [foot, below, above],
            false => [below, foot, above],
        };
        let around = user.filter(|_| user_moved.is_some()).into_iter();
        let around = around.flat_map(|user| {
            [
                user.min_y() - LOCK_CELL - WIDGET_GAP,
                user.max_y() + WIDGET_GAP,
            ]
        });
        let row = |top: f32| at(left, top, width, LOCK_CELL);
        let free = |row: &Area| {
            row.min_y() >= LOCK_CEILING - LOCK_CLEARANCE
                && row.max_y() <= floor - LOCK_CLEARANCE
                && !taken
                    .iter()
                    .any(|other| collide(row, other, LOCK_CLEARANCE / 2.0))
        };
        let row = places
            .into_iter()
            .chain(around)
            .map(row)
            .find(free)
            .or_else(|| nearest_cell((left, foot), Size2D::new(width, LOCK_CELL), screen, &taken))
            .unwrap_or(row(foot));
        taken.push(row);
        placed.row = Some(row);
        let mut left = row.min_x();
        for size in sizes {
            let area = at(left, row.min_y(), size.width, size.height);
            placed.row_widgets.push(Some(area));
            left = area.max_x() + WIDGET_GAP;
        }
    }
    if scene.signs_in && scene.song_plays && custom.song == SongPlace::Center {
        let [width, height] = LOCK_SONG;
        let (center, top) = custom
            .song_at
            .unwrap_or((screen.width / 2.0, (screen.height - height) / 2.0));
        let top = top.min(floor - WIDGET_GAP - height).max(LOCK_CEILING);
        let wanted = at(centered(center, width, screen), top, width, height);
        placed.song =
            nearest_free(wanted, &taken, screen.width, floor, false).map(|song| (song, 1.0));
        taken.extend(placed.song.map(|(song, _)| song));
    }
    let mut set_down = |widgets: &[Widget]| -> Vec<Option<Area>> {
        let mut areas = vec![None; widgets.len()];
        for steps_aside in [false, true] {
            for (widget, area) in widgets.iter().zip(&mut areas) {
                if area.is_some() {
                    continue;
                }
                let size = widget_points(widget.size);
                let free = |place: &Area| {
                    let mut others = taken.iter();
                    !others.any(|other| collide(place, other, LOCK_CLEARANCE))
                };
                let wanted = Area::new(widget.at.into(), size);
                *area = match steps_aside {
                    false => nearest_cell(widget.at, size, screen, &[]).filter(free),
                    true => nearest_cell(widget.at, size, screen, &taken)
                        .or_else(|| nearest_free(wanted, &taken, screen.width, floor, false)),
                };
                taken.extend(*area);
            }
        }
        areas
    };
    placed.loose = set_down(&custom.loose);
    placed.desktop = set_down(scene.desktop_widgets);
    if scene.song_open
        && let Some((song, _)) = placed.song
    {
        open_song(&mut placed, song, &fixed, screen, floor);
    }
    placed
}

fn open_song(placed: &mut Placed, song: Area, fixed: &[Area], screen: Size2D, floor: f32) {
    let sized = |scale: f32| {
        let [width, height] = LOCK_OPEN_SONG.map(|edge| edge * scale);
        let top = (song.center().y - height / 2.0)
            .min(floor - WIDGET_GAP - height)
            .max(LOCK_CEILING);
        at(centered(song.center().x, width, screen), top, width, height)
    };
    let [least, whole] = LOCK_OPEN_SONG_SCALES;
    let scales = || {
        (0..)
            .map(move |step| whole - step as f32 / 20.0)
            .take_while(move |scale| *scale >= least - f32::EPSILON)
    };
    let (open, scale) = [true, false]
        .into_iter()
        .flat_map(|keeps_column| scales().map(move |scale| (keeps_column, scale)))
        .find_map(|(keeps_column, scale)| {
            let open = nearest_free(sized(scale), fixed, screen.width, floor, keeps_column)?;
            Some((open, scale))
        })
        .unwrap_or((sized(least), least));
    placed.song = Some((open, scale));
    let hides = |area: &Area| collide(area, &open, LOCK_CLEARANCE);
    if placed.row.as_ref().is_some_and(hides) {
        placed.row = None;
        placed.row_widgets.fill(None);
    }
    for widget in placed.loose.iter_mut().chain(&mut placed.desktop) {
        *widget = widget.filter(|area| !hides(area));
    }
}

pub fn place_notifications(
    heights: &[f32],
    centered_below: Option<Option<f32>>,
    taken: &[Area],
    widgets: &[Area],
    screen: Size2D,
) -> Vec<Option<Area>> {
    let all = [taken, widgets].concat();
    let around = stack_notifications(heights, centered_below, &all, screen);
    let over = stack_notifications(heights, centered_below, taken, screen);
    let shown = |places: &[Option<Area>]| places.iter().flatten().count();
    match shown(&around) < shown(&over) {
        true => over,
        false => around,
    }
}

fn stack_notifications(
    heights: &[f32],
    centered_below: Option<Option<f32>>,
    taken: &[Area],
    screen: Size2D,
) -> Vec<Option<Area>> {
    let lowered = |left: f32, top: f32, height: f32| {
        let mut banner = at(left, top, LOCK_BANNER_WIDTH, height);
        while let Some(other) = taken
            .iter()
            .find(|other| collide(&banner, other, LOCK_CLEARANCE / 2.0))
        {
            banner.origin.y = other.max_y() + LOCK_CLEARANCE;
        }
        (banner.max_y() <= screen.height - WIDGET_GAP).then_some(banner)
    };
    let total = heights
        .iter()
        .map(|height| height + LOCK_CLEARANCE)
        .sum::<f32>()
        - LOCK_CLEARANCE;
    let middle = (screen.width - LOCK_BANNER_WIDTH) / 2.0;
    let centered = centered_below.and_then(|clock| {
        let top = clock.map_or((screen.height - total) / 2.0, |bottom| bottom + WIDGET_GAP);
        lowered(middle, top, total)
    });
    let (left, mut top) = match centered {
        Some(banners) => (middle, banners.min_y()),
        None => (
            screen.width - LOCK_BANNER_MARGIN - LOCK_BANNER_WIDTH,
            LOCK_BANNER_TOP,
        ),
    };
    heights
        .iter()
        .map(|height| {
            let banner = lowered(left, top, *height)?;
            top = banner.max_y() + LOCK_CLEARANCE;
            Some(banner)
        })
        .collect()
}

pub fn place_player(
    custom: &LockCustom,
    screens: &[Size2D],
    settings: &LockScreen,
    message_lines: usize,
    signs_in: bool,
) -> PlacedPlayer {
    let player = &custom.player;
    let count = screens.len();
    let first = screens[0];
    let signing_in = place(&Scene {
        screen: first,
        settings: &LockScreen {
            show_large_clock: false,
            ..settings.clone()
        },
        custom: &LockCustom {
            user_at: custom.user_at,
            user_size: custom.user_size,
            ..LockCustom::default()
        },
        clock_width: &|_| 0.0,
        date_width: 0.0,
        message_lines,
        signs_in,
        song_plays: false,
        song_open: false,
        desktop_widgets: &[],
    });
    let floor = signing_in.foot.map_or(first.height, |foot| foot.min_y());
    let fixed: Vec<Area> = [signing_in.user.map(|(user, _)| user), signing_in.foot]
        .into_iter()
        .flatten()
        .collect();
    let wide = usize::from(player.wide_waveform);
    let growth = (first.width / 1920.0).min(first.height / 1080.0);
    let (scale, middle) = match signs_in {
        true => (
            LOCK_PLAYER_SCALE_SIGNING_IN[wide],
            LOCK_PLAYER_MIDDLE_SIGNING_IN[wide],
        ),
        false => (LOCK_PLAYER_SCALE, LOCK_PLAYER_MIDDLE[wide]),
    };
    let (scale, middle) = (scale * growth, middle * growth);
    let art = LOCK_PLAYER_ART * scale;
    let [facts_width, facts_height] = LOCK_PLAYER_FACTS.map(|edge| edge * scale);
    let top = middle - art / 2.0;
    let together = art + LOCK_PLAYER_GAP * scale + facts_width;
    let block = at((first.width - together) / 2.0, top, together, art);
    let block = nearest_free(block, &fixed, first.width, floor, false).unwrap_or(block);
    let waveform_top = LOCK_PLAYER_WAVEFORM_TOP[usize::from(signs_in)] * growth;
    let whole: f32 = screens.iter().map(|screen| screen.width).sum();
    let waveform = [
        0.0,
        waveform_top,
        whole,
        LOCK_PLAYER_WAVEFORM_HEIGHT * growth,
    ];
    let facts_top = |top: f32| top + (art - facts_height) / 2.0;
    let pieces = player.pieces.unwrap_or(match player.spread && count > 1 {
        true => PlayerPieces {
            art: (0, (first.width - art) / 2.0, top),
            facts: (1, (screens[1].width - facts_width) / 2.0, facts_top(top)),
            waveform,
        },
        false => PlayerPieces {
            art: (0, block.min_x(), block.min_y()),
            facts: (0, block.max_x() - facts_width, facts_top(block.min_y())),
            waveform,
        },
    });
    let settle =
        |(index, left, top): (usize, f32, f32), size: Size2D, other: Option<&(usize, Area)>| {
            let index = index.min(count - 1);
            let screen = screens[index];
            let left = left
                .min(screen.width - WIDGET_GAP - size.width)
                .max(WIDGET_GAP);
            let top = top
                .min(screen.height - WIDGET_GAP - size.height)
                .max(LOCK_CEILING);
            let wanted = at(left, top, size.width, size.height);
            let mut others: Vec<Area> = fixed.iter().filter(|_| index == 0).copied().collect();
            others.extend(other.filter(|(on, _)| *on == index).map(|(_, area)| *area));
            let floor = if index == 0 { floor } else { screen.height };
            let free = nearest_free(wanted, &others, screen.width, floor, false);
            (index, free.unwrap_or(wanted))
        };
    let art = settle(pieces.art, Size2D::new(art, art), None);
    let facts = settle(
        pieces.facts,
        Size2D::new(facts_width, facts_height),
        Some(&art),
    );
    let before = |index: usize| -> f32 { screens[..index].iter().map(|one| one.width).sum() };
    let shifted = |(index, area): (usize, Area)| {
        at(
            area.min_x() + before(index),
            area.min_y(),
            area.width(),
            area.height(),
        )
    };
    let mut keeps_off = fixed.clone();
    keeps_off.push(shifted(facts));
    let waveform = settle_waveform(
        pieces.waveform,
        &keeps_off,
        shifted(art),
        Size2D::new(whole, first.height),
        player.pieces.is_some(),
    );
    PlacedPlayer {
        growth,
        scale,
        art,
        facts,
        waveform,
    }
}

fn settle_waveform(
    [left, top, width, height]: [f32; 4],
    keeps_off: &[Area],
    art: Area,
    whole: Size2D,
    by_hand: bool,
) -> Area {
    let [least_width, least_height] = LOCK_PLAYER_WAVEFORM_LEAST;
    let [width_step, step] = LOCK_PLAYER_WAVEFORM_STEP;
    let width = ((width / width_step).round() * width_step)
        .min(whole.width)
        .max(least_width);
    let left = ((left / step).round() * step)
        .min(whole.width - width)
        .max(0.0);
    let crosses = |area: &&Area| area.min_x() < left + width && left < area.max_x();
    let without_art: Vec<Area> = keeps_off.iter().filter(crosses).copied().collect();
    let with_art: Vec<Area> = without_art
        .iter()
        .copied()
        .chain(Some(art).filter(|art| crosses(&art)))
        .collect();
    let free = |others: &[Area], height: f32| {
        let beside = others.iter().flat_map(|other| {
            [
                other.min_y() - height - WIDGET_GAP,
                other.max_y() + WIDGET_GAP,
            ]
        });
        std::iter::once(top.min(whole.height - height))
            .chain(beside)
            .filter(|top| {
                *top >= 0.0
                    && top + height <= whole.height
                    && others.iter().all(|other| {
                        *top >= other.max_y() + LOCK_CLEARANCE
                            || top + height + LOCK_CLEARANCE <= other.min_y()
                    })
            })
            .min_by(|one, other| (one - top).abs().total_cmp(&(other - top).abs()))
    };
    let mut height = height.min(whole.height).max(least_height);
    loop {
        let least = height <= least_height;
        let place = free(&with_art, height).or_else(|| {
            (by_hand || least)
                .then(|| free(&without_art, height))
                .flatten()
        });
        if let Some(top) = place.or(least.then_some(top.min(whole.height - height))) {
            return at(left, top, width, height);
        }
        height = (height - step).max(least_height);
    }
}

#[cfg(test)]
mod tests {
    use config::{LockPlayer, WidgetKind};

    use super::*;

    const SCREEN: Size2D = Size2D::new(1920.0, 1080.0);

    fn placed(custom: &LockCustom, song_open: bool) -> Placed {
        place(&Scene {
            screen: SCREEN,
            settings: &LockScreen::default(),
            custom,
            clock_width: &|stretch| 2.0 + stretch / 10.0,
            date_width: 300.0,
            message_lines: 0,
            signs_in: true,
            song_plays: true,
            song_open,
            desktop_widgets: &[],
        })
    }

    fn row(sizes: &[WidgetSize]) -> Vec<Widget> {
        let widget = |size: &WidgetSize| Widget::new(WidgetKind::Battery, *size);
        sizes.iter().map(widget).collect()
    }

    fn areas(placed: &Placed) -> Vec<Area> {
        let clock = placed.clock.map(|clock| clock.area);
        let widgets = placed.loose.iter().chain(&placed.row_widgets).flatten();
        [
            placed.date,
            clock,
            placed.user.map(|(user, _)| user),
            placed.song.map(|(song, _)| song),
        ]
        .into_iter()
        .flatten()
        .chain(widgets.copied())
        .collect()
    }

    #[test]
    fn what_was_not_customized_stays_where_the_lock_screen_always_had_it() {
        let placed = placed(&LockCustom::default(), false);
        let growth = SCREEN.height / LOCK_REFERENCE_HEIGHT;
        let clock = placed.clock.unwrap();
        assert!((placed.date.unwrap().min_y() - LOCK_DATE_TOP * growth).abs() < 0.01);
        assert_eq!(clock.area.min_y(), CLOCK_TOP * growth);
        assert_eq!(clock.area.center().x, SCREEN.width / 2.0);
        assert_eq!(clock.stretch, 1.0);
        let (user, _) = placed.user.unwrap();
        assert_eq!(user.max_y(), SCREEN.height - LOCK_FIELD_BOTTOM);
        assert_eq!(placed.song, None);
    }

    #[test]
    fn nothing_covers_another_piece_however_large_the_clock_or_wherever_the_user_is() {
        let beside_the_password = Some((100.0, 900.0));
        for clock_at in [
            None,
            Some((960.0, 900.0)),
            Some((0.0, 0.0)),
            beside_the_password,
        ] {
            for user_at in [None, Some((960.0, 300.0)), Some((1900.0, 0.0))] {
                let custom = LockCustom {
                    clock_stretch: 2.5,
                    clock_size: 1.5,
                    clock_at,
                    user_at,
                    row: row(&[WidgetSize::Circle, WidgetSize::Rectangle]),
                    loose: vec![Widget {
                        at: (870.0, 400.0),
                        ..Widget::new(WidgetKind::Vinyl, WidgetSize::Large)
                    }],
                    song: SongPlace::Center,
                    ..LockCustom::default()
                };
                let placed = placed(&custom, false);
                let areas = areas(&placed);
                let screen = at(0.0, 0.0, SCREEN.width, SCREEN.height);
                for (index, area) in areas.iter().enumerate() {
                    assert!(screen.contains_rect(area), "{clock_at:?} {user_at:?}");
                    for other in &areas[..index] {
                        assert!(!collide(area, other, 0.0), "{clock_at:?} {user_at:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn only_the_widget_under_the_clock_steps_aside_and_one_without_room_hides() {
        let loose = |size, left, top| Widget {
            at: (left, top),
            ..Widget::new(WidgetKind::Battery, size)
        };
        let moved = |loose: Vec<Widget>| {
            let custom = LockCustom {
                clock_at: Some((200.0, 300.0)),
                loose,
                ..LockCustom::default()
            };
            placed(&custom, false)
        };
        let right = SCREEN.width - WIDGET_GAP - widget_points(WidgetSize::Large).width;
        let kept = [
            loose(WidgetSize::Large, right, LOCK_CEILING),
            loose(WidgetSize::Large, right, 500.0),
        ];
        let alone = moved(kept.to_vec()).loose;
        let covered = loose(WidgetSize::Large, WIDGET_GAP, 200.0);
        let with_covered = moved(vec![covered, kept[0], kept[1]]);
        assert_eq!(with_covered.loose[1..], alone);
        assert!(with_covered.loose[0].is_some());
        let crowded = moved(vec![covered; 20]);
        assert!(crowded.loose.contains(&None));
        let areas = areas(&crowded);
        for (index, area) in areas.iter().enumerate() {
            let mut others = areas[..index].iter();
            assert!(!others.any(|other| collide(area, other, 0.0)));
        }
    }

    #[test]
    fn an_open_song_shrinks_the_clock_and_the_widgets_under_it_step_aside() {
        let custom = LockCustom {
            clock_stretch: 2.0,
            row: row(&[WidgetSize::Circle]),
            loose: vec![Widget {
                at: (WIDGET_GAP, 800.0),
                ..Widget::new(WidgetKind::Battery, WidgetSize::Small)
            }],
            song: SongPlace::Center,
            ..LockCustom::default()
        };
        let (closed, open) = (placed(&custom, false), placed(&custom, true));
        assert_eq!(closed.row_widgets.iter().flatten().count(), 1);
        assert_eq!(open.row_widgets, [None]);
        assert_eq!(open.loose.iter().flatten().count(), 1);
        assert_eq!(open.clock.unwrap().stretch, 1.0);
        let (song, scale) = open.song.unwrap();
        assert_eq!(song.height(), LOCK_OPEN_SONG[1] * scale);
        assert!(!collide(&song, &open.clock.unwrap().area, 0.0));
    }

    #[test]
    fn notifications_go_to_the_right_when_the_middle_has_no_room_and_over_the_widgets_when_nothing_has()
     {
        let corner = SCREEN.width - LOCK_BANNER_MARGIN - LOCK_BANNER_WIDTH;
        let left = |centered, widgets: &[Area]| {
            let banners = place_notifications(&[58.0, 58.0], centered, &[], widgets, SCREEN);
            assert!(banners[1].unwrap().min_y() > banners[0].unwrap().max_y());
            banners[0].unwrap().min_x()
        };
        let middle = (SCREEN.width - LOCK_BANNER_WIDTH) / 2.0;
        let full = at(700.0, 0.0, 500.0, SCREEN.height);
        assert_eq!(left(None, &[]), corner);
        assert_eq!(left(Some(Some(300.0)), &[]), middle);
        assert_eq!(left(Some(None), &[full]), corner);
        let all = at(0.0, 0.0, SCREEN.width, SCREEN.height);
        assert_eq!(left(None, &[all]), corner);
    }

    #[test]
    fn the_player_leaves_room_for_the_password_and_its_wide_waveform_crosses_every_display() {
        for wide_waveform in [false, true] {
            for spread in [false, true] {
                let custom = LockCustom {
                    player: LockPlayer {
                        wide_waveform,
                        spread,
                        ..LockPlayer::default()
                    },
                    ..LockCustom::default()
                };
                let settings = LockScreen::default();
                let place = |screens: &[Size2D], signs_in| {
                    place_player(&custom, screens, &settings, 0, signs_in)
                };
                let alone = place(&[SCREEN], true);
                assert_eq!((alone.art.0, alone.facts.0), (0, 0));
                assert!(!collide(&alone.art.1, &alone.facts.1, 0.0));
                let (user, _) = placed(&custom, false).user.unwrap();
                for piece in [alone.art.1, alone.facts.1, alone.waveform] {
                    assert!(!collide(&piece, &user, 0.0), "{wide_waveform} {spread}");
                }
                let both = place(&[SCREEN; 2], false);
                assert_eq!(both.facts.0, usize::from(spread));
                assert_eq!(both.waveform.width(), 2.0 * SCREEN.width);
            }
        }
    }
}
