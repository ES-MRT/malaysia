use std::cell::Cell;
use std::rc::Rc;

use bk::menu::measure_text_weight;
use bk::modifiers::StyleModifiers;
use bk::platform::{
    PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupHandle, PopupId, PopupSpec, Popups,
};
use bk::style::text;
use bk::symbol::{Image, Symbol, SymbolRenderingMode, TemplateRenderingMode};
use bk::theme::color;
use bk::transition::ContentTransition;
use ctdesign::{BODY, Font, HEADLINE, MENUBAR_HEIGHT, Rgba};
use design::{
    MENUBAR_BATTERY_ICON, MENUBAR_CAPSULE_FILL, MENUBAR_CAPSULE_HEIGHT, MENUBAR_CAPSULE_MARGIN_X,
    MENUBAR_ITEM_PADDING_X, MENUBAR_MENU_GAP, MENUBAR_STATUS_BLUETOOTH, MENUBAR_STATUS_GLYPH,
    MENUBAR_STATUS_IDLE_INK, MENUBAR_STATUS_ITEM_OPEN_HEIGHT, MENUBAR_STATUS_ITEM_OPEN_OUTSET_X,
    MENUBAR_STATUS_ITEM_WIDTH, MENUBAR_STATUS_SYMBOL, MENUBAR_TRAY_ICON,
};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_util::StreamExt;
use torin::prelude::{Alignment, Area, Direction, Position, Size};

use super::Requests;
use super::keys::{opened_by_keys, use_lit};

pub(crate) type Opened = State<Option<(String, PopupId)>>;
pub(super) type Dismissed = Rc<dyn Fn()>;
pub(super) type Opener = Callback<(Area, Dismissed), Option<PopupId>>;

#[derive(Clone, PartialEq)]
pub(super) enum Glyph {
    Symbol(Symbol),
    Layered(Symbol),
    Idle(Symbol),
    Svg(&'static [u8]),
    Wide(&'static [u8]),
    Bar(Bytes),
    Owned(Bytes, TemplateRenderingMode),
    Pixels(u32, u32, Bytes),
    Battery(Bytes),
}

impl Glyph {
    pub(super) fn image(&self, ink: Rgba, font: Font) -> Image {
        let image = match self {
            Glyph::Symbol(symbol) | Glyph::Idle(symbol) => Image::system(*symbol),
            Glyph::Layered(symbol) => {
                Image::system(*symbol).symbol_rendering_mode(SymbolRenderingMode::Hierarchical)
            }
            Glyph::Svg(svg) | Glyph::Wide(svg) => {
                Image::data(*svg).rendering_mode(TemplateRenderingMode::Template)
            }
            Glyph::Bar(svg) => {
                Image::data(svg.clone()).rendering_mode(TemplateRenderingMode::Template)
            }
            Glyph::Owned(bytes, mode) => Image::data(bytes.clone()).rendering_mode(*mode),
            Glyph::Pixels(width, height, pixels) => Image::rgba(*width, *height, pixels.clone()),
            Glyph::Battery(svg) => Image::data(svg.clone()),
        };
        let ink = match self {
            Glyph::Idle(_) => Rgba {
                a: ink.a * MENUBAR_STATUS_IDLE_INK,
                ..ink
            },
            _ => ink,
        };
        let image = image.font(font).color(ink);
        match self {
            Glyph::Bar(_) => image.size(MENUBAR_STATUS_GLYPH),
            Glyph::Battery(_) => image.frame(MENUBAR_BATTERY_ICON[0], MENUBAR_BATTERY_ICON[1]),
            Glyph::Wide(_) => {
                image.size(MENUBAR_STATUS_ITEM_WIDTH - 2.0 * MENUBAR_STATUS_ITEM_OPEN_OUTSET_X)
            }
            _ => image,
        }
    }

    fn in_bar(&self, ink: Rgba) -> Image {
        let image = self.image(ink, BODY);
        match self {
            Glyph::Symbol(Symbol::Bluetooth) => image.font_size(MENUBAR_STATUS_BLUETOOTH),
            Glyph::Symbol(_) | Glyph::Layered(_) | Glyph::Idle(_) => {
                image.font_size(MENUBAR_STATUS_SYMBOL)
            }
            Glyph::Owned(..) | Glyph::Pixels(..) => image.size(MENUBAR_TRAY_ICON),
            _ => image,
        }
    }
}

#[derive(PartialEq)]
pub(super) struct StatusItem {
    pub(super) id: String,
    pub(super) glyph: Option<Glyph>,
    pub(super) label: Option<String>,
    pub(super) alt: String,
    pub(super) ink: Rgba,
    pub(super) pill: Rgba,
    pub(super) opened: Opened,
    pub(super) switches_on_hover: bool,
    pub(super) summoned: Option<State<Option<String>>>,
    pub(super) capsule: Option<(Element, f32, Rgba)>,
    pub(super) open: Opener,
}

impl Component for StatusItem {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.id)
    }

