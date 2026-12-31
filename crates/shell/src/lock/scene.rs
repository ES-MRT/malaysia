use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use bk::date::CivilDate;
use bk::menu::measure_text_weight;
use bk::prelude::*;
use bk::theme::{resolved, resolved_with};
use config::{
    BesideDate, LockCustom, LockDate, LockDisplay, LockPlayer, LockScreen, MenuBar, SongPlace,
    Widget, WidgetKind, Widgets, lock_displays,
};
use design::{
    CONTROL_CENTER_REFLOW_MS, LOCK_BESIDE_GAP, LOCK_CLEARANCE, LOCK_CLOCK_RADIUS, LOCK_DATE_FONT,
    LOCK_DATE_RADIUS, LOCK_DATE_TRACKING, LOCK_FOOT_WIDTH, LOCK_NAME_FONT, LOCK_NAME_GAP,
    LOCK_PICTURE, LOCK_PICTURE_GAP, LOCK_REFERENCE_HEIGHT, WIDGET_RADIUS,
};
use futures_channel::mpsc::UnboundedSender;
use people::portrait::portrait;
use services::bus::{Feed, use_live};
use services::lock_clock::{Digits, inks, large_numerals};
use services::lock_layout::{
    self, Placed, PlacedClock, PlacedPlayer, at, place, place_player, placed_on, put,
};
use torin::prelude::{Area, Position, Vector2D};

use super::field::{Field, SignIn};
use super::foot::{self, Extras, Foot, use_extras};
use super::player::{Player, SongBackdrop};
use super::song::Song;
use super::{Glass, INK, Shapes, alerts, no_time_left, status};
use crate::localize::tr;
use crate::shared::cards::accessory::{Accessory, Beside};
use crate::shared::cards::{WidgetView, glass_under, styled};
use crate::shared::feeds::clock::{time, use_clock};
use crate::shared::feeds::mpris::{self, Playing};
use crate::shared::look::glyph::MASK;

const BEHIND_ALL: i16 = -100;
const OVER_WIDGETS: i16 = 16;
const REFLOW: Animation = Animation::Spring {
    duration_ms: CONTROL_CENTER_REFLOW_MS,
    bounce: 0.0,
};

#[derive(Clone, PartialEq)]
pub(super) struct Scene {
    pub(super) settings: Rc<LockScreen>,
    pub(super) display: String,
    pub(super) glass: Option<Glass>,
    pub(super) account: String,
    pub(super) edited: Option<Edited>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Edited {
    pub(super) placed: State<Placed>,
    pub(super) player: State<Option<PlacedPlayer>>,
    pub(super) covered: State<[Area; 2]>,
    pub(super) held: State<Option<usize>>,
}

#[derive(Clone, PartialEq)]
struct Part {
    shown: LockDisplay,
    signs_in: bool,
    main: Option<String>,
    screens: Vec<Option<Size2D>>,
    index: usize,
    player_signs_in: bool,
    backdrop: Option<(usize, usize)>,
}

fn main_of<'a>(displays: &'a [String], lit: Option<&BTreeSet<String>>) -> Option<&'a String> {
    displays
        .iter()
        .find(|name| lit.is_none_or(|lit| lit.contains(*name)))
}

fn signs_in(display: &str, main: Option<&String>, kept: LockDisplay, shown: LockDisplay) -> bool {
    let like_main = kept == LockDisplay::LikeMain
        && matches!(shown, LockDisplay::LikeMain | LockDisplay::OverSong);
    main.is_none_or(|main| main == display) || like_main
}

fn part_of(display: &str, custom: &LockCustom, lit: Option<&BTreeSet<String>>) -> Part {
    let displays = lock_displays();
    let main = main_of(&displays, lit);
    let is_main = |name: &str| main.is_none_or(|main| main == name);
    let kept = custom.displays.get(display).copied().unwrap_or_default();
    let shown = match custom.shown_on(display) {
        LockDisplay::Clock | LockDisplay::Wallpaper if is_main(display) => LockDisplay::LikeMain,
        shown => shown,
    };
    let index_in = |span: &[String]| {
        let index = span.iter().position(|name| name == display);
        index.unwrap_or_default()
    };
    let span = custom.player_span(display);
    let colored = custom.song_backdrop_span(display);
    Part {
        shown,
        signs_in: signs_in(display, main, kept, shown),
        main: displays.first().cloned(),
        screens: span.iter().map(|name| points_of(name)).collect(),
        index: index_in(&span),
        player_signs_in: span.first().is_none_or(|first| is_main(first)),
        backdrop: (!colored.is_empty()).then(|| (index_in(&colored), colored.len())),
    }
}

