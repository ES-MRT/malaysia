use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use malaysia_config::{Change, Privacy};
use zbus::MatchRule;
use zbus::blocking::MessageIterator;
use zbus::message::Type;

use crate::Server;
use crate::catalog::{INTERFACE, provider_files};

const PROVIDER_POLL: Duration = Duration::from_secs(2);

pub fn start(server: &Arc<Server>) {
    let signalled = Arc::clone(server);
    std::thread::spawn(move || {
        if let Err(error) = follow_signals(&signalled) {
            eprintln!("ToolsChanged is not followed: {error}");
        }
    });
    let polled = Arc::clone(server);
    std::thread::spawn(move || follow_provider_files(&polled));
    let configured = Arc::clone(server);
    let last = Mutex::new(granted());
    malaysia_config::subscribe(move |change| {
        if !matches!(change, Change::Keys { domain, .. } if domain == "privacy") {
            return;
        }
        let now = granted();
        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
        if *last != now {
            *last = now;
            configured.tools_changed();
        }
    });
}

fn granted() -> (bool, Vec<String>) {
    let privacy = Privacy::load();
    let allowed = privacy
        .agent_apps
        .into_iter()
        .filter(|(_, app)| app.allowed)
        .map(|(app_id, _)| app_id)
        .collect();
    (privacy.agent_control, allowed)
}

fn follow_signals(server: &Server) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(INTERFACE)?
        .member("ToolsChanged")?
        .build();
    for _ in MessageIterator::for_match_rule(rule, &server.bus, None)? {
        server.tools_changed();
    }
    Ok(())
}

fn follow_provider_files(server: &Server) {
    let mut seen = stamps();
    loop {
        std::thread::sleep(PROVIDER_POLL);
        let now = stamps();
        if now != seen {
            seen = now;
            server.tools_changed();
        }
    }
}

fn stamps() -> Vec<(PathBuf, Option<SystemTime>)> {
    provider_files()
        .into_iter()
        .map(|path| {
            let modified = path.metadata().and_then(|meta| meta.modified()).ok();
            (path, modified)
        })
        .collect()
}
