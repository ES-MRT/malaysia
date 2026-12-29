use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use bk::date::CivilDate;
use bk::menu::measure_text_weight;
use bk::prelude::*;
use config::{
    BesideDate, LockCustom, LockDate, LockDisplay, LockScreen, MenuBar, SongPlace, Widget,
    WidgetKind, Widgets, local_time,
};
use design::{
    LOCK_BESIDE_GAP, LOCK_CELL, LOCK_DATE_FONT, LOCK_DATE_TRACKING, LOCK_FIELD_FONT,
    LOCK_FIELD_HEIGHT, LOCK_FIELD_PADDING, LOCK_FIELD_VEIL, LOCK_FIELD_WIDTH, LOCK_FOOT_BOTTOM,
    LOCK_FOOT_GAP, LOCK_MESSAGE_WIDTH, LOCK_NAME_FONT, LOCK_NAME_GAP, LOCK_PICTURE,
    LOCK_PICTURE_GAP, LOCK_PILL_ARTWORK, LOCK_PILL_ARTWORK_RADIUS, LOCK_PILL_HEIGHT,
    LOCK_PILL_PADDING, LOCK_PILL_VEIL, LOCK_PLACEHOLDER_INK, LOCK_PLAYER_WAVEFORM_STEP,
    LOCK_POWER_BUTTON, LOCK_POWER_FONT, LOCK_POWER_GAP, LOCK_POWER_SYMBOL, LOCK_POWER_WIDTH,
    LOCK_REFERENCE_HEIGHT, LOCK_SONG_RADIUS, LOCK_STATUS_TOP, MENUBAR_INSET_X,
};
use people::portrait::portrait;
use services::lock_clock::{Digits, inks, large_numerals, time};
use services::lock_layout::{
    MESSAGE_LINES, Placed, PlacedPlayer, Scene, at, message_lines, place, place_player, placed_on,
    put,
};
use torin::prelude::{Area, Gaps};

use crate::black_hole::ABOVE_THE_PICTURE;
use crate::controls::{GRAY, WHITE};
use crate::localize::tr;
use crate::wallpaper::preview::Preview;

const PLAYER_TEXT: f32 = 1.8;
const TOP_LEFT: (f32, f32) = (0.0, 0.0);
pub const CORNER: f32 = 9.0;

#[derive(Clone, PartialEq)]
pub struct Shown {
    pub name: String,
    pub identity: String,
    pub size: Size2D,
    pub wallpaper: Preview,
}

#[derive(Clone, PartialEq)]
pub struct Look {
    pub settings: LockScreen,
    pub displays: Vec<Shown>,
    pub account: String,
    pub picture: Option<Bytes>,
}

struct Player {
    index: usize,
    left: f32,
    placed: PlacedPlayer,
}

pub struct Drawn {
    pub placed: Placed,
    digits: Digits,
    time: String,
    date: Option<String>,
    custom: LockCustom,
    on_desktop: Vec<Widget>,
    signs_in: bool,
    player: Option<Player>,
}

fn date_text(length: LockDate) -> Option<String> {
    let today = CivilDate::today();
    let weekday: u32 = today.weekday_from_monday() + 1;
    let (month, day) = (today.month, today.day);
    match length {
        LockDate::Hidden => None,
        LockDate::Short => {
            Some(tr!("lock-date", weekday = weekday, month = month, day = day).to_string())
        }
        LockDate::Full => Some(
            tr!(
                "lock-date-full",
                weekday = weekday,
                month = month,
                day = day
            )
            .to_string(),
        ),
    }
}

fn beside_date(beside: BesideDate) -> Option<Symbol> {
    match beside {
        BesideDate::Nothing => None,
        BesideDate::Forecast => Some(Symbol::SunMaxFill),
        BesideDate::Batteries => Some(Symbol::Battery),
        BesideDate::UpNext => Some(Symbol::Calendar),
    }
}

