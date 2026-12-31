use std::path::PathBuf;

use bk::extension::connection;
use bk::platform::PopupHandle;
use bk::style::text;
use bk::symbol::{Image, Symbol};
use bk::theme::color;
use ctdesign::{BODY, Rgba, SUBHEADLINE};
use design::{
    ACTIVITY_BUTTON, ACTIVITY_BUTTON_FILL, ACTIVITY_GAP, ACTIVITY_GLYPH, ACTIVITY_ICON,
    ACTIVITY_INSET_X, ACTIVITY_PADDING_Y, ACTIVITY_ROW, ACTIVITY_SEPARATOR_INSET, ACTIVITY_WIDTH,
};
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use services::bus::{Feed, get};
use torin::prelude::{Alignment, Area, Content, Direction, Gaps, Position, Size};
use zbus::fdo::DBusProxy;

use super::agent;
use crate::localize::tr;
use crate::shared::base::apps::{App as DesktopApp, generic_icon, settings_pane};
use crate::shared::base::bus::{Named, properties};
use crate::shared::orders::RECORDER;
use crate::shared::status::capsule::{self, palette};
use crate::shared::status::item::use_fitted;

const DICTATION: &str = "malaysia-dictation";
const PREFIX: &str = "org.malaysia.Mcp.";
const PATH: &str = "/org/malaysia/Activity";
const INTERFACE: &str = "org.malaysia.Activity1";
const POINTER: &str = "org.malaysia.Accessibility";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Agent {
    client: String,
    accessed: Vec<String>,
}

#[derive(Debug, PartialEq)]
enum Access {
    Control,
    Microphone,
    Screen,
    Tools(String, usize),
}

#[derive(Clone, PartialEq)]
pub(super) struct Use {
    icon: Option<PathBuf>,
    name: String,
    line: String,
    pane: &'static str,
    stops_agent: bool,
}

pub(super) fn watch(sender: UnboundedSender<Feed<Vec<Agent>>>) {
    async_io::block_on(async {
        if let Err(error) = follow(&sender).await {
            eprintln!("the AI apps' activity is not followed: {error}");
            let _ = sender.unbounded_send(Feed::Missing);
        }
    });
}

async fn follow(sender: &UnboundedSender<Feed<Vec<Agent>>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let dbus = DBusProxy::new(&bus).await?;
    let mut agents = Named::follow(&bus, PATH, PREFIX).await?;
    loop {
        let mut found = Vec::new();
        let names = dbus.list_names().await?;
        for name in names.iter().filter(|name| name.starts_with(PREFIX)) {
            if let Some(activity) = properties(&bus, name, PATH, INTERFACE).await {
                found.push(Agent {
                    client: get(&activity, "Client").unwrap_or_default(),
                    accessed: get(&activity, "Accessed").unwrap_or_default(),
                });
            }
        }
        if sender.unbounded_send(Feed::Ready(found)).is_err() || agents.changed().await.is_none() {
            return Ok(());
        }
    }
}

fn accesses(
    microphones: &[String],
    captures: &[String],
    controlled: bool,
    agents: &[Agent],
) -> Vec<(String, Access)> {
    let drives =
        |agent: &Agent| controlled && agent.accessed.last().is_some_and(|app| app == POINTER);
    let mut found = Vec::new();
    if controlled && !agents.iter().any(drives) {
        found.push((String::new(), Access::Control));
    }
    found.extend(agents.iter().filter_map(|agent| {
        let (latest, earlier) = agent.accessed.split_last()?;
        let access = match drives(agent) {
            true => Access::Control,
            false => Access::Tools(latest.clone(), earlier.len()),
        };
        Some((agent.client.clone(), access))
    }));
    found.extend(
        microphones
            .iter()
            .cloned()
            .map(|app| (app, Access::Microphone)),
    );
    found.extend(
        captures
            .iter()
            .cloned()
            .map(|program| (program, Access::Screen)),
    );
    found
}

pub(super) fn uses(
    microphones: &[String],
    captures: &[String],
    controlled: bool,
    agents: &[Agent],
) -> Vec<Use> {
    let found = accesses(microphones, captures, controlled, agents);
    if found.is_empty() {
        return Vec::new();
    }
    let installed = DesktopApp::installed();
    found
        .into_iter()
        .map(|(who, access)| {
            let who = match (&access, who.as_str()) {
                (Access::Microphone, DICTATION) => tr!("activity-dictation").to_owned(),
                (Access::Screen, RECORDER) => tr!("screenshot-toolbar").to_owned(),
                (Access::Screen, "") => tr!("cc-screen-recording").to_owned(),
                (Access::Control | Access::Tools(..), "") => tr!("activity-ai-app").to_owned(),
                _ => who,
            };
            let app = installed.iter().find(|app| {
                let id = app.id.rsplit('.').next().unwrap_or_default();
                app.name.eq_ignore_ascii_case(&who) || id.eq_ignore_ascii_case(&who)
            });
            let stops_agent = access == Access::Control;
            let (line, pane) = match access {
                Access::Control => (tr!("activity-control").to_owned(), "assistant"),
                Access::Microphone => (tr!("activity-microphone").to_owned(), "privacy"),
                Access::Screen => (
                    tr!("activity-screen").to_owned(),
                    "privacy-screen-recording",
                ),
                Access::Tools(latest, earlier) => {
                    let latest = DesktopApp::find(&latest).map_or(latest, |app| app.name);
                    let line = match earlier {
                        0 => tr!("activity-accessed", app = latest.as_str()),
                        more => tr!(
                            "activity-accessed-more",
                            app = latest.as_str(),
                            count = more
                        ),
                    };
                    (line, "assistant-apps")
                }
            };
            Use {
                icon: app.and_then(DesktopApp::icon).or_else(generic_icon),
                name: app.map_or(who, |app| app.name.clone()),
                line,
                pane,
                stops_agent,
            }
        })
        .collect()
}

