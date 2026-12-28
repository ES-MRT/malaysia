use std::collections::HashSet;
use std::time::Duration;

use config::InternetAccounts;
use services::account_facts::space;
use services::bus::session;
use services::goa::{self, Service};

use crate::localize::tr;
use crate::menubar::control_center::notify;

const FIRST_LOOK: Duration = Duration::from_secs(5 * 60);
const LOOK_AGAIN: Duration = Duration::from_secs(6 * 60 * 60);
const ICON: &str = "org.malaysia.Settings";

pub fn start() {
    std::thread::spawn(|| {
        let mut told = HashSet::new();
        std::thread::sleep(FIRST_LOOK);
        loop {
            if InternetAccounts::load().space_notice
                && let Err(error) = look(&mut told)
            {
                eprintln!("the space of the accounts was not read: {error}");
            }
            std::thread::sleep(LOOK_AGAIN);
        }
    });
}

fn look(told: &mut HashSet<String>) -> zbus::Result<()> {
    let bus = session()?;
    for account in goa::accounts(&bus)? {
        if account.address_of(Service::Files).is_none() || account.attention {
            continue;
        }
        let Some(space) = space(&bus, &account) else {
            continue;
        };
        if !space.is_low() {
            told.remove(&account.name);
        } else if told.insert(account.name.clone()) {
            notify(
                tr!("pane-internet-accounts"),
                ICON,
                &tr!("low-space-title", name = account.name.clone()),
                &tr!(
                    "low-space-detail",
                    used = ctappearance::byte_count(space.used),
                    size = ctappearance::byte_count(space.size)
                ),
            )?;
        }
    }
    Ok(())
}
