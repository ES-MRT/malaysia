use bk::animation::use_animated;
use bk::app::Shortcut;
use bk::canvas::Canvas;
use bk::gesture::{Attachable, DragGesture, DragValue, TapGesture};
use bk::interaction::use_interaction;
use bk::modifiers::ViewModifiers;
use bk::prelude::*;
use bk::style::continuous_corner;
use bk::theme::resolved;
use config::{Widget, WidgetKind, WidgetSize};
use ctdesign::{HAIRLINE, SWITCH};
use design::{
    CONTROL_CENTER_LABEL_GAP, CONTROL_CENTER_REFLOW_MS, CONTROLS_GALLERY_GAP,
    CONTROLS_GALLERY_INSET, CONTROLS_GALLERY_SIDEBAR, LOCK_CELL, LOCK_EDITOR_CLEARANCE,
    LOCK_EDITOR_FIELD_DARK, LOCK_EDITOR_FIELD_LIGHT, LOCK_EDITOR_GRIP, LOCK_EDITOR_HOME_REACH,
    LOCK_EDITOR_LEAST_HEIGHT, LOCK_EDITOR_NUDGE, LOCK_EDITOR_SAMPLE_DARK, LOCK_EDITOR_SAMPLE_LIGHT,
    LOCK_EDITOR_SAMPLE_SCALE, LOCK_EDITOR_SONG_HEIGHT, LOCK_EDITOR_TAB, LOCK_EDITOR_TINTS,
    LOCK_TIME_INK, WIDGET_GALLERY_BLUR, WIDGET_GALLERY_CORNER, WIDGET_GALLERY_HEIGHT,
    WIDGET_GALLERY_PREVIEW_GAP, WIDGET_GALLERY_VEIL_DARK, WIDGET_GALLERY_VEIL_LIGHT,
    WIDGET_GALLERY_WIDTH, WIDGET_GAP, WIDGET_SUGGESTION_SCALE,
};
use services::lock_layout::{Placed, at, collide, put};
use torin::prelude::{Area, Content, Gaps, Point2D, Position};

use super::super::{outline, scene::face};
use super::handles::{Piece, toward};
use super::pages::{ClockPage, ShownPage, SongPage, WallpaperPage, WidgetsPage};
use super::plan::{contains, is_record};
use super::{Page, Stage};
use crate::localize::tr;
use crate::shared::base::layer::StripHandle;
use crate::shared::cards::{points, size_title, title};
use crate::shared::edit::{App as WidgetsApp, badge, gallery_row, tile_row};
use crate::shared::look::colors::{GREEN, tint};
use crate::shared::look::veil::{blur_beneath, veil_of};

const OPTIONS: [(Page, Symbol); 5] = [
    (Page::Clock, Symbol::Clock),
    (Page::Wallpaper, Symbol::Photo),
    (Page::Shown, Symbol::LockScreen),
    (Page::Widgets, Symbol::Appearance),
    (Page::Song, Symbol::MusicNote),
];

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Clock => tr!("lock-edit-page-clock"),
            Page::Wallpaper => tr!("lock-edit-page-wallpaper"),
            Page::Shown => tr!("lock-edit-page-shown"),
            Page::Widgets => tr!("lock-edit-page-widgets"),
            Page::Song => tr!("lock-edit-page-song"),
            Page::All => tr!("widgets-suggestions"),
            Page::Of(app) => app.title(),
        }
    }

    fn lists_widgets(self) -> bool {
        matches!(self, Page::All | Page::Of(_))
    }
}

fn offers() -> impl Iterator<Item = (WidgetKind, WidgetSize)> {
    WidgetKind::ALL.into_iter().flat_map(|kind| {
        let loose: &[WidgetSize] = match kind {
            WidgetKind::Forecast | WidgetKind::Calendar => &[WidgetSize::Small],
            record if is_record(record) => record.sizes(),
            _ => &[],
        };
        let sizes = loose.iter().chain(kind.lock_sizes());
        sizes.map(move |size| (kind, *size))
    })
}

