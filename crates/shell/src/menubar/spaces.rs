use std::cell::Cell;
use std::pin::pin;
use std::rc::Rc;

use bk::extension::connection;
use bk::menu::{CheckState, MenuIcon, MenuItem, MenuView};
use bk::platform::{
    PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupId, PopupSpec, Popups,
};
use bk::theme::{over_glass, popover_palette, resolved};
use config::{ChosenBy, SpaceLayout, Tiling};
use freya_core::integration::AppComponent;
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use futures_util::future::{Either, select};
use services::bus::{Feed, Live};
use torin::prelude::Area;
use zbus::message::Type;
use zbus::zvariant::DynamicType;
use zbus::{MatchRule, MessageStream};

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;
use crate::shared::base::bus::{Named, domain_changes};
use crate::shared::look::glyph::Glyph;
use crate::shared::orders::SPACES;
use crate::shared::status::item::{Dismissed, Opened, show};
use crate::shared::status::menu::{Row, Trailing};

const LAYOUT: &str = "layout:";
const SEPARATE_TAB: &str = "separate-tab";
const MERGE_WINDOWS: &str = "merge-windows";

type Told = (String, String, u32, String, String, bool);

#[derive(Clone, PartialEq)]
pub(super) struct Spaces {
    in_view: Vec<Space>,
    tiling: Tiling,
}

#[derive(Clone, PartialEq)]
struct Space {
    connector: String,
    display: String,
    desktop: u32,
    layout: SpaceLayout,
}

pub(super) fn watch(sender: UnboundedSender<Feed<Spaces>>) {
    async_io::block_on(async {
        if let Err(error) = follow(&sender).await {
            eprintln!("the Spaces are not followed: {error}");
            let _ = sender.unbounded_send(Feed::Missing);
        }
    });
}

async fn follow(sender: &UnboundedSender<Feed<Spaces>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let mut compositor = Named::follow(&bus, SPACES.path, SPACES.name).await?;
    let mut settings = domain_changes(Tiling::DOMAIN);
    loop {
        let spaces = read(&bus).await.map_or(Feed::Missing, Feed::Ready);
        if sender.unbounded_send(spaces).is_err() {
            return Ok(());
        }
        if let Either::Left((None, _)) = select(pin!(compositor.changed()), settings.next()).await {
            return Ok(());
        }
    }
}

async fn read(bus: &zbus::Connection) -> Option<Spaces> {
    let (name, interface) = (Some(SPACES.name), Some(SPACES.interface));
    let current = bus.call_method(name, SPACES.path, interface, "Current", &());
    let told: Vec<Told> = current.await.ok()?.body().deserialize().ok()?;
    let in_view = told
        .into_iter()
        .map(|(connector, display, desktop, layout, ..)| Space {
            connector,
            display,
            desktop,
            layout: SpaceLayout::from_key(&layout).unwrap_or_default(),
        });
    Some(Spaces {
        in_view: in_view.collect(),
        tiling: Tiling::load(),
    })
}

fn shown(layout: SpaceLayout) -> (&'static str, &'static str) {
    match layout {
        SpaceLayout::Floating => (
            tr!("layout-floating"),
            include_str!("symbols/layout-floating.svg"),
        ),
        SpaceLayout::MainAndStack => (
            tr!("layout-main-and-stack"),
            include_str!("symbols/layout-main-and-stack.svg"),
        ),
        SpaceLayout::Columns => (
            tr!("layout-columns"),
            include_str!("symbols/layout-columns.svg"),
        ),
        SpaceLayout::Grid => (tr!("layout-grid"), include_str!("symbols/layout-grid.svg")),
        SpaceLayout::Spiral => (
            tr!("layout-spiral"),
            include_str!("symbols/layout-spiral.svg"),
        ),
        SpaceLayout::Ribbon => (
            tr!("layout-ribbon"),
            include_str!("symbols/layout-ribbon.svg"),
        ),
        SpaceLayout::Tabs => (tr!("layout-tabs"), include_str!("symbols/layout-tabs.svg")),
        SpaceLayout::FloatingTabs => (
            tr!("layout-floating-tabs"),
            include_str!("symbols/layout-floating-tabs.svg"),
        ),
        SpaceLayout::OneAtATime => (
            tr!("layout-one-at-a-time"),
            include_str!("symbols/layout-one-at-a-time.svg"),
        ),
    }
}

