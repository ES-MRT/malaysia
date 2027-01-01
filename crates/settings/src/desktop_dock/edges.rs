use bk::app::use_watched;
use bk::color_picker::ColorPicker;
use bk::prelude::*;
use config::{
    Dock, DomainsAxis, EDGE_TRANSPARENCIES, EdgeBackground, EdgeColor, EdgeSurface, Expansion,
    FrameDock, ScreenFrame,
};
use ctdesign::Rgba;
use people::look::channels;

use super::{DOMAIN, choice, switch, switch_unless};
use crate::controls::{keep, use_synced, with_value};
use crate::localize::tr;

pub fn frame_section() -> Section {
    let frame = use_watched(
        || vec![config::domain_path(ScreenFrame::DOMAIN)],
        ScreenFrame::load,
    );
    let frame = frame.read().clone();
    let shown = switch(
        ScreenFrame::DOMAIN,
        "shown",
        tr!("screen-frame-shown"),
        frame.shown,
    );
    let section =
        Section::titled(tr!("screen-frame")).row(shown.detail(tr!("screen-frame-shown-detail")));
    if !frame.shown {
        return section;
    }
    surface_rows(section, ScreenFrame::DOMAIN, frame.surface).row(choice(
        ScreenFrame::DOMAIN,
        "dock",
        tr!("dock"),
        frame.dock,
        vec![
            (
                FrameDock::PartOfFrame,
                "part-of-frame",
                tr!("screen-frame-dock-part"),
            ),
            (
                FrameDock::Independent,
                "independent",
                tr!("screen-frame-dock-independent"),
            ),
        ],
    ))
}

pub fn expansion_sections(form: Form, dock: &Dock, desktops_stay_in_order: bool) -> Form {
    let expansion = use_watched(
        || vec![config::domain_path(Expansion::DOMAIN)],
        Expansion::load,
    );
    let expansion = expansion.read().clone();
    let look = surface_rows(
        Section::titled(tr!("mission-control")),
        Expansion::DOMAIN,
        expansion.surface,
    );
    let domains = Section::new()
        .row(choice(
            Expansion::DOMAIN,
            "domains",
            tr!("expansion-domains"),
            expansion.domains,
            vec![
                (
                    DomainsAxis::Horizontal,
                    "horizontal",
                    tr!("expansion-domains-horizontal"),
                ),
                (
                    DomainsAxis::Vertical,
                    "vertical",
                    tr!("expansion-domains-vertical"),
                ),
            ],
        ))
        .row(switch_unless(
            desktops_stay_in_order,
            DOMAIN,
            "mru-spaces",
            tr!("mru-spaces"),
            dock.mru_spaces,
        ))
        .row(switch(
            DOMAIN,
            "switch-on-activate",
            tr!("switch-on-activate"),
            dock.switch_on_activate,
        ))
        .row(switch(
            DOMAIN,
            "top-window-drag",
            tr!("top-window-drag"),
            dock.top_window_drag,
        ))
        .row(switch(
            DOMAIN,
            "separate-spaces",
            tr!("separate-spaces"),
            dock.separate_spaces,
        ));
    let domains = match expansion.domains {
        DomainsAxis::Horizontal => domains,
        DomainsAxis::Vertical => domains.footer(tr!("expansion-domains-vertical-footer")),
    };
    form.section(look).section(domains)
}

fn surface_rows(section: Section, domain: &'static str, surface: EdgeSurface) -> Section {
    let section = section.row(choice(
        domain,
        "color",
        tr!("edge-color"),
        surface.color,
        vec![
            (EdgeColor::Automatic, "automatic", tr!("automatic")),
            (EdgeColor::Light, "light", tr!("scheme-light")),
            (EdgeColor::Dark, "dark", tr!("scheme-dark")),
            (EdgeColor::Accent, "accent", tr!("edge-color-accent")),
            (EdgeColor::Wallpaper, "wallpaper", tr!("wallpaper")),
            (EdgeColor::Custom, "custom", tr!("edge-color-custom")),
        ],
    ));
    let section = match surface.color {
        EdgeColor::Custom => section.row(Row::new(tr!("edge-own-color")).control(OwnColor {
            domain,
            stored: surface.custom_color,
        })),
        _ => section,
    };
    let section = section.row(choice(
        domain,
        "background",
        tr!("edge-background"),
        surface.background,
        vec![
            (
                EdgeBackground::Blurred,
                "blurred",
                tr!("edge-background-blurred"),
            ),
            (EdgeBackground::Solid, "solid", tr!("edge-background-solid")),
        ],
    ));
    match surface.background {
        EdgeBackground::Solid => section.row(Row::new(tr!("edge-transparency")).control(
            EdgeTransparency {
                domain,
                transparency: surface.transparency,
            },
        )),
        EdgeBackground::Blurred => section,
    }
}

#[derive(PartialEq)]
struct EdgeTransparency {
    domain: &'static str,
    transparency: f32,
}

impl Component for EdgeTransparency {
    fn render(&self) -> impl IntoElement {
        let domain = self.domain;
        let percent = use_synced((self.transparency * 100.0).round(), move |percent: f32| {
            keep(domain, "transparency", f64::from(percent.round()) / 100.0)
        });
        let shown = tr!("percent", value = format!("{:.0}", *percent.read()));
        let (least, most) = EDGE_TRANSPARENCIES.into_inner();
        let slider =
            Slider::new(tr!("edge-transparency"), percent).range(least * 100.0..=most * 100.0);
        with_value(slider, shown)
    }
}

#[derive(PartialEq)]
struct OwnColor {
    domain: &'static str,
    stored: Option<[f32; 3]>,
}

impl Component for OwnColor {
    fn render(&self) -> impl IntoElement {
        let domain = self.domain;
        let shown = self
            .stored
            .map_or(bk::theme::resolved().accent, |[r, g, b]| Rgba {
                r,
                g,
                b,
                a: 1.0,
            });
        let color = use_synced(shown, move |color| {
            keep(domain, "custom-color", channels(color))
        });
        ColorPicker::new(tr!("edge-own-color"), color)
    }
}
