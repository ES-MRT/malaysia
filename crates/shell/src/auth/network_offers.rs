use std::collections::HashMap;
use std::time::Duration;

use config::{AskToJoinNetworks, Wifi};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use services::bus::{Feed, session, system};
use services::nm::{self, Link, Network, Nm, Security, WIREGUARD};
use zbus::zvariant::Value;

use crate::localize::tr;
use crate::shared::base::apps::settings_pane;

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const OPEN: &str = "default";
const JOIN: &str = "join";
const CHANCE_TO_JOIN: Duration = Duration::from_secs(15);

fn is_online(nm: &Nm) -> bool {
    nm.services
        .iter()
        .any(|service| service.link == Link::Connected)
}

fn offer(nm: &Nm) -> Option<&Network> {
    let idle = nm.wifi_enabled
        && nm.current.is_none()
        && nm
            .hotspot
            .as_ref()
            .is_none_or(|hotspot| hotspot.active.is_none())
        && !is_online(nm)
        && nm.networks.iter().all(|network| network.profile.is_none());
    nm.networks
        .iter()
        .filter(|_| idle)
        .max_by_key(|network| network.bars)
}

pub fn start() {
    std::thread::spawn(|| {
        let (sender, mut feeds) = unbounded();
        std::thread::spawn(move || nm::watch(sender));
        async_io::block_on(async {
            let (mut was_online, mut offered) = (false, false);
            while let Some(feed) = feeds.next().await {
                let Feed::Ready(nm) = feed else {
                    continue;
                };
                let online = is_online(&nm);
                if online && !was_online {
                    connect_vpns(&nm);
                }
                was_online = online;
                match offer(&nm) {
                    Some(_) if !offered => {
                        offered = true;
                        std::thread::spawn(offer_later);
                    }
                    Some(_) => {}
                    None if online || nm.current.is_some() || !nm.wifi_enabled => offered = false,
                    None => {}
                }
            }
        });
    });
}

fn connect_vpns(nm: &Nm) {
    for vpn in &nm.vpns {
        if vpn.automatic && vpn.kind != WIREGUARD && vpn.link == Link::Disconnected {
            let connected = system().and_then(|bus| nm::activate(&bus, &vpn.profile));
            if let Err(error) = connected {
                eprintln!("a VPN did not connect by itself: {error}");
            }
        }
    }
}

fn offer_later() {
    std::thread::sleep(CHANCE_TO_JOIN);
    let choice = Wifi::load().ask_to_join_networks;
    let shown = system().and_then(|bus| nm::now(&bus)).and_then(|nm| {
        match (choice, offer(&nm), nm.wifi.clone()) {
            (AskToJoinNetworks::Off, ..) | (_, None, _) | (_, _, None) => Ok(()),
            (choice, Some(network), Some(device)) => {
                let joins =
                    choice == AskToJoinNetworks::Ask && network.security != Security::Enterprise;
                match notify(network, joins)?.as_deref() {
                    Some(JOIN) => system()
                        .and_then(|bus| nm::join(&bus, nm::first_time(device, network)))
                        .map(drop),
                    Some(_) => {
                        settings_pane("wifi");
                        Ok(())
                    }
                    None => Ok(()),
                }
            }
        }
    });
    if let Err(error) = shown {
        eprintln!("the available networks were not offered: {error}");
    }
}

fn notify(network: &Network, joins: bool) -> zbus::Result<Option<String>> {
    let bus = session()?;
    let notifications =
        zbus::blocking::Proxy::new(&bus, NOTIFICATIONS, NOTIFICATIONS_PATH, NOTIFICATIONS)?;
    let signals = notifications.receive_all_signals()?;
    let (title, body, actions) = match joins {
        true => (
            tr!("offer-join-title", network = network.name.clone()),
            tr!("offer-join-detail"),
            vec![OPEN, tr!("wifi-settings"), JOIN, tr!("ask-connect")],
        ),
        false => (
            tr!("offer-networks-title").to_owned(),
            tr!("offer-networks-detail"),
            vec![OPEN, tr!("wifi-settings")],
        ),
    };
    let own: u32 = notifications.call(
        "Notify",
        &(
            tr!("wifi"),
            0u32,
            "network-wireless",
            title,
            body,
            actions,
            HashMap::<&str, Value>::new(),
            -1i32,
        ),
    )?;
    for signal in signals {
        let header = signal.header();
        match header.member().map(|member| member.as_str()) {
            Some("ActionInvoked") => {
                let (id, action): (u32, String) = signal.body().deserialize()?;
                if id == own {
                    return Ok(Some(action));
                }
            }
            Some("NotificationClosed") => {
                let (id, _reason): (u32, u32) = signal.body().deserialize()?;
                if id == own {
                    return Ok(None);
                }
            }
            _ => {}
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::OwnedObjectPath;

    #[test]
    fn a_network_is_offered_only_with_none_joined_and_none_known_in_range() {
        let network = |bars, known: bool| Network {
            name: String::new(),
            ssid: vec![bars],
            bars,
            security: Security::Open,
            access_point: OwnedObjectPath::default(),
            profile: known.then(OwnedObjectPath::default),
        };
        let mut nm = Nm {
            wifi_enabled: true,
            networks: vec![network(1, false), network(3, false)],
            ..Nm::default()
        };
        assert_eq!(offer(&nm).map(|network| network.bars), Some(3));
        nm.networks.push(network(2, true));
        assert!(offer(&nm).is_none());
        nm.networks.pop();
        nm.wifi_enabled = false;
        assert!(offer(&nm).is_none());
    }
}
