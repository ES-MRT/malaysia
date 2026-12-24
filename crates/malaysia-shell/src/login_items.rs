use std::io::Result;

use crate::apps::App;

pub fn run() -> Result<()> {
    let opened: Vec<_> = cursetools::login_items::login_items()?
        .into_iter()
        .map(|entry| App::from(entry).open_without_token(&[]))
        .collect();
    for app in opened {
        let _ = app.join();
    }
    Ok(())
}