fn layouts(tiling: &Tiling, display: &str, desktop: u32) -> Vec<MenuItem> {
    let number = desktop.to_string();
    let changed = match tiling.chosen_by {
        _ if desktop == 0 => tr!("layout-not-in-full-screen").to_owned(),
        ChosenBy::General => tr!("layout-for-every-domain").to_owned(),
        ChosenBy::Individual => tr!("layout-only-for-desktop", desktop = number),
        ChosenBy::Rules => tr!("layout-rule-for-desktop", desktop = number),
    };
    let (chosen, general) = (tiling.layout_of(display, desktop), tiling.general());
    let choice = |layout: SpaceLayout| {
        let (name, symbol) = shown(layout);
        let id = format!("{LAYOUT}{desktop}:{}:{display}", layout.key());
        let item = MenuItem::action(id, name)
            .with_icon(MenuIcon::svg(symbol))
            .with_check(CheckState::Checkbox(layout == chosen))
            .with_enabled(desktop > 0);
        match layout == general && tiling.chosen_by != ChosenBy::General {
            true => item.with_badge(tr!("layout-default")),
            false => item,
        }
    };
    let [floating, tiled @ ..] = SpaceLayout::ALL.map(choice);
    [
        MenuItem::header(changed),
        floating,
        MenuItem::Separator,
        MenuItem::header(tr!("tiling")),
    ]
    .into_iter()
    .chain(tiled)
    .collect()
}

impl Spaces {
    fn on(&self, connector: &str) -> Option<&Space> {
        self.in_view
            .iter()
            .find(|space| space.connector == connector)
    }

    pub(super) fn symbol(&self, connector: &str) -> Option<(Glyph, String)> {
        let (name, symbol) = shown(self.on(connector)?.layout);
        let glyph = Glyph::Bar(Bytes::from_static(symbol.as_bytes()));
        Some((glyph, tr!("layout-in-use", layout = name)))
    }

    pub(super) fn window_items(&self, connector: &str) -> Vec<MenuItem> {
        let Some(space) = self.on(connector) else {
            return Vec::new();
        };
        let title = match self.tiling.chosen_by {
            ChosenBy::General => tr!("layout-of-every-domain"),
            _ => tr!("domain"),
        };
        let layouts = layouts(&self.tiling, &space.display, space.desktop);
        let (_, symbol) = shown(space.layout);
        let mut items = vec![MenuItem::submenu(title, layouts).with_icon(MenuIcon::svg(symbol))];
        if space.layout == SpaceLayout::FloatingTabs && space.desktop > 0 {
            items.extend([
                MenuItem::Separator,
                MenuItem::action(SEPARATE_TAB, tr!("move-tab-to-new-window")),
                MenuItem::action(MERGE_WINDOWS, tr!("merge-all-windows")),
            ]);
        }
        items
    }

    pub(super) fn rows(&self, connector: &str) -> Vec<Row> {
        let Some(space) = self.on(connector) else {
            return Vec::new();
        };
        let (general, _) = shown(self.tiling.general());
        let detail = match self.tiling.chosen_by {
            ChosenBy::General => tr!("tiling-domains-use", layout = general),
            _ => tr!("tiling-domains-start", layout = general),
        };
        let layouts = layouts(&self.tiling, &space.display, space.desktop);
        layouts
            .into_iter()
            .map(row)
            .chain([
                Row::Separator,
                Row::Title {
                    label: tr!("tiling-automatic").to_owned(),
                    on: self.tiling.automatic,
                    toggle: Callback::new(|on: bool| {
                        if let Err(error) = config::store(Tiling::DOMAIN, "automatic", on) {
                            eprintln!("Automatic Tiling was not changed: {error}");
                        }
                    }),
                },
                Row::Header(detail),
                Row::Separator,
                Row::action(tr!("tiling-settings"), || settings_pane("desktop-dock")),
            ])
            .collect()
    }
}