fn widget_symbol(kind: WidgetKind) -> Symbol {
    match kind {
        WidgetKind::Battery => Symbol::Battery,
        WidgetKind::Calendar | WidgetKind::Date | WidgetKind::UpNext | WidgetKind::Events => {
            Symbol::Calendar
        }
        WidgetKind::Clock | WidgetKind::City | WidgetKind::CityDigital | WidgetKind::WorldClock => {
            Symbol::Clock
        }
        WidgetKind::Photos | WidgetKind::Album => Symbol::Photo,
        kind if kind.is_weather() => Symbol::SunMaxFill,
        WidgetKind::News | WidgetKind::Note | WidgetKind::Notes | WidgetKind::QuickNote => {
            Symbol::DocText
        }
        WidgetKind::Podcasts => Symbol::Mic,
        WidgetKind::NowPlaying | WidgetKind::TopAlbums | WidgetKind::Cover => Symbol::MusicNote,
        WidgetKind::Vinyl => Symbol::OpticalDisc,
        WidgetKind::Movies => Symbol::Film,
        WidgetKind::Reminders => Symbol::ListBullet,
        WidgetKind::ScreenTime => Symbol::Hourglass,
        _ => Symbol::SquareGrid,
    }
}

impl Look {
    fn message_lines(&self) -> usize {
        self.settings.shown_message().map_or(0, message_lines)
    }

    fn player(&self, identity: &str, custom: &LockCustom) -> Player {
        let span: Vec<&Shown> = custom
            .player_span(identity)
            .iter()
            .filter_map(|name| self.displays.iter().find(|one| one.identity == *name))
            .collect();
        let sizes: Vec<Size2D> = span.iter().map(|one| one.size).collect();
        let index = span.iter().position(|one| one.identity == identity);
        let index = index.unwrap_or_default();
        let signs_in = span
            .first()
            .is_some_and(|one| one.identity == self.displays[0].identity);
        let lines = self.message_lines();
        Player {
            index,
            left: sizes[..index].iter().map(|size| size.width).sum(),
            placed: place_player(custom, &sizes, &self.settings, lines, signs_in),
        }
    }

    pub fn drawn(&self, index: usize, stretch: Option<f32>) -> Drawn {
        let Shown { identity, size, .. } = &self.displays[index];
        let mut custom = self.settings.shown_custom();
        let shown = custom.shown_on(identity);
        let kept = custom.displays.get(identity).copied().unwrap_or_default();
        let signs_in = index == 0 || (kept == LockDisplay::LikeMain && !shown.plays());
        let player = shown.plays().then(|| self.player(identity, &custom));
        let whole = matches!(shown, LockDisplay::LikeMain | LockDisplay::OverSong);
        if !whole {
            custom = custom.only_clock();
        }
        let widgets = Widgets::load();
        let on_desktop = match custom.desktop_widgets && widgets.on_desktop {
            true => placed_on(&widgets, &self.displays[0].identity),
            false => Vec::new(),
        };
        let has_clock = whole || shown == LockDisplay::Clock;
        let settings = LockScreen {
            show_large_clock: self.settings.show_large_clock && has_clock,
            ..self.settings.clone()
        };
        let mut digits = Digits::of(&self.settings);
        if let Some(stretch) = stretch.filter(|_| digits.can_stretch()) {
            digits.stretch = stretch;
        }
        custom.clock_stretch = digits.stretch;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = local_time(now.map_or(0, |since| since.as_secs() as i64));
        let (hour, minute) = (now.tm_hour as u32, now.tm_min as u32);
        let time = time(hour, minute, MenuBar::load().clock_24_hour);
        let date = date_text(custom.date);
        let letters = LOCK_DATE_FONT.size as f32;
        let written_width = date.as_ref().map_or(0.0, |date| {
            let weight = FontWeight::from(LOCK_DATE_FONT.weight as i32);
            let tracked = LOCK_DATE_TRACKING * date.chars().count() as f32;
            measure_text_weight(date, letters, weight) + tracked
        });
        let beside_width = match (custom.beside_date, &date) {
            (BesideDate::Nothing, _) => 0.0,
            (_, None) => letters,
            (_, Some(_)) => LOCK_BESIDE_GAP + letters,
        };
        let date_width = (written_width + beside_width) * size.height / LOCK_REFERENCE_HEIGHT;
        let clock_width = |stretch: f32| digits.stretched(stretch).width(&time);
        let placed = place(&Scene {
            screen: *size,
            settings: &settings,
            custom: &custom,
            clock_width: &clock_width,
            date_width,
            message_lines: self.message_lines(),
            signs_in,
            song_plays: true,
            song_open: false,
            desktop_widgets: &on_desktop,
        });
        Drawn {
            placed,
            digits,
            time,
            date,
            custom,
            on_desktop,
            signs_in,
            player,
        }
    }
}