fn points_of(display: &str) -> Option<Size2D> {
    let (connector, offer) = config::offers()
        .into_iter()
        .find(|(connector, offer)| offer.identity == display || connector == display)?;
    let chosen = config::Displays::load().scale_of(&offer.identity, &connector);
    let scale = chosen.unwrap_or(offer.automatic_scale) as f32;
    let (width, height) = (offer.width as f32 / scale, offer.height as f32 / scale);
    Some(match offer.rotation % 180 {
        0 => Size2D::new(width, height),
        _ => Size2D::new(height, width),
    })
}

fn use_part(
    display: &str,
    custom: &LockCustom,
    lit: Option<State<BTreeSet<String>>>,
) -> Memo<Part> {
    let display = use_reactive(&display.to_owned());
    let kept = use_reactive(&(custom.displays.clone(), custom.player.tinted));
    use_memo(move || {
        let (displays, tinted) = kept.read().clone();
        let custom = LockCustom {
            displays,
            player: LockPlayer {
                tinted,
                ..LockPlayer::default()
            },
            ..LockCustom::default()
        };
        let lit = lit.map(|lit| lit.read().clone());
        part_of(&display.read(), &custom, lit.as_ref())
    })
}

fn on_desktop(main: Option<&String>) -> Vec<Widget> {
    let widgets = Widgets::load();
    main.filter(|_| widgets.on_desktop)
        .map_or(Vec::new(), |main| placed_on(&widgets, main))
}

fn written(date: LockDate) -> Option<String> {
    let today = CivilDate::today();
    let weekday: u32 = today.weekday_from_monday() + 1;
    let (month, day) = (today.month, today.day);
    match date {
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
        LockDate::Hidden => None,
    }
}

fn between(closed: Placed, open: &Placed, opened: f32, clock_width: &dyn Fn(f32) -> f32) -> Placed {
    let moved = |from: Area, to: Option<Area>| to.map_or(from, |to| from.lerp(to, opened));
    let widgets = |from: Vec<Option<Area>>, to: &[Option<Area>]| {
        let both = from.into_iter().zip(to);
        both.map(|(from, to)| Some(moved(from?, *to))).collect()
    };
    let clock = closed.clock.zip(open.clock).map(|(from, to)| {
        let mix = |from: f32, to: f32| from + (to - from) * opened;
        let height = mix(from.height, to.height);
        let stretch = mix(from.stretch, to.stretch);
        let area = from.area.lerp(to.area, opened);
        let width = clock_width(stretch) * height;
        PlacedClock {
            area: at(
                area.center().x - width / 2.0,
                area.min_y(),
                width,
                height * stretch,
            ),
            height,
            stretch,
        }
    });
    Placed {
        date: closed.date.map(|date| moved(date, open.date)),
        clock,
        row: closed.row.map(|row| moved(row, open.row)),
        row_widgets: widgets(closed.row_widgets, &open.row_widgets),
        loose: widgets(closed.loose, &open.loose),
        desktop: widgets(closed.desktop, &open.desktop),
        ..closed
    }
}

fn widget_areas(placed: &Placed) -> impl Iterator<Item = Option<Area>> {
    let set_by_user = placed.row_widgets.iter().chain(&placed.loose);
    set_by_user.chain(&placed.desktop).copied()
}

fn takes_presses(widget: &Widget) -> bool {
    let plays_music = matches!(
        widget.kind,
        WidgetKind::NowPlaying | WidgetKind::Vinyl | WidgetKind::Cover
    );
    plays_music && !widget.size.is_accessory()
}

fn watch_or_sample(sender: UnboundedSender<Feed<Playing>>) {
    mpris::watch_with(true, move |shown| {
        let shown = match shown {
            Feed::Ready(_) => shown,
            _ => Feed::Ready(Playing {
                player: String::new(),
                title: tr!("lock-sample-title").to_owned(),
                subtitle: tr!("lock-sample-artist").to_owned(),
                artwork: None,
                playing: true,
                rate: 1.0,
                position: Duration::from_secs(83),
                length: Duration::from_secs(214),
                read_at: Instant::now(),
            }),
        };
        sender.unbounded_send(shown).is_ok()
    });
}

