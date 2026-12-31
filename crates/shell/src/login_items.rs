use std::io::Result;

use crate::shared::base::apps::App;

pub fn run() -> Result<()> {
    let opened: Vec<_> = services::login_items::login_items()?
        .into_iter()
        .map(|entry| App::from(entry).open_without_token(&[]))
        .collect();
    for app in opened {
        let _ = app.join();
    }
    Ok(())
}
