use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use zbus::MatchRule;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type;

const NOTIFICATIONS: &str = "org.malaysia.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/malaysia/Notifications";
const BANNER_SHOWN: &str = "BannerShown";
const QUEUED: usize = 8;

pub fn follow() -> Arc<AtomicBool> {
    let shown = Arc::new(AtomicBool::new(false));
    let told = shown.clone();
    thread::spawn(move || {
        if let Err(error) = listen(&told) {
            eprintln!("controllers do not hear notifications: {error}");
        }
    });
    shown
}

fn listen(shown: &AtomicBool) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(NOTIFICATIONS)?
        .path(NOTIFICATIONS_PATH)?
        .interface(NOTIFICATIONS)?
        .member(BANNER_SHOWN)?
        .build();
    let bus = Connection::session()?;
    for signal in MessageIterator::for_match_rule(rule, &bus, Some(QUEUED))? {
        signal?;
        shown.store(true, Ordering::Relaxed);
    }
    Ok(())
}