fn row(item: MenuItem) -> Row {
    match item {
        MenuItem::Action {
            id,
            label,
            enabled,
            check,
            icon,
            badge,
            ..
        } => {
            let chosen = check == CheckState::Checkbox(true);
            let glyph = icon.and_then(|icon| match icon {
                MenuIcon::Svg(svg) => Some(Glyph::Bar(Bytes::copy_from_slice(svg.as_bytes()))),
                _ => None,
            });
            Row::Item {
                leading: glyph.map(|glyph| (glyph, chosen)),
                label: label.into_owned(),
                trailing: match (badge, chosen) {
                    (Some(tag), checked) => Trailing::Tag {
                        tag: tag.into_owned(),
                        checked,
                    },
                    (None, true) => Trailing::Check,
                    (None, false) => Trailing::None,
                },
                enabled,
                press: Callback::new(move |()| _ = choose(&id)),
            }
        }
        MenuItem::Header { label, .. } => Row::Header(label.into_owned()),
        _ => Row::Separator,
    }
}

pub(super) fn choose(id: &str) -> bool {
    match id {
        SEPARATE_TAB => ask("SeparateTab", ()),
        MERGE_WINDOWS => ask("MergeWindows", ()),
        _ => match chosen_layout(id) {
            Some(layout) => ask("SetLayout", layout),
            None => return false,
        },
    }
    true
}

fn chosen_layout(id: &str) -> Option<(String, u32, String)> {
    let mut parts = id.strip_prefix(LAYOUT)?.splitn(3, ':');
    let (desktop, layout) = (parts.next()?.parse().ok()?, parts.next()?);
    Some((parts.next()?.to_owned(), desktop, layout.to_owned()))
}

fn ask<B: serde::Serialize + DynamicType + Send + 'static>(member: &'static str, body: B) {
    std::thread::spawn(move || {
        if let Err(error) = SPACES.call(member, &body) {
            eprintln!("the windows stay as they were: {error}");
        }
    });
}

pub(super) fn use_layout_menu(connector: String, spaces: Live<Spaces>, opened: Opened) {
    use_hook(move || {
        spawn(async move {
            if let Err(error) = follow_layout_menu(&connector, spaces, opened).await {
                eprintln!("Expansion cannot open the list of layouts: {error}");
            }
        })
    });
}

async fn follow_layout_menu(
    connector: &str,
    spaces: Live<Spaces>,
    opened: Opened,
) -> zbus::Result<()> {
    let wanted = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SPACES.name)?
        .path(SPACES.path)?
        .interface(SPACES.interface)?
        .member("LayoutMenu")?
        .arg(0, connector)?
        .build();
    let mut wanted = MessageStream::for_match_rule(wanted, &connection().await?, None).await?;
    while let Some(message) = wanted.next().await {
        let Ok((_, desktop, x, y)) = message?.body().deserialize::<(String, u32, i32, i32)>()
        else {
            continue;
        };
        let items = match &*spaces.feed.peek() {
            Feed::Ready(spaces) => spaces
                .on(connector)
                .map(|space| layouts(&spaces.tiling, &space.display, desktop)),
            _ => None,
        };
        if let Some(items) = items {
            let open = Callback::new(move |(_, dismissed): (Area, Dismissed)| {
                Some(pop_up_under(items.clone(), (x, y), dismissed))
            });
            show(opened, "layout-menu".to_owned(), Area::default(), &open);
        }
    }
    Ok(())
}

