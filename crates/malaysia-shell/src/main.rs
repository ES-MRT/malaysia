mod apps;
mod dock;
mod haibara;
mod layer;
mod localize {
    bk::localize!();
}
mod menubar;
mod toplevels;

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        report(panic);
        std::process::abort();
    }));
    match std::env::args().nth(1).as_deref() {
        Some("menubar") => Ok(menubar::run()?),
        Some("dock") => Ok(dock::run()?),
        Some("haibara") => match std::env::args().nth(2).as_deref() {
            Some("--apps") => Ok(haibara::show_apps()?),
            _ => Ok(haibara::run()?),
        },
        _ => Err("usage: malaysia-shell menubar|dock|haibara [--apps]".into()),
    }
}