fn artwork(side: f32, corner: f32, vinyl: bool) -> Rect {
    let (symbol, corner) = match vinyl {
        true => (Symbol::OpticalDisc, side / 2.0),
        false => (Symbol::MusicNote, corner),
    };
    rect()
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(corner)
        .background(color(GRAY))
        .center()
        .child(Image::system(symbol).size(side / 2.0).color(WHITE))
}

fn song_facts(scale: f32) -> Rect {
    let (title, artist) = (tr!("lock-sample-title"), tr!("lock-sample-artist"));
    rect()
        .child(text(title, LOCK_NAME_FONT.scaled(scale), WHITE))
        .child(text(
            artist,
            LOCK_FIELD_FONT.scaled(scale),
            LOCK_PLACEHOLDER_INK,
        ))
}

fn song_card(area: Area, vinyl: bool) -> Rect {
    let side = area.height() - 2.0 * SPACE_3;
    put(area)
        .corner_radius(LOCK_SONG_RADIUS)
        .background(color(LOCK_PILL_VEIL))
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .padding(SPACE_3)
        .spacing(SPACE_3)
        .child(artwork(side, LOCK_SONG_RADIUS - SPACE_3, vinyl))
        .child(song_facts(1.0))
}

fn song_pill(screen: Size2D) -> Rect {
    let width = 2.0 * LOCK_PILL_HEIGHT;
    let left = screen.width - MENUBAR_INSET_X - width;
    put(at(left, LOCK_STATUS_TOP, width, LOCK_PILL_HEIGHT))
        .corner_radius(LOCK_PILL_HEIGHT / 2.0)
        .background(color(LOCK_PILL_VEIL))
        .direction(Direction::Horizontal)
        .cross_align(Alignment::Center)
        .main_align(Alignment::SpaceBetween)
        .padding(LOCK_PILL_PADDING)
        .child(artwork(LOCK_PILL_ARTWORK, LOCK_PILL_ARTWORK_RADIUS, false))
        .child(
            Image::system(Symbol::Waveform)
                .size(LOCK_PILL_ARTWORK)
                .color(WHITE),
        )
}

fn widget_card((widget, area): (&Widget, &Option<Area>)) -> Option<Element> {
    let area = (*area)?;
    let least = area.width().min(area.height());
    let symbol = Image::system(widget_symbol(widget.kind));
    Some(
        put(area)
            .corner_radius((least / 2.0).min(LOCK_CELL / 2.0))
            .background(color(LOCK_FIELD_VEIL))
            .center()
            .child(symbol.size(least / 2.0).color(WHITE))
            .into_element(),
    )
}

fn waveform_bars(area: Area, screen: Size2D) -> Vec<Element> {
    let [step, _] = LOCK_PLAYER_WAVEFORM_STEP;
    let bars = (area.width() / step) as usize;
    let bar = |bar: usize| {
        let left = area.min_x() + bar as f32 * step;
        let swing = (bar as f32 * 1.7).sin() * (bar as f32 * 0.6).cos();
        let height = area.height() * (0.2 + 0.8 * swing.abs());
        let top = area.min_y() + (area.height() - height) / 2.0;
        (0.0..screen.width).contains(&left).then(|| {
            put(at(left, top, step / 2.0, height))
                .corner_radius(step / 4.0)
                .background(color(LOCK_PLACEHOLDER_INK))
                .into_element()
        })
    };
    (0..bars).filter_map(bar).collect()
}

