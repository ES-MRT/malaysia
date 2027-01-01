use bk::prelude::*;
use config::{BORDER_WIDTHS, SpaceLayout, TabBarPlace, TabButtons, Tiling, WINDOW_GAPS};
use people::look::{accent_circles, channels, swatch_color, swatch_index};

use super::apps;
use super::tiling::in_use;
use super::{choice, switch};
use crate::appearance::own_color_circle;
use crate::controls::{keep, saved, use_synced, with_value};
use crate::localize::tr;

const DOMAIN: &str = Tiling::DOMAIN;

pub fn form(tiling: &Tiling) -> Form {
    let form = Form::new()
        .section(
            Section::titled(tr!("tiling-gaps"))
                .row(points(
                    "window-gap",
                    tr!("tiling-window-gap"),
                    tiling.window_gap,
                    WINDOW_GAPS,
                ))
                .row(points(
                    "edge-gap",
                    tr!("tiling-edge-gap"),
                    tiling.edge_gap,
                    WINDOW_GAPS,
                ))
                .row(switch(
                    DOMAIN,
                    "lone-window-without-gaps",
                    tr!("tiling-lone-window"),
                    tiling.lone_window_without_gaps,
                )),
        )
        .section(active_window(tiling));
    let has_tabs = in_use(tiling, |layout| {
        matches!(layout, SpaceLayout::Tabs | SpaceLayout::FloatingTabs)
    });
    let form = match has_tabs {
        true => form.section(tabs(tiling)),
        false => form,
    };
    let title_bars = switch(
        DOMAIN,
        "title-bars",
        tr!("tiling-show-title-bars"),
        tiling.title_bars,
    );
    form.section(
        Section::titled(tr!("tiling-title-bars"))
            .row(title_bars.detail(tr!("tiling-show-title-bars-detail")))
            .row(switch(
                DOMAIN,
                "window-buttons",
                tr!("tiling-show-window-buttons"),
                tiling.window_buttons,
            )),
    )
}

fn active_window(tiling: &Tiling) -> Section {
    let section = Section::titled(tr!("tiling-active-window")).row(switch(
        DOMAIN,
        "border",
        tr!("tiling-border"),
        tiling.border,
    ));
    let section = match tiling.border {
        true => section
            .row(points(
                "border-width",
                tr!("tiling-border-width"),
                tiling.border_width,
                BORDER_WIDTHS,
            ))
            .row(Row::new(tr!("tiling-border-color")).control(BorderColor {
                app: None,
                stored: tiling.border_color,
            })),
        false => section,
    };
    section
        .row(switch(
            DOMAIN,
            "dim-inactive",
            tr!("tiling-dim-inactive"),
            tiling.dim_inactive,
        ))
        .row(switch(
            DOMAIN,
            "focus-follows-pointer",
            tr!("tiling-focus-follows-pointer"),
            tiling.focus_follows_pointer,
        ))
}

fn tabs(tiling: &Tiling) -> Section {
    let section = Section::titled(tr!("layout-tabs")).row(choice(
        DOMAIN,
        "tab-bar",
        tr!("tiling-tab-bar"),
        tiling.tab_bar,
        vec![
            (TabBarPlace::Above, "above", tr!("tiling-tab-bar-above")),
            (TabBarPlace::Below, "below", tr!("tiling-tab-bar-below")),
        ],
    ));
    if !tiling.window_buttons {
        return section;
    }
    let buttons = choice(
        DOMAIN,
        "tab-buttons",
        tr!("tiling-tab-buttons"),
        tiling.tab_buttons,
        vec![
            (TabButtons::Fixed, "fixed", tr!("tiling-tab-buttons-fixed")),
            (
                TabButtons::ActiveTab,
                "active-tab",
                tr!("tiling-tab-buttons-active"),
            ),
        ],
    );
    section.row(buttons.detail(match tiling.tab_buttons {
        TabButtons::Fixed => tr!("tiling-tab-buttons-fixed-detail"),
        TabButtons::ActiveTab => tr!("tiling-tab-buttons-active-detail"),
    }))
}

fn points(
    key: &'static str,
    label: &'static str,
    value: u8,
    range: std::ops::RangeInclusive<u8>,
) -> Row {
    Row::new(label).control(Points {
        key,
        label,
        value,
        range: range.into_inner(),
    })
}

#[derive(PartialEq)]
struct Points {
    key: &'static str,
    label: &'static str,
    value: u8,
    range: (u8, u8),
}

impl Component for Points {
    fn render(&self) -> impl IntoElement {
        let key = self.key;
        let value = use_synced(f32::from(self.value), move |value: f32| {
            keep(DOMAIN, key, value.round() as u8)
        });
        let shown = format!("{:.0}", *value.read());
        let (least, most) = self.range;
        let slider = Slider::new(self.label, value).range(f32::from(least)..=f32::from(most));
        with_value(slider, shown)
    }
}

#[derive(PartialEq)]
pub struct BorderColor {
    pub app: Option<String>,
    pub stored: Option<[f32; 3]>,
}

fn store_border_color(app: Option<&str>, color: Option<Rgba>) -> std::io::Result<()> {
    const KEY: &str = "border-color";
    match (app, color) {
        (Some(app), color) => apps::change(app, |rule| {
            rule.border_color = color.map(|color| [color.r, color.g, color.b]);
        }),
        (None, Some(color)) => keep(DOMAIN, KEY, channels(color)),
        (None, None) => saved(KEY, config::unset(DOMAIN, KEY)),
    }
}

impl Component for BorderColor {
    fn render(&self) -> impl IntoElement {
        let app = self.app.clone();
        let chosen = use_synced(swatch_index(self.stored), move |index| match index {
            Some(0) => store_border_color(app.as_deref(), None),
            _ => index.and_then(swatch_color).map_or(Ok(()), |color| {
                store_border_color(app.as_deref(), Some(color))
            }),
        });
        let general = match self.app {
            Some(_) => tr!("tiling-app-as-the-rest"),
            None => tr!("tiling-theme-color"),
        };
        let app = self.app.clone();
        let own = own_color_circle(self.stored, false, move |color| {
            let _ = store_border_color(app.as_deref(), Some(color));
        });
        let titles = (tr!("tiling-border-color"), general);
        accent_circles(titles, self.stored, chosen, false, Some(own))
    }
}
