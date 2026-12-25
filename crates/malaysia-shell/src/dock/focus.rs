use std::path::PathBuf;

use bk::extension::connection;
use freya_core::prelude::*;
use futures_channel::mpsc::{UnboundedSender, unbounded};
use futures_util::StreamExt;
use malaysia_config::Dock as Settings;

const NAME: &str = "org.malaysia.Dock";
const PATH: &str = "/org/malaysia/Dock";

struct Dock(UnboundedSender<()>);

#[zbus::interface(name = "org.malaysia.Dock")]
impl Dock {
    fn focus(&self) {
        let _ = self.0.unbounded_send(());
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

async fn serve(focuses: UnboundedSender<()>) -> zbus::Result<()> {
    let connection = connection().await?;
    connection.object_server().at(PATH, Dock(focuses)).await?;
    connection.request_name(NAME).await?;
    std::future::pending().await
}

pub fn follow(mut focused: State<Option<usize>>) {
    let (focuses, mut asked) = unbounded();
    std::thread::spawn(move || {
        if let Err(error) = async_io::block_on(serve(focuses)) {
            eprintln!("⌃F3 does not reach the Dock: {error}");
        }
    });
    spawn(async move {
        while asked.next().await.is_some() {
            focused.set(Some(0));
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