fn player_pieces(player: &Player, custom: &LockCustom, screen: Size2D) -> Vec<Element> {
    let PlacedPlayer {
        scale,
        art: (art_on, art),
        facts: (facts_on, facts),
        waveform,
        ..
    } = player.placed;
    let mut pieces = match custom.player.wide_waveform {
        true => waveform_bars(waveform.translate((-player.left, 0.0).into()), screen),
        false => Vec::new(),
    };
    if art_on == player.index {
        let corner = LOCK_PILL_ARTWORK_RADIUS * scale;
        let art_view = artwork(art.width(), corner, custom.player.vinyl);
        pieces.push(put(art).child(art_view).into_element());
    }
    if facts_on == player.index {
        let size = LOCK_SONG_RADIUS * scale;
        let controls = [Symbol::Backward, Symbol::Pause, Symbol::Forward]
            .map(|symbol| Image::system(symbol).size(size).color(WHITE).into_element());
        pieces.push(
            put(facts)
                .main_align(Alignment::Center)
                .spacing(size)
                .child(song_facts(PLAYER_TEXT * scale))
                .child(
                    rect()
                        .direction(Direction::Horizontal)
                        .spacing(2.0 * size)
                        .children(controls),
                )
                .into_element(),
        );
    }
    pieces
}

fn person(look: &Look, area: Area, scale: f32) -> Element {
    let field = rect()
        .width(Size::px(LOCK_FIELD_WIDTH))
        .height(Size::px(LOCK_FIELD_HEIGHT))
        .padding((0.0, LOCK_FIELD_PADDING))
        .corner_radius(LOCK_FIELD_HEIGHT / 2.0)
        .background(color(LOCK_FIELD_VEIL))
        .main_align(Alignment::Center)
        .child(text(tr!("password"), LOCK_FIELD_FONT, LOCK_PLACEHOLDER_INK));
    let gap = |height: f32| rect().height(Size::px(height));
    put(Area::new(area.origin, area.size / scale))
        .scale(scale)
        .transform_origin(TOP_LEFT)
        .cross_align(Alignment::Center)
        .maybe(look.settings.show_user, |person| {
            person
                .child(portrait(look.picture.clone(), &look.account, LOCK_PICTURE))
                .child(gap(LOCK_PICTURE_GAP))
                .child(text(look.account.clone(), LOCK_NAME_FONT, WHITE))
                .child(gap(LOCK_NAME_GAP))
        })
        .child(field)
        .into_element()
}

