use bk::extension::connection;
use config::StageManager;
use freya_core::prelude::*;
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use services::bus::Feed;
use torin::prelude::Area;
use zbus::message::Type;
use zbus::{MatchRule, MessageStream};

use super::animated::checked;
use super::extras::menu;
use crate::localize::tr;
use crate::shared::base::apps::{App, settings_pane, toggle_stage_manager};
use crate::shared::base::bus::domain_changes;
use crate::shared::orders::SPACES;
use crate::shared::status::item::{Opened, show};
use crate::shared::status::menu::Row;

pub(super) fn watch(sender: UnboundedSender<Feed<StageManager>>) {
    let mut changes = domain_changes(StageManager::DOMAIN);
    while sender
        .unbounded_send(Feed::Ready(StageManager::load()))
        .is_ok()
        && async_io::block_on(changes.next()).is_some()
    {}
}

pub(super) fn rows(
    StageManager {
        enabled,
        recent_apps,
        ..
    }: StageManager,
) -> Vec<Row> {
    vec![
        checked(tr!("cc-stage-manager"), enabled, toggle_stage_manager),
        checked(tr!("stage-recent-apps"), recent_apps, move || {
            if let Err(error) = config::store(StageManager::DOMAIN, "recent-apps", !recent_apps) {
                eprintln!("the recent apps of Stage Manager were not saved: {error}");
            }
        }),
        Row::Separator,
        Row::action(tr!("tiling-settings"), || settings_pane("desktop-dock")),
    ]
}

pub(super) fn use_pile_menu(connector: String, opened: Opened) {
    use_hook(move || {
        spawn(async move {
            if let Err(error) = follow_pile_menu(&connector, opened).await {
                eprintln!("the thumbnails of Stage Manager have no menu: {error}");
            }
        })
    });
}

async fn follow_pile_menu(connector: &str, opened: Opened) -> zbus::Result<()> {
    let wanted = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SPACES.name)?
        .path(SPACES.path)?
        .interface(SPACES.interface)?
        .member("PileMenu")?
        .arg(0, connector)?
        .build();
    let mut wanted = MessageStream::for_match_rule(wanted, &connection().await?, None).await?;
    while let Some(message) = wanted.next().await {
        let Ok((_, set, app, x, y)) = message?
            .body()
            .deserialize::<(String, u32, String, i32, i32)>()
        else {
            continue;
        };
        let area = Area::new((x as f32, y as f32).into(), (1.0, 1.0).into());
        let hide = (!app.is_empty()).then(|| match App::find(&app) {
            Some(App { name, .. }) => tr!("hide-app", app = name),
            None => tr!("hide").to_owned(),
        });
        let open = menu(move || pile_rows(set, hide.as_deref()));
        show(opened, "pile-menu".to_owned(), area, &open);
    }
    Ok(())
}

fn pile_rows(set: u32, hide: Option<&str>) -> Vec<Row> {
    let row = |label: &str, deed: &'static str| Row::action(label, move || arrange(set, deed));
    let hide = hide.map(|label| row(label, "hide"));
    [
        row(tr!("stage-add"), "join"),
        row(tr!("stage-close"), "close"),
    ]
    .into_iter()
    .chain(hide)
    .collect()
}

fn arrange(set: u32, deed: &'static str) {
    std::thread::spawn(move || {
        if let Err(error) = SPACES.call("ArrangePile", &(set, deed)) {
            eprintln!("the thumbnail stays as it was: {error}");
        }
    });
}
