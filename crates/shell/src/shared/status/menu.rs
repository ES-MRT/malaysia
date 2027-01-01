use std::rc::Rc;

use bk::controls::Switch;
use bk::interaction::use_interaction;
use bk::platform::PopupHandle;
use bk::prelude::{ControlSize, ScrollView};
use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::{color, over_glass, resolved};
use ctdesign::{BODY, CALLOUT, CAPTION, HEADLINE, MENU_POPOVER, Rgba};
use design::{
    CONTROL_CENTER_LIT, CONTROL_CENTER_OFF_GLASS, CONTROL_CENTER_WELL_DARK,
    CONTROL_CENTER_WELL_LIGHT, MENUBAR_STATUS_MENU_HEADER, MENUBAR_STATUS_MENU_ICON,
    MENUBAR_STATUS_MENU_ICON_FILL_LIGHT, MENUBAR_STATUS_MENU_ICON_INK_LIGHT,
    MENUBAR_STATUS_MENU_INSET, MENUBAR_STATUS_MENU_OWN_GAP, MENUBAR_STATUS_MENU_OWN_PICTURE,
    MENUBAR_STATUS_MENU_OWN_ROW, MENUBAR_STATUS_MENU_OWN_TOP, MENUBAR_STATUS_MENU_ROW,
    MENUBAR_STATUS_MENU_RULE_GAP, MENUBAR_STATUS_MENU_WIDTH, shell_palette,
};
use freya_core::prelude::*;
use people::portrait::portrait;
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Size};

use crate::shared::feeds::clock::use_second;
use crate::shared::look::colors::scheme;
use crate::shared::look::glass::{glass_shown, use_mirror};
use crate::shared::look::glyph::Glyph;
use crate::shared::status::item::{closes_on_escape, use_fitted};

const ICON_GAP: f32 = MENU_POPOVER.padding + 3.0;

#[derive(Clone, PartialEq)]
pub(crate) enum Trailing {
    None,
    Battery(u8),
    Lock,
    Check,
    Disclosure(bool),
    Page { state: String, returned: bool },
    Tag { tag: String, checked: bool },
}

#[derive(Clone, PartialEq)]
pub(crate) enum Row {
    Title {
        label: String,
        on: bool,
        toggle: Callback<bool, ()>,
    },
    Heading(String, String),
    Header(String),
    Fact(String, String),
    App {
        name: String,
        icon: Option<Image>,
        detail: String,
    },
    Separator,
    Rule,
    Person {
        name: String,
        picture: Option<Bytes>,
        current: bool,
    },
    Item {
        leading: Option<(Glyph, bool)>,
        label: String,
        trailing: Trailing,
        enabled: bool,
        press: Callback<(), ()>,
    },
}

impl Row {
    pub(crate) fn action(label: &str, press: impl Fn() + 'static) -> Row {
        Row::Item {
            leading: None,
            label: label.to_owned(),
            trailing: Trailing::None,
            enabled: true,
            press: Callback::new(move |_| press()),
        }
    }

    pub(crate) fn height(&self) -> f32 {
        match self {
            Row::Person { current: true, .. } => MENUBAR_STATUS_MENU_OWN_ROW,
            Row::Title { .. }
            | Row::Heading(..)
            | Row::Person { .. }
            | Row::App { .. }
            | Row::Item {
                leading: Some(_), ..
            } => MENUBAR_STATUS_MENU_ROW,
            Row::Separator => 2.0 * MENU_POPOVER.separator_margin + 1.0,
            Row::Rule => MENU_POPOVER.separator_margin + 1.0 + MENUBAR_STATUS_MENU_RULE_GAP,
            Row::Header(_) => MENUBAR_STATUS_MENU_HEADER,
            Row::Fact(..) => MENU_POPOVER.item_height,
            Row::Item { .. } => MENU_POPOVER.item_height,
        }
    }
}

pub(crate) fn menu_size(rows: &[Row]) -> (f32, f32) {
    let rows: f32 = rows.iter().map(Row::height).sum();
    (MENUBAR_STATUS_MENU_WIDTH, rows + 2.0 * MENU_POPOVER.padding)
}

pub(crate) struct StatusMenu {
    pub(crate) area: Area,
    pub(crate) rows: Rc<dyn Fn() -> Vec<Row>>,
}

impl App for StatusMenu {
    fn render(&self) -> impl IntoElement {
        use_second().read();
        let rows = (self.rows)();
        use_fitted(self.area, menu_size(&rows));
        rect()
            .expanded()
            .on_global_key_down(closes_on_escape)
            .padding(Gaps::new_all(MENU_POPOVER.padding))
            .child(ScrollView::new().children(rows.into_iter().map(|row| {
                MenuRow {
                    row,
                    stays_open: false,
                }
                .into_element()
            })))
    }
}