fn kept(placed: &Placed, chosen: Option<Piece>) -> Option<Area> {
    let chosen = chosen.and_then(|piece| piece.area(placed));
    chosen.or(placed.clock.map(|clock| clock.area))
}

fn home(screen: Size2D, page: Page, kept: Option<Area>) -> Area {
    let height = match page {
        Page::Song => LOCK_EDITOR_SONG_HEIGHT,
        _ => WIDGET_GALLERY_HEIGHT,
    };
    let reach = LOCK_EDITOR_TAB + LOCK_EDITOR_CLEARANCE;
    let free = kept.map(|kept| {
        let under = screen.height - kept.max_y() - reach;
        let over = kept.min_y() - WIDGET_GAP - reach;
        under.max(over).floor()
    });
    let free = free.filter(|free| *free >= LOCK_EDITOR_LEAST_HEIGHT);
    let height = height.min(free.unwrap_or(f32::MAX));
    let height = height.min(screen.height - LOCK_EDITOR_TAB - WIDGET_GAP);
    let width = WIDGET_GALLERY_WIDTH.min(screen.width - 2.0 * WIDGET_GAP);
    let left = (screen.width - width) / 2.0;
    at(left, screen.height - height, width, height)
}

fn with_tab(gallery: Area) -> Area {
    let tab = at(
        gallery.min_x(),
        gallery.min_y() - LOCK_EDITOR_TAB,
        gallery.width(),
        LOCK_EDITOR_TAB,
    );
    tab.union(&gallery)
}

impl Stage {
    fn home(self) -> Area {
        let kept = kept(&self.placed.peek(), *self.chosen.peek());
        home(*self.screen.peek(), *self.page.peek(), kept)
    }

    fn covered_at(self, away: (f32, f32), area: &Area) -> bool {
        let gallery = with_tab(self.home()).translate(away.into());
        collide(&gallery, area, LOCK_EDITOR_CLEARANCE)
    }

    pub(super) fn covers(self, area: Area) -> bool {
        self.has_gallery && !*self.lowered.peek() && self.covered_at(*self.away.peek(), &area)
    }

    fn move_gallery(mut self, (x, y): (f32, f32)) {
        let home = self.home();
        let x = x.min(home.min_x() - WIDGET_GAP);
        let x = x.max(WIDGET_GAP - home.min_x());
        let y = y.max(LOCK_EDITOR_TAB + WIDGET_GAP - home.min_y()).min(0.0);
        let returns = x.abs() < LOCK_EDITOR_HOME_REACH && y > -LOCK_EDITOR_HOME_REACH;
        self.desk
            .away
            .set_if_modified(if returns { (0.0, 0.0) } else { (x, y) });
    }

    pub(super) fn step_aside(self, area: Area) {
        if !self.covers(area) {
            return;
        }
        let home = self.home();
        let side = home.min_x() - WIDGET_GAP;
        let top = LOCK_EDITOR_TAB + WIDGET_GAP - home.min_y();
        let places = [
            (0.0, 0.0),
            (side, 0.0),
            (-side, 0.0),
            (0.0, top),
            (side, top),
            (-side, top),
        ];
        if let Some(place) = places
            .into_iter()
            .find(|place| !self.covered_at(*place, &area))
        {
            self.move_gallery(place);
        }
    }

    fn carry_gallery(self, mut start: State<Option<(f32, f32)>>) -> DragGesture {
        DragGesture::new()
            .on_changed(move |value: DragValue| {
                let from = start.peek().unwrap_or(*self.away.peek());
                start.set_if_modified(Some(from));
                let (x, y) = value.translation;
                self.move_gallery((from.0 + x, from.1 + y));
            })
            .on_ended(move |_| start.set(None))
    }
}

pub(super) fn use_backdrop<const N: usize>(strip: &StripHandle, areas: [Area; N]) {
    let shown = match resolved().reduce_transparency {
        true => 0.0,
        false => 1.0,
    };
    use_side_effect_with_deps(&(areas.map(outline), shown), {
        let strip = strip.clone();
        move |(areas, shown)| strip.backdrop(areas, WIDGET_GALLERY_CORNER as u32, *shown)
    });
}