impl Component for Scene {
    fn render(&self) -> impl IntoElement {
        let edited = self.edited;
        let shapes = use_provide_context(|| Shapes::new(self.glass.clone()));
        let sign_in =
            use_hook(|| try_consume_context::<SignIn>().unwrap_or_else(SignIn::drawn_only));
        let screen = *Platform::get().current_window().root_size.read();
        let growth = screen.height / LOCK_REFERENCE_HEIGHT;
        let custom = self.settings.shown_custom();
        let lit = edited.is_none().then_some(sign_in.lit);
        let part = use_part(&self.display, &custom, lit).read().clone();
        let extras = use_extras(&self.settings, edited.is_some());
        let clock = use_clock();
        let full_day = use_hook(|| MenuBar::load().clock_24_hour);
        let desktop = use_hook(|| on_desktop(part.main.as_ref()));
        let time_is_over = use_memo(move || {
            clock.read();
            edited.is_none() && no_time_left()
        });
        let beside_width = use_state(|| 0.0);
        let banners = use_state(Vec::<Area>::new);
        let (playing, alerted) = (use_live(), use_live());
        use_hook(move || match edited {
            Some(_) => {
                playing.start(watch_or_sample);
                alerted.start(alerts::sample);
            }
            None => {
                playing.start(mpris::watch);
                alerted.start(alerts::watch);
            }
        });
        let plays = matches!(&*playing.feed.read(), Feed::Ready(_));

        let has_player = plays && part.shown.plays();
        let whole = matches!(part.shown, LockDisplay::LikeMain | LockDisplay::OverSong);
        let mut custom = match whole {
            true => custom,
            false => custom.only_clock(),
        };
        if !part.signs_in {
            custom.song = SongPlace::Hidden;
        }
        let settings = LockScreen {
            show_large_clock: self.settings.show_large_clock && !has_player,
            ..(*self.settings).clone()
        };
        let digits = Digits::of(&settings);
        custom.clock_stretch = digits.stretch;
        let message = foot::message(&settings, *time_is_over.read());
        let message_lines = message.as_deref().map_or(0, lock_layout::message_lines);

        let date_font = LOCK_DATE_FONT.scaled(growth);
        let tracking = LOCK_DATE_TRACKING * growth;
        let written = written(custom.date);
        let written_width = written.as_ref().map_or(0.0, |written| {
            let weight = FontWeight::from(i32::from(date_font.weight));
            let width = measure_text_weight(written, date_font.size as f32, weight);
            width + tracking * written.chars().count() as f32
        });
        let beside = match custom.beside_date {
            BesideDate::Nothing => 0.0,
            _ => *beside_width.read(),
        };
        let beside_gap = match written.is_some() && beside > 0.0 {
            true => LOCK_BESIDE_GAP * growth,
            false => 0.0,
        };

        let now = (*clock.read()).map(|(hour, minute)| time(hour, minute, full_day));
        let now = now.unwrap_or_default();
        let clock_width = |stretch: f32| digits.stretched(stretch).width(&now);
        let desktop: &[Widget] = match custom.desktop_widgets {
            true => &desktop,
            false => &[],
        };
        let placed_when = |song_open: bool| {
            place(&lock_layout::Scene {
                screen,
                settings: &settings,
                custom: &custom,
                clock_width: &clock_width,
                date_width: written_width + beside_gap + beside,
                message_lines,
                signs_in: part.signs_in,
                song_plays: plays,
                song_open,
                desktop_widgets: desktop,
            })
        };
        let closed = placed_when(false);
        let song_open = *sign_in.song_open.read() && closed.song.is_some();
        let opened = use_animated(f32::from(u8::from(song_open)), REFLOW).clamp(0.0, 1.0);
        let open = (song_open || opened > 0.0).then(|| placed_when(true));
        let song = match (&open, song_open) {
            (Some(open), true) => open.song,
            _ => closed.song,
        };
        let mut placed = match &open {
            Some(open) => between(closed, open, opened, &clock_width),
            None => closed,
        };
        if part.shown == LockDisplay::Wallpaper {
            placed = Placed::default();
        }
        placed.song = song;

        let screens: Vec<Size2D> = match part.screens.is_empty() {
            true => vec![screen],
            false => {
                let others = part.screens.iter().enumerate();
                let others = others.map(|(index, size)| size.filter(|_| index != part.index));
                others.map(|size| size.unwrap_or(screen)).collect()
            }
        };
        let left: f32 = screens[..part.index].iter().map(|size| size.width).sum();
        let player = has_player.then(|| {
            let signs_in = part.player_signs_in;
            place_player(&custom, &screens, &settings, message_lines, signs_in)
        });

        let held = edited.and_then(|edited| *edited.held.read());
        if let Some(mut edited) = edited {
            edited.placed.set_if_modified(placed.clone());
            edited.player.set_if_modified(player.clone());
        }

        let backdrop = match part.backdrop.filter(|_| plays) {
            Some(shared) => Some((shared, 1.0)),
            None => (custom.song_tints && opened > 0.0).then_some(((0, 1), opened)),
        };
        let over_song = backdrop.is_some();
        let through_glass = self.glass.is_some() && !over_song;
        let is_glass = through_glass && !custom.clock_solid;
        let [date_ink, time_ink] = match is_glass && custom.clock_color.is_none() {
            true => [MASK; 2],
            false => inks(&custom),
        };

        let fades: Vec<f32> = match &open {
            Some(open) => widget_areas(open)
                .map(|area| if area.is_some() { 1.0 } else { 1.0 - opened })
                .collect(),
            None => vec![1.0; widget_areas(&placed).count()],
        };
        let widgets = custom.row.iter().chain(&custom.loose).chain(desktop);
        let widgets: Vec<(usize, Widget, Area, f32)> = widgets
            .zip(widget_areas(&placed))
            .zip(fades)
            .enumerate()
            .filter(|(index, (_, fade))| Some(*index) != held && *fade > 0.0)
            .filter_map(|(index, ((widget, area), fade))| Some((index, *widget, area?, fade)))
            .collect();
        let crowd: Vec<Area> = widgets.iter().map(|&(_, _, area, _)| area).collect();
        let banners_shown = banners.read();
        let widgets: Vec<_> = widgets
            .into_iter()
            .filter(|(_, _, area, _)| !banners_shown.iter().any(|banner| banner.intersects(area)))
            .collect();

        let room = LOCK_CLEARANCE / 2.0;
        let date = placed
            .date
            .map(|date| (date.inflate(room, 0.0), LOCK_DATE_RADIUS));
        let time_area = placed.clock.map(|clock| clock.area.inflate(room, room));
        let accessories = widgets
            .iter()
            .filter(|(_, widget, ..)| widget.size.is_accessory());
        let masked = date
            .into_iter()
            .chain(time_area.map(|area| (area, LOCK_CLOCK_RADIUS)))
            .chain(accessories.map(|&(_, _, area, _)| (area, LOCK_DATE_RADIUS)))
            .filter(|_| is_glass);
        let covered = edited.map_or_else(Default::default, |edited| *edited.covered.read());
        shapes.mask(masked, covered);

        let look = resolved_with(styled(custom.widget_style));
        let glass_matches = look.scheme.is_dark() == resolved().scheme.is_dark();
        let see_through = widgets.iter().filter(|(_, widget, _, fade)| {
            let glass = !widget.size.is_accessory() && glass_matches && *fade > 0.5;
            glass && glass_under(widget.kind, 0.0, &look).is_some()
        });
        shapes.place_cards(see_through.map(|&(index, _, area, _)| (index, (area, WIDGET_RADIUS))));

        let taken = [placed.date, placed.foot, song.map(|(area, _)| area)]
            .into_iter()
            .chain([placed.clock.map(|clock| clock.area)])
            .chain([placed.user.map(|(user, _)| user)])
            .flatten()
            .chain(crowd.iter().filter(|_| edited.is_some()).copied())
            .chain(player.iter().flat_map(|player| {
                let pieces = [player.art, player.facts].into_iter();
                let pieces = pieces.filter(|(index, _)| *index == part.index);
                let waveform = custom.player.wide_waveform.then_some(player.waveform);
                let waveform = waveform.map(|area| area.translate(Vector2D::new(-left, 0.0)));
                pieces.map(|(_, area)| area).chain(waveform)
            }))
            .collect();
        let centered_below = custom
            .center_notifications
            .then(|| placed.clock.map(|clock| clock.area.max_y()));

        let all = at(0.0, 0.0, screen.width, screen.height);
        let date_shows = placed.clock.is_some()
            && (written.is_some() || custom.beside_date != BesideDate::Nothing);
        let typed = sign_in.clone();
        let mut song_opens = sign_in.song_open;
        rect()
            .expanded()
            .interactive(edited.is_none())
            .maybe(edited.is_none(), |scene| {
                scene
                    .on_global_key_down(move |event: Event<KeyboardEventData>| {
                        typed.type_key(&event);
                    })
                    .on_pointer_press(move |event: Event<PointerEventData>| {
                        let pressed = event.global_location().to_f32();
                        if song_open && song.is_some_and(|(area, _)| !area.contains(pressed)) {
                            song_opens.set(false);
                        }
                    })
            })
            .maybe_child(backdrop.map(|((index, count), shown)| {
                put(all)
                    .layer(BEHIND_ALL)
                    .opacity(shown)
                    .child(SongBackdrop {
                        live: playing,
                        index,
                        count,
                    })
            }))
            .maybe_child(player.map(|placed| {
                put(all).child(Player {
                    live: playing,
                    look: custom.player.clone(),
                    placed,
                    index: part.index,
                    left,
                })
            }))
            .maybe_child(date_shows.then(|| {
                let line = placed.date.unwrap_or_default();
                let shows_beside = custom.beside_date != BesideDate::Nothing;
                rect()
                    .position(
                        Position::new_absolute()
                            .left(line.min_x())
                            .top(line.min_y()),
                    )
                    .opacity(f32::from(u8::from(placed.date.is_some())))
                    .interactive(false)
                    .direction(Direction::Horizontal)
                    .maybe_child(
                        written.map(|written| {
                            text(written, date_font, date_ink).letter_spacing(tracking)
                        }),
                    )
                    .child(rect().width(Size::px(beside_gap)))
                    .maybe_child(shows_beside.then(|| {
                        let mut beside_width = beside_width;
                        rect()
                            .on_sized(move |event: Event<SizedEventData>| {
                                beside_width.set_if_modified(event.area.width());
                            })
                            .child(Beside {
                                shown: custom.beside_date,
                                font: date_font,
                                ink: date_ink,
                                hides_personal: custom.hide_personal,
                            })
                    }))
            }))
            .maybe_child(placed.clock.filter(|_| !now.is_empty()).map(|clock| {
                let digits = digits.stretched(clock.stretch);
                put(clock.area).child(large_numerals(&now, &digits, clock.height, time_ink))
            }))
            .child(
                put(all).children(widgets.into_iter().map(|(index, widget, area, fade)| {
                    let shown = face(widget, date_ink, &custom, false, over_song);
                    put(area)
                        .key(index)
                        .opacity(fade)
                        .interactive(takes_presses(&widget))
                        .child(shown)
                        .into_element()
                })),
            )
            .maybe_child(placed.user.map(|(area, scale)| {
                let name = settings.show_user.then_some(self.account.as_str());
                user_block(area, scale, name, extras, sign_in.clone())
            }))
            .maybe_child(placed.foot.map(|area| {
                put(area).child(Foot {
                    message,
                    shows_power: settings.show_power_buttons,
                    works: edited.is_none(),
                    extras,
                })
            }))
            .maybe_child(
                (part.shown != LockDisplay::Wallpaper).then_some(status::StatusBar {
                    playing: (custom.song == SongPlace::TopRight).then_some(playing),
                    over_song,
                }),
            )
            .maybe_child(song.map(|(area, scale)| {
                put(all).layer(OVER_WIDGETS).child(Song {
                    live: playing,
                    area,
                    scale,
                    open: sign_in.song_open,
                    vinyl: custom.song_vinyl,
                    over_song,
                })
            }))
            .maybe_child((part.shown != LockDisplay::Wallpaper).then(|| {
                put(all).child(alerts::Banners {
                    live: alerted,
                    screen,
                    centered_below,
                    taken,
                    widgets: crowd,
                    shown_at: banners,
                    over_song,
                })
            }))
    }
}