    fn render(&self) -> impl IntoElement {
        let mut area = use_state(Area::default);
        let opened = self.opened;
        let is_open = opened
            .read()
            .as_ref()
            .is_some_and(|(open, _)| *open == self.id);
        let mut switched_by_hover = use_state(|| false);
        let focus = use_a11y();
        let focused = use_lit(focus);
        let (id, open) = (self.id.clone(), self.open.clone());
        let press = move |_| {
            let shown = opened.peek().clone();
            let switched = std::mem::take(&mut *switched_by_hover.write());
            match shown {
                Some((shown, _)) if shown == id && switched => {}
                Some((shown, popup)) if shown == id => close(opened, popup),
                _ => show(opened, id.clone(), *area.peek(), &open),
            }
        };
        let latest = use_hook(|| Rc::new(Cell::new(None::<Opener>)));
        latest.set(Some(self.open.clone()));
        let (id, summoned) = (self.id.clone(), self.summoned);
        use_side_effect(move || {
            let placed = *area.read();
            if let Some(mut summoned) = summoned
                && summoned.read().as_ref() == Some(&id)
                && placed.height() > 0.0
                && let Some(open) = latest.take()
            {
                show(opened, id.clone(), placed, &open);
                summoned.set(None);
            }
        });
        let (id, open) = (self.id.clone(), self.open.clone());
        let open_by_keys = move || show(opened, id.clone(), *area.peek(), &open);
        let (id, open) = (self.id.clone(), self.open.clone());
        let switches = self.switches_on_hover;
        let enter = move |_| {
            let other_open = opened
                .peek()
                .as_ref()
                .is_some_and(|(shown, _)| *shown != id);
            if switches && other_open {
                show(opened, id.clone(), *area.peek(), &open);
                switched_by_hover.set(true);
            }
        };
        let width = match &self.capsule {
            Some((_, capsule, _)) => capsule_item_width(*capsule),
            None => item_width(self.label.as_deref(), self.glyph.is_some()),
        };
        let capsule = self.capsule.as_ref().map(|(content, capsule, rim)| {
            let (fill, rim, shown) = match is_open {
                true => (
                    self.pill,
                    Rgba::TRANSPARENT,
                    Image::system(Symbol::ChevronUp)
                        .font(HEADLINE)
                        .color(self.ink)
                        .into_element(),
                ),
                false if focused => (self.pill, *rim, content.clone()),
                false => (MENUBAR_CAPSULE_FILL, *rim, content.clone()),
            };
            rect()
                .width(Size::px(*capsule))
                .height(Size::px(MENUBAR_CAPSULE_HEIGHT))
                .corner_radius(MENUBAR_CAPSULE_HEIGHT / 2.0)
                .background(color(fill))
                .border(Border::new().width(ctdesign::HAIRLINE).fill(color(rim)))
                .center()
                .child(shown)
        });
        let pill = ((is_open || focused) && capsule.is_none()).then(|| {
            rect()
                .position(
                    Position::new_absolute()
                        .left(-MENUBAR_STATUS_ITEM_OPEN_OUTSET_X)
                        .top((MENUBAR_HEIGHT as f32 - MENUBAR_STATUS_ITEM_OPEN_HEIGHT) / 2.0),
                )
                .width(Size::px(width + 2.0 * MENUBAR_STATUS_ITEM_OPEN_OUTSET_X))
                .height(Size::px(MENUBAR_STATUS_ITEM_OPEN_HEIGHT))
                .corner_radius(MENUBAR_STATUS_ITEM_OPEN_HEIGHT / 2.0)
                .background(color(self.pill))
        });
        rect()
            .a11y_role(AccessibilityRole::MenuItem)
            .a11y_alt(self.alt.clone())
            .a11y_id(focus)
            .a11y_focusable(true)
            .width(Size::px(width))
            .height(Size::fill())
            .on_sized(move |event: Event<SizedEventData>| area.set_if_modified(event.area))
            .on_all_press(press)
            .on_key_down(opened_by_keys(open_by_keys))
            .on_pointer_enter(enter)
            .maybe_child(pill)
            .maybe_child(capsule)
            .direction(Direction::Horizontal)
            .main_align(Alignment::Center)
            .cross_align(Alignment::Center)
            .maybe_child(self.label.clone().map(|label| text(label, BODY, self.ink)))
            .maybe_child(self.glyph.as_ref().map(|glyph| {
                rect()
                    .width(Size::px(MENUBAR_STATUS_ITEM_WIDTH - MENUBAR_ITEM_PADDING_X))
                    .height(Size::px(MENUBAR_HEIGHT as f32))
                    .center()
                    .child(glyph.in_bar(self.ink))
                    .content_transition(ContentTransition::Opacity)
            }))
    }
}