pub(super) fn plate(size: Size2D, content: Rect) -> Rect {
    let veil = veil_of(WIDGET_GALLERY_VEIL_LIGHT, WIDGET_GALLERY_VEIL_DARK);
    let blurred = blur_beneath(WIDGET_GALLERY_CORNER, WIDGET_GALLERY_BLUR);
    rect()
        .child(put(Area::from(size)).child(Canvas::new(0, blurred)))
        .child(
            content
                .layer(2)
                .corner_radius(continuous_corner(WIDGET_GALLERY_CORNER))
                .overflow(Overflow::Clip)
                .background(color(veil)),
        )
}

#[derive(PartialEq)]
pub(super) struct Gallery {
    pub(super) stage: Stage,
    pub(super) strip: StripHandle,
}

impl Component for Gallery {
    fn render(&self) -> impl IntoElement {
        let stage = self.stage;
        let desk = stage.desk;
        let palette = Palette::system();
        let screen = *stage.screen.read();
        let page = *desk.page.read();
        let away = *desk.away.read();
        let held = desk.is_held();
        let lowered = *desk.lowered.read();
        let carried = use_state(|| None);
        let motion = match carried.read().is_some() {
            true => Animation::None,
            false => Animation::Spring {
                duration_ms: CONTROL_CENTER_REFLOW_MS,
                bounce: 0.0,
            },
        };
        let kept = kept(&stage.placed.read(), *desk.chosen.read());
        let home = home(screen, page, kept);
        let top = match (held, lowered) {
            (true, _) => screen.height + LOCK_EDITOR_TAB,
            (_, true) => screen.height,
            _ => home.min_y() + away.1,
        };
        let left = use_animated(home.min_x() + away.0, motion);
        let top = use_animated(top, motion);
        let sunk = if away.1 < 0.0 {
            0.0
        } else {
            WIDGET_GALLERY_CORNER
        };
        let height = use_animated(home.height(), motion);
        let area = at(left, top, home.width(), height + sunk);
        let tab_width = use_state(|| 0.0);
        let tab = at(
            area.center().x - *tab_width.read() / 2.0,
            area.min_y() - LOCK_EDITOR_TAB,
            *tab_width.read(),
            LOCK_EDITOR_TAB,
        );
        let joined = tab.height() + WIDGET_GALLERY_CORNER;
        let joined = at(tab.min_x(), tab.min_y(), tab.width(), joined);
        use_backdrop(&self.strip, [area, joined]);
        let mut covered = stage.covered;
        use_side_effect_with_deps(&[area, tab], move |areas| {
            covered.set_if_modified(*areas);
        });
        use_side_effect_with_deps(&(page, home), move |(page, _)| {
            let away = *stage.away.peek();
            stage.move_gallery(away);
            let song = stage.placed.peek().song.filter(|_| *page == Page::Song);
            if let Some((song, _)) = song {
                stage.step_aside(song);
            }
        });
        let mut listed = desk.page;
        use_side_effect_with_deps(&desk.query.read().clone(), move |query| {
            let lists = listed.peek().lists_widgets();
            if !query.is_empty() && !lists {
                listed.set(Page::All);
            }
        });
        let options = OPTIONS
            .iter()
            .zip(LOCK_EDITOR_TINTS)
            .map(|(&(page, symbol), tint)| {
                SidebarItem::new(page.title())
                    .symbol_tile(symbol, tint)
                    .tag(desk.page, page)
                    .style(tile_row)
                    .into_element()
            });
        let all = SidebarItem::new(tr!("widgets-all"))
            .symbol(Symbol::SquareGrid)
            .tag(desk.page, Page::All)
            .style(|style| SidebarItemStyle {
                symbol: style.label.clone(),
                ..gallery_row(style)
            });
        let has_widgets = |app: &WidgetsApp| offers().any(|(kind, _)| WidgetsApp::of(kind) == *app);
        let apps = WidgetsApp::ALL.into_iter().filter(has_widgets).map(|app| {
            SidebarItem::new(app.title())
                .image(Image::data(app.icon()))
                .tag(desk.page, Page::Of(app))
                .style(tile_row)
                .into_element()
        });
        let line = || rect().background(color(palette.separator));
        let rows = options
            .chain([
                rect()
                    .width(Size::fill())
                    .padding(CONTROLS_GALLERY_GAP)
                    .child(line().width(Size::fill()).height(Size::px(HAIRLINE)))
                    .into_element(),
                all.into_element(),
            ])
            .chain(apps);
        let sidebar = rect()
            .width(Size::px(CONTROLS_GALLERY_SIDEBAR))
            .height(Size::fill())
            .padding(CONTROLS_GALLERY_INSET)
            .spacing(CONTROLS_GALLERY_GAP)
            .content(Content::flex())
            .child(
                SearchField::new(desk.query, tr!("widgets-search")).style(|style| {
                    SearchFieldStyle {
                        background: StateValue::new(ShapeStyle::Color(veil_of(
                            LOCK_EDITOR_FIELD_LIGHT,
                            LOCK_EDITOR_FIELD_DARK,
                        ))),
                        ..style
                    }
                }),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::flex(1.0))
                    .child(ScrollView::new().children(rows)),
            );
        let content = match page {
            Page::Clock => ClockPage { desk }.into_element(),
            Page::Wallpaper => WallpaperPage { desk }.into_element(),
            Page::Shown => ShownPage { desk }.into_element(),
            Page::Widgets => WidgetsPage { desk }.into_element(),
            Page::Song => SongPage { desk }.into_element(),
            Page::All | Page::Of(_) => Offers { stage, page }.into_element(),
        };
        let shown = rect()
            .width(Size::fill())
            .padding(CONTROLS_GALLERY_INSET)
            .spacing(WIDGET_GAP)
            .child(text(page.title(), TITLE_3, palette.label))
            .child(content);
        let all_fit = stage.placed.read().loose.iter().all(Option::is_some);
        let hint = match (*desk.failed.read(), all_fit) {
            (true, _) => tr!("lock-edit-failed"),
            (_, false) => tr!("lock-edit-no-room"),
            _ => tr!("lock-edit-hint"),
        };
        let footer = rect()
            .width(Size::fill())
            .padding(CONTROLS_GALLERY_INSET)
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(WIDGET_GAP)
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .gesture(stage.carry_gallery(carried))
                    .child(text(hint, HEADLINE, palette.label).max_lines(3)),
            )
            .child(
                Button::new(tr!("cancel"))
                    .size(ControlSize::Large)
                    .on_press(move |_| desk.cancel()),
            )
            .child(
                Button::new(tr!("cc-done"))
                    .size(ControlSize::Large)
                    .style(ButtonStyle::glass_prominent)
                    .keyboard_shortcut(Shortcut::DEFAULT_ACTION)
                    .on_press(move |_| desk.finish()),
            );
        let panel = rect()
            .width(Size::px(area.width()))
            .height(Size::px(area.height()))
            .padding(Gaps::new(0.0, 0.0, sunk, 0.0))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .child(sidebar)
            .child(line().width(Size::px(HAIRLINE)).height(Size::fill()))
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::flex())
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::flex(1.0))
                            .child(ScrollView::new().child(shown)),
                    )
                    .child(line().width(Size::fill()).height(Size::px(HAIRLINE)))
                    .child(footer),
            );
        rect()
            .position(
                Position::new_absolute()
                    .left(area.min_x())
                    .top(area.min_y() - LOCK_EDITOR_TAB),
            )
            .width(Size::px(area.width()))
            .layer(Layer::OverlayLevel(2))
            .child(
                put(at(tab.min_x() - left, 0.0, tab.width(), tab.height()))
                    .overflow(Overflow::Clip)
                    .child(
                        put(at(0.0, 0.0, tab.width(), 2.0 * tab.height())).child(Canvas::new(
                            0,
                            blur_beneath(tab.height() / 2.0, WIDGET_GALLERY_BLUR),
                        )),
                    ),
            )
            .child(rect().width(Size::fill()).layer(2).child(Tab {
                stage,
                carried,
                width: tab_width,
            }))
            .child(plate(area.size, panel))
    }
}