#[derive(PartialEq)]
pub(crate) struct MenuRow {
    pub(crate) row: Row,
    pub(crate) stays_open: bool,
}

impl Component for MenuRow {
    fn render(&self) -> impl IntoElement {
        let interaction = use_interaction();
        let returned = matches!(
            &self.row,
            Row::Item {
                trailing: Trailing::Page { returned: true, .. },
                ..
            }
        );
        use_hook(move || {
            if returned {
                interaction.request_focus()
            }
        });
        let switch_on = match &self.row {
            Row::Title { on, toggle, .. } => use_mirror(*on, toggle.clone()),
            _ => use_mirror(false, Callback::new(|_| {})),
        };
        let menu = over_glass(resolved().menu);
        let row = rect()
            .width(Size::fill())
            .height(Size::px(self.row.height()))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .padding(Gaps::new_symmetric(0.0, MENUBAR_STATUS_MENU_INSET));
        match &self.row {
            Row::Title { label, .. } => row
                .child(text(label.clone(), HEADLINE, menu.fg))
                .child(rect().width(Size::flex(1.0)))
                .child(Switch::new(label.clone(), switch_on).size(ControlSize::Small))
                .into_element(),
            Row::Heading(label, detail) => row
                .child(text(label.clone(), HEADLINE, menu.fg))
                .child(rect().width(Size::flex(1.0)))
                .child(text(detail.clone(), BODY, menu.shortcut_color))
                .into_element(),
            Row::Header(label) => row
                .child(text(label.clone(), CAPTION, menu.shortcut_color))
                .into_element(),
            Row::Fact(label, value) => row
                .child(text(label.clone(), BODY, menu.fg))
                .child(rect().width(Size::flex(1.0)))
                .child(text(value.clone(), BODY, menu.shortcut_color))
                .into_element(),
            Row::App { name, icon, detail } => {
                row.spacing(ICON_GAP)
                    .maybe_child(
                        icon.clone().map(|icon| {
                            icon.frame(MENUBAR_STATUS_MENU_ICON, MENUBAR_STATUS_MENU_ICON)
                        }),
                    )
                    .child(rect().width(Size::flex(1.0)).child(
                        text(name.clone(), BODY, menu.fg).text_overflow(TextOverflow::Ellipsis),
                    ))
                    .child(text(detail.clone(), BODY, menu.shortcut_color))
                    .into_element()
            }
            Row::Person {
                name,
                picture,
                current: true,
            } => rect()
                .width(Size::fill())
                .height(Size::px(self.row.height()))
                .padding(Gaps::new(
                    MENUBAR_STATUS_MENU_OWN_TOP,
                    MENUBAR_STATUS_MENU_INSET,
                    0.0,
                    MENUBAR_STATUS_MENU_INSET,
                ))
                .cross_align(Alignment::Center)
                .spacing(MENUBAR_STATUS_MENU_OWN_GAP)
                .child(portrait(
                    picture.clone(),
                    name,
                    MENUBAR_STATUS_MENU_OWN_PICTURE,
                ))
                .child(text(name.clone(), CALLOUT, menu.fg).text_overflow(TextOverflow::Ellipsis))
                .into_element(),
            Row::Person { name, picture, .. } => row
                .spacing(ICON_GAP)
                .child(portrait(picture.clone(), name, MENUBAR_STATUS_MENU_ICON))
                .child(
                    rect().width(Size::flex(1.0)).child(
                        text(name.clone(), BODY, menu.disabled_fg)
                            .text_overflow(TextOverflow::Ellipsis),
                    ),
                )
                .into_element(),
            Row::Separator | Row::Rule => {
                let (below, inset) = match self.row {
                    Row::Rule => (MENUBAR_STATUS_MENU_RULE_GAP, 0.0),
                    _ => (MENU_POPOVER.separator_margin, MENUBAR_STATUS_MENU_INSET),
                };
                rect()
                    .width(Size::fill())
                    .height(Size::px(self.row.height()))
                    .padding(Gaps::new(
                        MENU_POPOVER.separator_margin,
                        inset,
                        below,
                        inset,
                    ))
                    .child(
                        rect()
                            .width(Size::fill())
                            .height(Size::px(1.0))
                            .background(color(menu.separator_color)),
                    )
                    .into_element()
            }
            Row::Item {
                leading,
                label,
                trailing,
                enabled,
                press,
            } => {
                let ink = if *enabled { menu.fg } else { menu.disabled_fg };
                let closes = !matches!(trailing, Trailing::Disclosure(_) | Trailing::Page { .. })
                    && !(self.stays_open && leading.is_some());
                let press = press.clone();
                let enabled = *enabled;
                let leading = leading
                    .as_ref()
                    .map(|(glyph, lit)| circle(glyph, *lit, ink));
                let row = interaction
                    .attach(row, enabled)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(label.clone())
                    .a11y_builder(|node| match trailing {
                        Trailing::Check => node.set_toggled(true.into()),
                        Trailing::Tag { tag, checked } => {
                            node.set_toggled((*checked).into());
                            node.set_description(tag.clone());
                        }
                        _ => {}
                    })
                    .corner_radius(MENU_POPOVER.item_radius)
                    .background(color(match interaction.hovered() && enabled {
                        true => shell_palette(&resolved()).tile,
                        false => ctdesign::Rgba::TRANSPARENT,
                    }))
                    .on_press(move |_| {
                        if !enabled {
                            return;
                        }
                        press.call(());
                        if closes {
                            PopupHandle::get().close();
                        }
                    })
                    .maybe_child(leading)
                    .child(rect().width(Size::flex(1.0)).child(
                        text(label.clone(), BODY, ink).text_overflow(TextOverflow::Ellipsis),
                    ))
                    .maybe_child(trailing_element(trailing, menu.shortcut_color));
                interaction.inner_focus_ring(row).into_element()
            }
        }
    }
}

