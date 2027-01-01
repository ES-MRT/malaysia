use std::path::PathBuf;
use std::time::Instant;

use bk::extension::connection;
use config::Dock as Settings;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use services::bus::on_a_thread;

use super::icon;
use super::motion::Bounces;

use crate::shared::base::apps::App;

const NAME: &str = "org.malaysia.Dock";
const PATH: &str = "/org/malaysia/Dock";

enum Asked {
    Focus,
    Expansion(bool),
    Attention(String),
}

struct Dock(UnboundedSender<Asked>);

#[zbus::interface(name = "org.malaysia.Dock")]
impl Dock {
    fn focus(&self) {
        let _ = self.0.unbounded_send(Asked::Focus);
    }

    fn expansion_opened(&self) {
        let _ = self.0.unbounded_send(Asked::Expansion(true));
    }

    fn expansion_closed(&self) {
        let _ = self.0.unbounded_send(Asked::Expansion(false));
    }

    fn ask_attention(&self, app_id: String) {
        let _ = self.0.unbounded_send(Asked::Attention(app_id));
    }

    fn open_app(&self, app_id: String) {
        match App::find(&app_id) {
            Some(app) => app.open(&[]),
            None => eprintln!("{app_id} is not installed"),
        }
    }

    async fn icon(&self, app_id: String, pixels: u32) -> Vec<u8> {
        on_a_thread(move || icon::png(&app_id, pixels))
            .await
            .unwrap_or_default()
    }

    fn toggle_hiding(&self) {
        if let Err(error) = Settings::store("autohide", !Settings::load().autohide) {
            eprintln!("the Dock hiding was not saved: {error}");
        }
    }

    fn add_folder(&self, path: String) {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            super::menu::keep_folders(&[path], usize::MAX, &Settings::load());
        }
    }
}

async fn serve(calls: UnboundedSender<Asked>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Dock(calls)).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

pub fn follow(
    mut focused: State<Option<usize>>,
    mut expansion: State<bool>,
    mut bounces: State<Bounces>,
) {
    let (calls, mut asked) = unbounded();
    std::thread::spawn(move || {
        if let Err(error) = async_io::block_on(serve(calls)) {
            eprintln!("the compositor does not reach the Dock: {error}");
        }
    });
    spawn(async move {
        while let Some(asked) = asked.next().await {
            match asked {
                Asked::Focus => focused.set(Some(0)),
                Asked::Expansion(open) => expansion.set(open),
                Asked::Attention(id) => bounces.write().ask_attention(id, Instant::now()),
            }
        }
    });
}

pub fn stepped(separators: &[bool], from: usize, forward: bool) -> usize {
    let mut at = from;
    loop {
        let next = match forward {
            true => at + 1,
            false => match at.checked_sub(1) {
                Some(next) => next,
                None => return from,
            },
        };
        match separators.get(next) {
            None => return from,
            Some(true) => at = next,
            Some(false) => return next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_steps_over_separators_and_stays_put_at_either_end() {
        let separators = [false, false, true, false, true, false];
        assert_eq!(stepped(&separators, 1, true), 3);
        assert_eq!(stepped(&separators, 3, false), 1);
        assert_eq!(stepped(&separators, 5, true), 5);
        assert_eq!(stepped(&separators, 0, false), 0);
    }
}