#[derive(PartialEq)]
struct Tab {
    stage: Stage,
    carried: State<Option<(f32, f32)>>,
    width: State<f32>,
}

impl Component for Tab {
    fn render(&self) -> impl IntoElement {
        let stage = self.stage;
        let (mut lowered, mut tab_width) = (stage.lowered, self.width);
        let is_lowered = *lowered.read();
        let interaction = use_interaction();
        let palette = Palette::system();
        let [width, height] = LOCK_EDITOR_GRIP;
        let homeward = TapGesture::new()
            .count(2)
            .on_ended(move |_| stage.move_gallery((0.0, 0.0)));
        let keys = move |event: Event<KeyboardEventData>| {
            let [_, step] = LOCK_EDITOR_NUDGE;
            let (x, y) = *stage.away.peek();
            stage.move_gallery(match (toward(&event.key), &event.key) {
                (Some((right, down)), _) => (x + right * step, y + down * step),
                (_, Key::Named(NamedKey::Home)) => (0.0, 0.0),
                _ => return,
            });
            event.prevent_default();
        };
        let bar = rect()
            .width(Size::px(width))
            .height(Size::px(height))
            .corner_radius(height / 2.0)
            .background(color(palette.tertiary_label));
        let grip = interaction
            .attach(rect(), !is_lowered)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(tr!("lock-edit-move-menu"))
            .height(Size::fill())
            .on_key_down(keys)
            .child(
                rect()
                    .height(Size::fill())
                    .padding(Gaps::new_symmetric(0.0, WIDGET_GAP))
                    .center()
                    .gesture(stage.carry_gallery(self.carried).exclusively(homeward))
                    .child(bar),
            );
        let radius = LOCK_EDITOR_TAB / 2.0;
        let grip = interaction.focus_ring(grip, radius);
        let name = match is_lowered {
            true => tr!("lock-edit-show-menu"),
            false => tr!("lock-edit-hide-menu"),
        };
        let veil = veil_of(WIDGET_GALLERY_VEIL_LIGHT, WIDGET_GALLERY_VEIL_DARK);
        rect()
            .width(Size::fill())
            .height(Size::px(LOCK_EDITOR_TAB))
            .cross_align(Alignment::Center)
            .child(
                rect()
                    .on_sized(move |event: Event<SizedEventData>| {
                        tab_width.set_if_modified(event.area.width());
                    })
                    .height(Size::fill())
                    .direction(Direction::Horizontal)
                    .cross_align(Alignment::Center)
                    .corner_radius((radius, 0.0))
                    .background(color(veil))
                    .padding(Gaps::new_symmetric(0.0, CONTROLS_GALLERY_GAP))
                    .maybe_child((!is_lowered).then_some(grip))
                    .child(
                        Button::system_image(
                            name,
                            match is_lowered {
                                true => Symbol::ChevronUp,
                                false => Symbol::ChevronDown,
                            },
                        )
                        .style(ButtonStyle::borderless)
                        .on_press(move |_| lowered.set(!is_lowered)),
                    ),
            )
    }
}