fn circle(glyph: &Glyph, lit: bool, ink: ctdesign::Rgba) -> Element {
    let shell = shell_palette(&resolved());
    let (fill, glyph_ink) = match (lit, ink.luma() < 0.5) {
        (true, false) if dark_glass(ink) => (CONTROL_CENTER_LIT, resolved().control_accent),
        (false, false) if dark_glass(ink) => (CONTROL_CENTER_OFF_GLASS, ink),
        (true, _) => (shell.tile_active, shell.tile_text_active),
        (false, true) => (
            MENUBAR_STATUS_MENU_ICON_FILL_LIGHT,
            ctdesign::Rgba {
                a: ink.a.min(MENUBAR_STATUS_MENU_ICON_INK_LIGHT),
                ..ink
            },
        ),
        (false, false) => (shell.tile, ink),
    };
    rect()
        .width(Size::px(MENUBAR_STATUS_MENU_ICON))
        .height(Size::px(MENUBAR_STATUS_MENU_ICON))
        .margin(Gaps::new(0.0, ICON_GAP, 0.0, 0.0))
        .corner_radius(MENUBAR_STATUS_MENU_ICON / 2.0)
        .background(color(fill))
        .center()
        .child(glyph.image(glyph_ink, CALLOUT))
        .into_element()
}

fn trailing_element(trailing: &Trailing, ink: ctdesign::Rgba) -> Option<Element> {
    let symbol = |symbol| Glyph::Symbol(symbol).image(ink, CALLOUT).into();
    match trailing {
        Trailing::None => None,
        Trailing::Lock => Some(symbol(Symbol::Lock)),
        Trailing::Check => Some(symbol(Symbol::Checkmark)),
        Trailing::Disclosure(false) => Some(symbol(Symbol::ChevronRight)),
        Trailing::Disclosure(true) => Some(symbol(Symbol::ChevronDown)),
        Trailing::Page { state, .. } => Some(
            rect()
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(MENU_POPOVER.padding)
                .child(text(state.clone(), BODY, ink))
                .child(Glyph::Symbol(Symbol::ChevronRight).image(ink, CALLOUT))
                .into_element(),
        ),
        Trailing::Tag { tag, checked } => Some(
            rect()
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(MENU_POPOVER.padding)
                .child(text(tag.clone(), BODY, ink))
                .maybe_child(checked.then(|| symbol(Symbol::Checkmark)))
                .into_element(),
        ),
        Trailing::Battery(level) => Some(
            rect()
                .direction(Direction::Horizontal)
                .cross_align(Alignment::Center)
                .spacing(MENU_POPOVER.padding)
                .child(text(format!("{level}%"), CALLOUT, ink))
                .child(
                    Glyph::Battery(
                        super::battery::svg(f64::from(*level), ink, ink, None, false)
                            .into_bytes()
                            .into(),
                    )
                    .image(ink, BODY),
                )
                .into_element(),
        ),
    }
}

#[derive(Clone)]
pub(crate) struct Wells;

pub(crate) fn well() -> Option<Rgba> {
    (glass_shown() && try_consume_context::<Wells>().is_some())
        .then(|| scheme(CONTROL_CENTER_WELL_LIGHT, CONTROL_CENTER_WELL_DARK))
}

pub(crate) fn dark_glass(ink: Rgba) -> bool {
    well().is_some() && (resolved().scheme.is_dark() || ink.luma() >= 0.5)
}