pub(super) fn panel_size(rows: usize) -> (f32, f32) {
    (
        ACTIVITY_WIDTH,
        2.0 * ACTIVITY_PADDING_Y + rows as f32 * ACTIVITY_ROW,
    )
}

pub(super) struct Activity {
    pub(super) area: Area,
    pub(super) uses: Memo<Vec<Use>>,
}

impl App for Activity {
    fn render(&self) -> impl IntoElement {
        let uses = self.uses.read().clone();
        let size = panel_size(uses.len());
        use_fitted(self.area, size);
        let panel = capsule::panel(size);
        let shown = self.uses;
        use_side_effect(move || {
            if shown.read().is_empty() {
                PopupHandle::get().close();
            }
        });
        let rows = uses.into_iter().enumerate().map(|(index, each)| {
            let pane = each.pane;
            let icon = each.icon.map(|icon| {
                Image::contents_of_file(icon)
                    .size(ACTIVITY_ICON)
                    .app_icon()
                    .into_element()
            });
            let stop = each
                .stops_agent
                .then(|| button(Symbol::StopFill, tr!("activity-stop"), agent::release));
            let settings = button(Symbol::Gear, tr!("settings-word"), move || {
                PopupHandle::get().close();
                settings_pane(pane)
            });
            row(index, icon, each.name, each.line)
                .maybe_child(stop)
                .child(settings)
        });
        panel
            .padding(Gaps::new_symmetric(ACTIVITY_PADDING_Y, 0.0))
            .children(rows.map(Element::from))
    }
}

pub(super) fn row(index: usize, icon: Option<Element>, name: String, line: String) -> Rect {
    let menu = palette();
    let separator = (index > 0).then(|| {
        rect()
            .position(Position::new_absolute().top(0.0).left(0.0))
            .width(Size::fill())
            .padding(Gaps::new_symmetric(0.0, ACTIVITY_SEPARATOR_INSET))
            .child(
                rect()
                    .width(Size::fill())
                    .height(Size::px(menu.separator_height))
                    .background(color(menu.separator_color)),
            )
    });
    rect()
        .width(Size::fill())
        .height(Size::px(ACTIVITY_ROW))
        .padding(Gaps::new_symmetric(0.0, ACTIVITY_INSET_X))
        .direction(Direction::Horizontal)
        .content(Content::flex())
        .cross_align(Alignment::Center)
        .spacing(ACTIVITY_GAP)
        .maybe_child(separator)
        .maybe_child(icon)
        .child(
            rect()
                .width(Size::flex(1.0))
                .child(text(name, BODY, menu.fg).text_overflow(TextOverflow::Ellipsis))
                .child(
                    text(line, SUBHEADLINE, menu.shortcut_color)
                        .text_overflow(TextOverflow::Ellipsis),
                ),
        )
}

pub(super) fn button(
    symbol: Symbol,
    label: impl Into<String>,
    pressed: impl Fn() + 'static,
) -> Rect {
    let image = Image::system(symbol)
        .size(ACTIVITY_GLYPH)
        .color(palette().fg);
    round_button(image, ACTIVITY_BUTTON, ACTIVITY_BUTTON_FILL, label, pressed)
}

pub(super) fn round_button(
    image: Image,
    side: f32,
    fill: Rgba,
    label: impl Into<String>,
    pressed: impl Fn() + 'static,
) -> Rect {
    rect()
        .a11y_role(AccessibilityRole::Button)
        .a11y_alt(label)
        .width(Size::px(side))
        .height(Size::px(side))
        .corner_radius(side / 2.0)
        .background(color(fill))
        .center()
        .on_press(move |event: Event<PressEventData>| {
            event.stop_propagation();
            pressed()
        })
        .child(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(client: &str, accessed: &[&str]) -> Agent {
        Agent {
            client: client.to_owned(),
            accessed: accessed.iter().map(|app| (*app).to_owned()).collect(),
        }
    }

    #[test]
    fn ai_apps_keep_their_place_and_the_one_that_last_called_the_pointer_holds_control() {
        let agents = [
            agent("Codex", &["org.malaysia.Settings", "org.malaysia.Fushi"]),
            agent("Claude", &["org.malaysia.Fushi", POINTER]),
            agent("Idle", &[]),
        ];
        let listed = accesses(&["Boom".to_owned()], &["obs".to_owned()], true, &agents);
        assert_eq!(
            listed,
            [
                (
                    "Codex".to_owned(),
                    Access::Tools("org.malaysia.Fushi".to_owned(), 1)
                ),
                ("Claude".to_owned(), Access::Control),
                ("Boom".to_owned(), Access::Microphone),
                ("obs".to_owned(), Access::Screen),
            ]
        );
    }

    #[test]
    fn control_nobody_claims_is_listed_without_a_name_and_no_control_lists_only_the_tools() {
        let agents = [agent("Claude", &[POINTER])];
        assert_eq!(
            accesses(&[], &[], true, &[]),
            [(String::new(), Access::Control)]
        );
        assert_eq!(
            accesses(&[], &[], false, &agents),
            [("Claude".to_owned(), Access::Tools(POINTER.to_owned(), 0))]
        );
        assert!(accesses(&[], &[], false, &[]).is_empty());
    }
}