#[derive(PartialEq)]
struct Offers {
    stage: Stage,
    page: Page,
}

impl Component for Offers {
    fn render(&self) -> impl IntoElement {
        let (stage, page) = (self.stage, self.page);
        let wanted = stage.query.read().to_lowercase();
        let offers: Vec<Element> = offers()
            .filter(|(kind, _)| {
                let app = WidgetsApp::of(*kind);
                let names = [app.title(), title(*kind)];
                (page == Page::All || page == Page::Of(app))
                    && names
                        .iter()
                        .any(|name| name.to_lowercase().contains(&wanted))
            })
            .map(|(kind, size)| {
                let widget = Widget::new(kind, size);
                Offer { stage, widget }.into_element()
            })
            .collect();
        if offers.is_empty() {
            let ink = Palette::system().secondary_label;
            return rect().child(text(tr!("lock-edit-no-widgets"), BODY, ink));
        }
        rect()
            .width(Size::fill())
            .direction(Direction::Horizontal)
            .content(Content::wrap_spacing(WIDGET_GALLERY_PREVIEW_GAP))
            .spacing(WIDGET_GALLERY_PREVIEW_GAP)
            .children(offers)
    }
}

#[derive(PartialEq)]
struct Offer {
    stage: Stage,
    widget: Widget,
}

