use std::f32::consts::FRAC_1_SQRT_2;

use config::TabButtons;
use ctappearance::traffic::ButtonLayout;
use ctdesign::{BODY, HAIRLINE, Rgba, TAB_BAR, TITLEBAR};
use smithay::backend::renderer::element::Id;
use smithay::backend::renderer::element::utils::CropRenderElement;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::utils::CommitCounter;
use smithay::utils::{FrameExtents, Logical, Physical, Point, Rectangle};

use super::bar::Look;
use super::label::{BarText, Label};
use super::{Badge, Cut, Effects, pixels, round_edges};
use crate::state::Element;
use crate::windows::frame::BAR;
use crate::windows::mosaic::{Pointed, Tabs};

pub struct TabInk {
    pill: Id,
    ring: Id,
    close: Id,
    seen: Option<(bool, Pointed, CommitCounter)>,
    commit: CommitCounter,
    title: Label,
}

impl Default for TabInk {
    fn default() -> TabInk {
        TabInk {
            pill: Id::new(),
            ring: Id::new(),
            close: Id::new(),
            seen: None,
            commit: CommitCounter::default(),
            title: Label::default(),
        }
    }
}

pub(super) struct Band<'a> {
    pub corner: Point<i32, Physical>,
    pub clip: Rectangle<i32, Physical>,
    pub width: f64,
    pub layout: &'a ButtonLayout,
    pub look: &'a Look,
}

fn text_room(tabs: &Tabs, index: usize, (left, width): (f64, f64), band: &Band) -> (f64, f64) {
    let (side, margin) = (
        f64::from(TAB_BAR.label_padding_x),
        f64::from(TAB_BAR.leading),
    );
    let lights = (tabs.buttons == TabButtons::ActiveTab && index == tabs.shown)
        .then(|| tabs.lights_in(band.width, band.layout))
        .flatten()
        .and_then(|_| band.layout.span(width));
    match lights {
        Some((lights, _)) if band.layout.trailing => (left + margin, left + lights - margin),
        Some((_, lights)) => (left + lights + margin, left + width - margin),
        None => (left + side, left + width - side),
    }
}

impl Effects {
    pub(super) fn push_tabs(
        &self,
        renderer: &mut GlesRenderer,
        tabs: &Tabs,
        band: Band,
        cut: &Cut,
        scale: f64,
        frame: &mut Vec<Element>,
    ) {
        let point_size = scale * cut.expansion;
        let look = band.look;
        let row = tabs.row(band.width, band.layout);
        let placed = |left: f64, width: f64, height: f64| {
            let top = (f64::from(BAR) - height) / 2.0;
            let area = Rectangle::<f64, Logical>::new((left, top).into(), (width, height).into());
            let area = round_edges(area.to_physical(point_size));
            self.shape(
                Rectangle::new(band.corner + area.loc, area.size),
                area.size.h as f32 / 2.0,
            )
        };
        let badge = |id: &Id, commit, shape, fill: Rgba, cross: Rgba| {
            let mut badge = Badge::new(
                id.clone(),
                shape,
                fill.premultiplied(),
                cross.premultiplied(),
                design::SPACES_CLOSE_CROSS_SIZE as f32 * point_size as f32 * FRAC_1_SQRT_2,
                design::SPACES_CLOSE_CROSS_STROKE * point_size as f32,
                self.badge.clone(),
            );
            badge.commit = commit;
            CropRenderElement::from_element(badge, scale, band.clip).map(Element::Veil)
        };
        for (index, tab) in tabs.list.iter().enumerate() {
            let (left, width) = row.tab(index);
            let (shown, pointed) = (index == tabs.shown, tab.pointed.get());
            let ink = &mut *tab.ink.borrow_mut();
            let seen = Some((shown, pointed, cut.commit));
            if ink.seen != seen {
                ink.seen = seen;
                ink.commit.increment();
            }
            let clear = Rgba::TRANSPARENT;
            let close = tabs.close_at(index, band.width, band.layout);
            if let Some(left) = close.filter(|_| pointed != Pointed::Away) {
                let side = f64::from(TAB_BAR.close);
                let fill = match pointed {
                    Pointed::Pressed => look.ring,
                    Pointed::Close => look.tab_hover,
                    _ => clear,
                };
                let (shape, cross) = (placed(left, side, side), look.title(cut.main));
                frame.extend(badge(&ink.close, ink.commit, shape, fill, cross));
            }
            let text = BarText {
                surface: &tab.surface,
                style: match shown {
                    true => (TITLEBAR.font, look.title(cut.main)),
                    false => (BODY, look.tab_title(cut.main)),
                },
                room: text_room(tabs, index, (left, width), &band),
                centred: true,
                corner: band.corner,
                clip: band.clip,
            };
            self.push_bar_text(renderer, &mut ink.title, text, cut.expansion, scale, frame);
            let pill = placed(left, width, f64::from(TAB_BAR.tab_height));
            let fill = match shown {
                true => look.tab,
                false if pointed == Pointed::Away => continue,
                false => look.tab_hover,
            };
            frame.extend(badge(&ink.pill, ink.commit, pill, fill, clear));
            if shown {
                let line = pixels(f64::from(HAIRLINE), point_size);
                let around = pill.bounds + FrameExtents::new(line, line, line, line);
                let ring = self.shape(around, around.size.h as f32 / 2.0);
                let fill = look.ring;
                frame.extend(badge(&ink.ring, ink.commit, ring, fill, clear));
            }
        }
    }
}