pub(super) fn capsule_item_width(capsule: f32) -> f32 {
    capsule + 2.0 * MENUBAR_CAPSULE_MARGIN_X
}

pub(super) fn label_width(label: &str, font: Font) -> f32 {
    let weight = FontWeight::from(i32::from(font.weight));
    measure_text_weight(label, font.size as f32, weight).ceil()
}

pub(super) fn item_width(label: Option<&str>, glyph: bool) -> f32 {
    let label = label.map_or(0.0, |label| label_width(label, BODY));
    match (label > 0.0, glyph) {
        (false, _) => MENUBAR_STATUS_ITEM_WIDTH,
        (true, true) => label + MENUBAR_STATUS_ITEM_WIDTH,
        (true, false) => label + 2.0 * MENUBAR_ITEM_PADDING_X,
    }
}

pub(super) fn close(mut opened: Opened, popup: PopupId) {
    Popups::get().close(popup);
    opened.set(None);
}

static CLOSE_REQUESTS: Requests<()> = Requests::new();

pub(super) fn request_close() {
    CLOSE_REQUESTS.send_all(());
}

pub(super) fn use_close_requests(opened: Opened) {
    use_hook(move || {
        spawn(async move {
            let mut requests = CLOSE_REQUESTS.receiver();
            while requests.next().await.is_some() {
                let shown = opened.peek().clone();
                if let Some((_, popup)) = shown {
                    close(opened, popup);
                }
            }
        })
    });
}

pub(super) fn show(mut opened: Opened, id: String, area: Area, open: &Opener) {
    let previous = opened.peek().clone();
    let first = previous.is_none();
    if let Some((_, popup)) = previous {
        Popups::get().close(popup);
    }
    let pending = Rc::new(Cell::new(None::<PopupId>));
    let dismissed: Dismissed = {
        let pending = pending.clone();
        Rc::new(move || {
            let mut opened = opened;
            let current = opened.peek().as_ref().map(|(_, popup)| *popup);
            if current.is_some() && current == pending.get() {
                opened.set(None);
            }
        })
    };
    let popup = open.call((area, dismissed));
    pending.set(popup);
    opened.set(popup.map(|popup| (id, popup)));
    if first && popup.is_some() {
        std::thread::spawn(|| {
            if let Err(error) = crate::notifications::call("Close") {
                eprintln!("Notification Center did not close: {error}");
            }
        });
    }
}

fn spec(area: Area, (width, height): (f32, f32)) -> PopupSpec {
    PopupSpec {
        anchor_rect: (
            area.origin.x.round() as i32,
            area.origin.y.round() as i32,
            area.size.width.round() as u32,
            area.size.height.round() as u32,
        ),
        anchor: PopupAnchor::BottomLeft,
        gravity: PopupGravity::BottomRight,
        offset: (
            -MENUBAR_STATUS_ITEM_OPEN_OUTSET_X.round() as i32,
            MENUBAR_MENU_GAP.round() as i32,
        ),
        size: (width.ceil() as u32, height.ceil() as u32),
        constraint_adjustment: PopupConstraintAdjustment {
            slide_x: true,
            resize_y: true,
            ..PopupConstraintAdjustment::default()
        },
        grab: true,
        ..PopupSpec::default()
    }
}

pub(super) fn panel(
    area: Area,
    size: (f32, f32),
    dismissed: Dismissed,
    content: AppComponent,
    control_center: bool,
) -> PopupId {
    let spec = PopupSpec {
        on_dismissed: Some(dismissed),
        control_center,
        ..spec(area, size)
    };
    let popups = Popups::get();
    match control_center {
        true => popups.open(spec, content),
        false => popups.open_menu_bar_extra(spec, content),
    }
}

pub(super) fn use_fitted(area: Area, size: (f32, f32)) {
    let placed = use_hook(|| Rc::new(Cell::new(size)));
    if placed.get() != size {
        placed.set(size);
        PopupHandle::get().reposition(spec(area, size));
    }
}

pub(super) fn closes_on_escape(event: Event<KeyboardEventData>) {
    if event.key == Key::Named(NamedKey::Escape) {
        PopupHandle::get().close();
    }
}