impl Component for Offer {
    fn render_key(&self) -> DiffKey {
        Piece::of(self.widget).key()
    }

    fn render(&self) -> impl IntoElement {
        let (stage, widget) = (self.stage, self.widget);
        let interaction = use_interaction();
        let mut hovered = use_state(|| false);
        let mut frame = use_state(Area::default);
        let small = widget.size.is_accessory();
        let scale = if small { 1.0 } else { WIDGET_SUGGESTION_SCALE };
        let whole = points(widget.size);
        let shown = whole * scale;
        let custom = stage.draft.read().custom.clone();
        let taken = !stage.is_held() && contains(&custom, &widget);
        let drag = stage.drag(
            move |held, by| {
                let from = frame.peek().center() - whole.to_vector() / 2.0;
                stage.carry_widget(widget, from, held, by);
            },
            |_| {},
        );
        let tap = TapGesture::new().on_ended(move |_| stage.add(widget));
        let radius = Piece::of(widget).radius() * scale;
        let [from, to] = match resolved().scheme.is_dark() {
            true => LOCK_EDITOR_SAMPLE_DARK,
            false => LOCK_EDITOR_SAMPLE_LIGHT,
        };
        let sample = LinearGradient::new()
            .angle(135.0)
            .stop((color(from), 0.0))
            .stop((color(to), 100.0));
        let inside = match widget.size {
            WidgetSize::Rectangle => LOCK_EDITOR_SAMPLE_SCALE,
            _ => scale,
        };
        let corner = Point2D::zero() + (shown - whole).to_vector() / 2.0;
        let view = put(Area::new(corner, whole))
            .interactive(false)
            .scale(inside)
            .child(face(widget, LOCK_TIME_INK, &custom, true, false));
        let card = interaction
            .attach(rect(), !taken)
            .a11y_role(AccessibilityRole::Button)
            .a11y_alt(format!(
                "{}, {}",
                title(widget.kind),
                size_title(widget.size)
            ))
            .width(Size::px(shown.width))
            .height(Size::px(shown.height))
            .corner_radius(continuous_corner(radius))
            .maybe(small, |card| card.background(sample))
            .on_sized(move |event: Event<SizedEventData>| frame.set_if_modified(event.area))
            .on_key_down(move |event: Event<KeyboardEventData>| {
                if event.is_press_event() {
                    event.prevent_default();
                    stage.add(widget);
                }
            })
            .child(view)
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::fill())
                    .interactive(!taken)
                    .gesture(drag.exclusively(tap)),
            );
        let add = (*hovered.read() && !taken)
            .then(|| badge(tint(GREEN), Symbol::Plus).layer(1).interactive(false));
        rect()
            .width(Size::px(shown.width.max(LOCK_CELL + 2.0 * WIDGET_GAP)))
            .cross_align(Alignment::Center)
            .spacing(CONTROL_CENTER_LABEL_GAP)
            .maybe(taken, |offer| offer.opacity(SWITCH.disabled_opacity))
            .child(
                rect()
                    .on_pointer_over(move |_| hovered.set_if_modified(true))
                    .on_pointer_out(move |_| hovered.set_if_modified(false))
                    .child(interaction.focus_ring(card, radius))
                    .maybe_child(add),
            )
            .child(
                text(title(widget.kind), CAPTION, Palette::system().label)
                    .width(Size::fill())
                    .text_align(TextAlign::Center)
                    .max_lines(2),
            )
    }
}