fn pop_up_under(items: Vec<MenuItem>, (x, y): (i32, i32), dismissed: Dismissed) -> PopupId {
    let (width, height) =
        MenuView::preferred_size(&items, over_glass(popover_palette(&resolved())));
    let popups = Popups::get();
    let opened = Rc::new(Cell::new(None));
    let close = {
        let (popups, opened) = (popups.clone(), opened.clone());
        move || {
            if let Some(menu) = opened.get() {
                popups.close(menu);
            }
        }
    };
    let menu = MenuView::new(items, |id| _ = choose(&id), close)
        .with_popover_metrics()
        .style(over_glass);
    let spec = PopupSpec {
        anchor_rect: (x, 0, 1, 1),
        anchor: PopupAnchor::Top,
        gravity: PopupGravity::Bottom,
        offset: (0, y),
        size: (width as u32, height as u32),
        constraint_adjustment: PopupConstraintAdjustment {
            slide_x: true,
            slide_y: true,
            resize_y: true,
            ..PopupConstraintAdjustment::default()
        },
        grab: true,
        on_dismissed: Some(dismissed),
        ..PopupSpec::default()
    };
    let menu = popups.open(spec, AppComponent::new(menu));
    opened.set(Some(menu));
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: &str = "Dell U2720Q: 7K4";

    fn choices(items: &[MenuItem]) -> Vec<(&str, bool, bool, bool)> {
        items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Action {
                    label,
                    enabled,
                    check,
                    badge,
                    ..
                } => Some((
                    label.as_ref(),
                    *check == CheckState::Checkbox(true),
                    badge.is_some(),
                    *enabled,
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn floating_comes_first_then_tiling_with_its_eight_the_check_is_on_the_one_in_use_and_the_tag_on_the_general()
     {
        let tiling = Tiling {
            own_layouts: vec![config::LayoutRule {
                display: Some(DISPLAY.to_owned()),
                desktop: Some(2),
                layout: SpaceLayout::Grid,
            }],
            ..Tiling::default()
        };
        let items = layouts(&tiling, DISPLAY, 2);
        assert_eq!(
            items[0],
            MenuItem::header(tr!("layout-only-for-desktop", desktop = "2"))
        );
        assert_eq!(
            items[2..4],
            [MenuItem::Separator, MenuItem::header(tr!("tiling"))]
        );
        let expected = SpaceLayout::ALL.map(|layout| {
            let (grid, floating) = (SpaceLayout::Grid, SpaceLayout::Floating);
            (shown(layout).0, layout == grid, layout == floating, true)
        });
        assert_eq!(choices(&items), expected);
        assert!(matches!(&items[1], MenuItem::Action { .. }));
    }

    #[test]
    fn the_header_says_what_a_choice_changes_and_a_full_screen_space_offers_none() {
        let header = |chosen_by, desktop| {
            let tiling = Tiling {
                chosen_by,
                ..Tiling::default()
            };
            layouts(&tiling, DISPLAY, desktop).swap_remove(0)
        };
        assert_eq!(
            header(ChosenBy::General, 2),
            MenuItem::header(tr!("layout-for-every-domain"))
        );
        assert_eq!(
            header(ChosenBy::Rules, 2),
            MenuItem::header(tr!("layout-rule-for-desktop", desktop = "2"))
        );
        assert_eq!(
            header(ChosenBy::Individual, 0),
            MenuItem::header(tr!("layout-not-in-full-screen"))
        );
        let full_screen = layouts(&Tiling::default(), DISPLAY, 0);
        assert!(choices(&full_screen).iter().all(|choice| !choice.3));
    }

    #[test]
    fn a_choice_names_its_desktop_and_its_display_whatever_the_display_is_called() {
        let items = layouts(&Tiling::default(), DISPLAY, 12);
        let Some(MenuItem::Action { id, .. }) = items.last() else {
            panic!("the last item is a layout");
        };
        assert_eq!(
            chosen_layout(id),
            Some((DISPLAY.to_owned(), 12, "one-at-a-time".to_owned()))
        );
        assert_eq!(chosen_layout("window:1"), None);
    }
}