pub(super) fn face(
    widget: Widget,
    ink: Rgba,
    custom: &LockCustom,
    previewed: bool,
    solid: bool,
) -> Element {
    let hides_personal = custom.hide_personal;
    match widget.size.is_accessory() {
        true => Accessory {
            widget,
            ink,
            hides_personal,
        }
        .into_element(),
        false => WidgetView {
            widget,
            dimmed: 0.0,
            previewed,
            look: custom.widget_style,
            hides_personal,
            solid,
        }
        .into_element(),
    }
}

fn user_block(
    area: Area,
    scale: f32,
    name: Option<&str>,
    extras: State<Extras>,
    sign_in: SignIn,
) -> Rect {
    let width = LOCK_FOOT_WIDTH * scale;
    let gap = |height: f32| rect().height(Size::px(height * scale));
    let left = area.center().x - width / 2.0;
    put(at(left, area.min_y(), width, area.height()))
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .maybe_child(name.map(|name| {
            let picture = extras.read().picture.clone();
            rect()
                .cross_align(Alignment::Center)
                .child(portrait(picture, name, LOCK_PICTURE * scale))
                .child(gap(LOCK_PICTURE_GAP))
                .child(text(name.to_owned(), LOCK_NAME_FONT.scaled(scale), INK))
                .child(gap(LOCK_NAME_GAP))
        }))
        .child(Field { sign_in, scale })
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::WidgetSize;

    #[test]
    fn a_lit_display_always_has_the_password_field() {
        let displays = ["A", "B"].map(str::to_owned);
        let lit = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        let signs = |display: &str, names: &[&str]| {
            let main = main_of(&displays, Some(&lit(names)));
            signs_in(display, main, LockDisplay::Player, LockDisplay::Player)
        };
        assert!(signs("A", &["A", "B"]) && !signs("B", &["A", "B"]));
        assert!(signs("B", &["B"]));
        assert!(signs("C", &["C"]));
    }

    #[test]
    fn while_the_song_opens_each_piece_is_part_of_the_way_and_what_the_open_song_hides_stays() {
        let clock = |left: f32, height: f32, stretch: f32| PlacedClock {
            area: at(left, 0.0, stretch * height, height * stretch),
            height,
            stretch,
        };
        let closed = Placed {
            date: Some(at(0.0, 0.0, 10.0, 10.0)),
            clock: Some(clock(100.0, 100.0, 1.0)),
            row_widgets: vec![
                Some(at(0.0, 100.0, 10.0, 10.0)),
                Some(at(20.0, 100.0, 10.0, 10.0)),
            ],
            ..Placed::default()
        };
        let open = Placed {
            date: Some(at(0.0, 20.0, 10.0, 10.0)),
            clock: Some(clock(200.0, 50.0, 2.0)),
            row_widgets: vec![Some(at(0.0, 300.0, 10.0, 10.0)), None],
            ..Placed::default()
        };
        let opened = |by: f32| between(closed.clone(), &open, by, &|stretch| stretch);
        assert_eq!(opened(0.0), closed);
        assert_eq!(opened(1.0).clock, open.clock);
        let halfway = opened(0.5);
        assert_eq!(halfway.date, Some(at(0.0, 10.0, 10.0, 10.0)));
        assert_eq!(
            halfway.row_widgets,
            [Some(at(0.0, 200.0, 10.0, 10.0)), closed.row_widgets[1]]
        );
        let narrowed = PlacedClock {
            area: at(143.75, 0.0, 112.5, 112.5),
            height: 75.0,
            stretch: 1.5,
        };
        assert_eq!(halfway.clock, Some(narrowed));
    }

    #[test]
    fn only_the_music_takes_presses_behind_the_lock() {
        let presses = |kind| takes_presses(&Widget::new(kind, WidgetSize::Small));
        let taking = [WidgetKind::NowPlaying, WidgetKind::Vinyl, WidgetKind::Cover];
        let idle = [
            WidgetKind::Shortcuts,
            WidgetKind::Reminders,
            WidgetKind::Notes,
            WidgetKind::News,
            WidgetKind::Photos,
            WidgetKind::UpNext,
            WidgetKind::Contact,
        ];
        assert!(taking.into_iter().all(presses) && !idle.into_iter().any(presses));
        let accessory = Widget::new(WidgetKind::NowPlaying, WidgetSize::Rectangle);
        assert!(!takes_presses(&accessory));
    }
}
