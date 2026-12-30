use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use zbus::fdo;
use zbus::message::Header;

use crate::agent::caller;

const NAME: &str = "org.malaysia.Mouse";
const PATH: &str = "/org/malaysia/Mouse";
const LEASE: Duration = Duration::from_secs(2);
const KEPT: usize = 32;

type Told = (u64, u16, u16, u16, i32);

const NOTHING: Told = (u64::MAX, 0, 0, 0, 0);

static LISTENING: AtomicBool = AtomicBool::new(false);
static FEED: Mutex<Feed> = Mutex::new(Feed {
    until: None,
    next: 0,
    heard: [NOTHING; KEPT],
    moved: 0.0,
});

struct Feed {
    until: Option<Instant>,
    next: u64,
    heard: [Told; KEPT],
    moved: f64,
}

pub fn listening() -> bool {
    LISTENING.load(Ordering::Relaxed)
}

fn listened() -> Option<MutexGuard<'static, Feed>> {
    if !listening() {
        return None;
    }
    let feed = FEED.lock().unwrap_or_else(PoisonError::into_inner);
    if feed.until.is_some_and(|until| Instant::now() < until) {
        return Some(feed);
    }
    LISTENING.store(false, Ordering::Relaxed);
    None
}

pub fn hear(vendor: u16, product: u16, code: u16, value: i32) {
    if let Some(mut feed) = listened() {
        let number = feed.next;
        feed.next += 1;
        feed.heard[number as usize % KEPT] = (number, vendor, product, code, value);
    }
}

pub fn moved(x: f64, y: f64) {
    if let Some(mut feed) = listened() {
        feed.moved += x.hypot(y);
    }
}

struct Service;

#[zbus::interface(name = "org.malaysia.Mouse1")]
impl Service {
    async fn heard(
        &self,
        since: u64,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] bus: &zbus::Connection,
    ) -> fdo::Result<(u64, Vec<Told>, f64)> {
        caller(bus, &header).await.ok_or_else(|| {
            fdo::Error::AccessDenied("only Malaysia's own programs may hear the mouse".to_owned())
        })?;
        let mut feed = FEED.lock().unwrap_or_else(PoisonError::into_inner);
        feed.until = Some(Instant::now() + LEASE);
        LISTENING.store(true, Ordering::Relaxed);
        let mut told: Vec<Told> = feed
            .heard
            .iter()
            .copied()
            .filter(|told| told.0 >= since && *told != NOTHING)
            .collect();
        told.sort_unstable_by_key(|heard| heard.0);
        Ok((feed.next, told, feed.moved))
    }
}

pub fn serve() -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .serve_at(PATH, Service)?
        .build()
}