fn power_button((symbol, title): (Symbol, &'static str)) -> Element {
    let disc = rect()
        .width(Size::px(LOCK_POWER_BUTTON))
        .height(Size::px(LOCK_POWER_BUTTON))
        .corner_radius(LOCK_POWER_BUTTON / 2.0)
        .background(color(LOCK_FIELD_VEIL))
        .center()
        .child(Image::system(symbol).size(LOCK_POWER_SYMBOL).color(WHITE));
    rect()
        .width(Size::px(LOCK_POWER_WIDTH))
        .cross_align(Alignment::Center)
        .spacing(LOCK_POWER_GAP)
        .child(disc)
        .child(text(title, LOCK_POWER_FONT, WHITE))
        .into_element()
}

fn foot(look: &Look, area: Area) -> Element {
    let power = [
        (Symbol::Moon, tr!("lock-sleep")),
        (Symbol::ArrowClockwise, tr!("lock-restart")),
        (Symbol::Power, tr!("lock-shut-down")),
    ]
    .map(power_button);
    put(area)
        .padding(Gaps::new(LOCK_FOOT_GAP, 0.0, LOCK_FOOT_BOTTOM, 0.0))
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .spacing(LOCK_FOOT_GAP)
        .maybe_child(look.settings.shown_message().map(|message| {
            text(message.to_owned(), LOCK_FIELD_FONT, WHITE)
                .max_lines(MESSAGE_LINES)
                .text_align(TextAlign::Center)
                .max_width(Size::px(LOCK_MESSAGE_WIDTH))
        }))
        .maybe_child(
            look.settings
                .show_power_buttons
                .then(|| rect().direction(Direction::Horizontal).children(power)),
        )
        .into_element()
}

impl Drawn {
    pub fn clock_stretches(&self) -> bool {
        self.digits.can_stretch()
    }

    fn date(&self, area: Area) -> Element {
        let growth = self.placed.growth;
        let font = LOCK_DATE_FONT.scaled(growth);
        let size = LOCK_DATE_FONT.size as f32 * growth;
        let [ink, _] = inks(&self.custom);
        let beside = beside_date(self.custom.beside_date)
            .map(|symbol| Image::system(symbol).size(size).color(ink));
        let written = self.date.clone().map(|date| {
            text(date, font, ink)
                .letter_spacing(LOCK_DATE_TRACKING * growth)
                .max_lines(1)
        });
        put(area)
            .direction(Direction::Horizontal)
            .center()
            .spacing(LOCK_BESIDE_GAP * growth)
            .maybe_child(written)
            .maybe_child(beside)
            .into_element()
    }

    fn pieces(&self, look: &Look, shown: &Shown) -> Vec<Element> {
        let placed = &self.placed;
        let mut pieces = Vec::new();
        if !self.custom.song_backdrop_span(&shown.identity).is_empty() {
            let backdrop = put(Area::new(TOP_LEFT.into(), shown.size));
            pieces.push(backdrop.background(color(LOCK_PILL_VEIL)).into_element());
        }
        if let Some(player) = &self.player {
            pieces.extend(player_pieces(player, &self.custom, shown.size));
        }
        pieces.extend(placed.date.map(|area| self.date(area)));
        pieces.extend(placed.clock.map(|clock| {
            let digits = self.digits.stretched(clock.stretch);
            let [_, ink] = inks(&self.custom);
            let numerals = large_numerals(&self.time, &digits, clock.height, ink);
            put(clock.area).child(numerals).into_element()
        }));
        pieces.extend(placed.user.map(|(area, scale)| person(look, area, scale)));
        pieces.extend(placed.foot.map(|area| foot(look, area)));
        let row = self.custom.row.iter().zip(&placed.row_widgets);
        let loose = self.custom.loose.iter().zip(&placed.loose);
        let desktop = self.on_desktop.iter().zip(&placed.desktop);
        pieces.extend(row.chain(loose).chain(desktop).filter_map(widget_card));
        let vinyl = self.custom.song_vinyl;
        let song = placed.song.map(|(area, _)| song_card(area, vinyl));
        let pill = self.signs_in && self.custom.song == SongPlace::TopRight;
        pieces.extend(song.map(Rect::into_element));
        pieces.extend(pill.then(|| song_pill(shown.size).into_element()));
        pieces
    }
}

#[derive(PartialEq)]
pub struct Miniature {
    pub look: Rc<Look>,
    pub index: usize,
    pub factor: f32,
    pub stretch: Option<f32>,
}

impl Component for Miniature {
    fn render(&self) -> impl IntoElement {
        let shown = &self.look.displays[self.index];
        let drawn = self.look.drawn(self.index, self.stretch);
        let size = shown.size * self.factor;
        rect()
            .width(Size::px(size.width))
            .height(Size::px(size.height))
            .corner_radius(CORNER)
            .overflow(Overflow::Clip)
            .child(shown.wallpaper.picture((size.width, size.height)))
            .child(
                put(Area::new(TOP_LEFT.into(), shown.size))
                    .layer(ABOVE_THE_PICTURE)
                    .interactive(false)
                    .scale(self.factor)
                    .transform_origin(TOP_LEFT)
                    .children(drawn.pieces(&self.look, shown)),
            )
    }
}
