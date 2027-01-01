use std::borrow::Cow;
use std::path::PathBuf;

use config::AlertStyle;
use design::{
    NOTIFICATION_BANNER_MS, NOTIFICATION_KEPT, NOTIFICATION_KEPT_PER_APP, NOTIFICATION_MAX_BANNERS,
};
use freya_core::prelude::Bytes;
use quick_xml::escape::unescape;

pub const DEFAULT_ACTION: &str = "default";
pub const INLINE_REPLY: &str = "inline-reply";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Alert {
    None,
    Temporary,
    TemporaryFor(u64),
    Persistent,
}

pub fn alert(style: AlertStyle, desktop: bool, critical: bool, expire_timeout: i32) -> Alert {
    match (style, desktop || critical, critical, expire_timeout) {
        (_, false, ..) => Alert::None,
        (_, _, true, _) | (AlertStyle::Persistent, ..) | (AlertStyle::Temporary, _, _, 0) => {
            Alert::Persistent
        }
        (AlertStyle::Temporary, _, _, 1..) => Alert::TemporaryFor(expire_timeout as u64),
        (AlertStyle::Temporary, ..) => Alert::Temporary,
    }
}

impl Alert {
    pub fn millis(self) -> Option<u64> {
        match self {
            Alert::Temporary => Some(NOTIFICATION_BANNER_MS),
            Alert::TemporaryFor(millis) => Some(millis),
            Alert::None | Alert::Persistent => None,
        }
    }
}

#[derive(Clone, PartialEq)]
pub enum Picture {
    File(PathBuf),
    Pixels(u32, u32, Bytes),
}

pub struct Raw<'a> {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub channels: usize,
    pub bytes: &'a [u8],
}

impl Raw<'_> {
    pub fn shrunk(&self, side: usize) -> Option<Picture> {
        let last = self
            .height
            .checked_sub(1)?
            .checked_mul(self.stride)?
            .checked_add(self.width.checked_mul(self.channels)?)?;
        if self.width == 0 || !matches!(self.channels, 3 | 4) || last > self.bytes.len() {
            return None;
        }
        let step = self.width.max(self.height).div_ceil(side).max(1);
        let (width, height) = (self.width.div_ceil(step), self.height.div_ceil(step));
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in (0..self.height).step_by(step) {
            for column in (0..self.width).step_by(step) {
                let at = row * self.stride + column * self.channels;
                pixels.extend_from_slice(&self.bytes[at..at + 3]);
                pixels.push(match self.channels {
                    4 => self.bytes[at + 3],
                    _ => u8::MAX,
                });
            }
        }
        Some(Picture::Pixels(width as u32, height as u32, pixels.into()))
    }
}

#[derive(Clone, PartialEq)]
pub struct Notification {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub icon: Option<PathBuf>,
    pub picture: Option<Picture>,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub posted: u64,
    pub post: u64,
    pub critical: bool,
    pub resident: bool,
    pub reply_placeholder: String,
    pub alert: Alert,
    pub kept: bool,
    pub grouped: bool,
    pub sounds: bool,
}

impl Notification {
    pub fn has_default_action(&self) -> bool {
        self.actions
            .iter()
            .step_by(2)
            .any(|key| key == DEFAULT_ACTION)
    }

    pub fn can_reply(&self) -> bool {
        self.actions
            .iter()
            .step_by(2)
            .any(|key| key == INLINE_REPLY)
    }

    pub fn buttons(&self) -> Vec<(&str, &str)> {
        self.actions
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|[key, _]| key != DEFAULT_ACTION && key != INLINE_REPLY)
            .map(|[key, label]| (key.as_str(), label.as_str()))
            .collect()
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Store {
    pub notifications: Vec<Notification>,
    pub banners: Vec<u32>,
    pub center_open: bool,
    pub replying: Option<u32>,
    posts: u64,
}

impl Store {
    pub fn post(&mut self, mut notification: Notification) -> u64 {
        self.posts += 1;
        notification.post = self.posts;
        let (id, alert) = (notification.id, notification.alert);
        let app_id = notification.app_id.clone();
        self.notifications.retain(|kept| kept.id != id);
        self.notifications.insert(0, notification);
        let (mut seen, mut total) = (0, 0);
        self.notifications.retain(|kept| {
            seen += usize::from(kept.app_id == app_id);
            let newest = total < NOTIFICATION_KEPT
                && (kept.app_id != app_id || seen <= NOTIFICATION_KEPT_PER_APP);
            let stays = newest || self.replying == Some(kept.id);
            total += usize::from(stays);
            stays
        });
        self.banners.retain(|banner| *banner != id);
        match alert != Alert::None && !self.center_open {
            true => self.banners.insert(0, id),
            false => self.notifications.retain(|kept| kept.id != id || kept.kept),
        }
        self.forget_missing_banners();
        while self.banners.len() > NOTIFICATION_MAX_BANNERS {
            let Some(oldest) = self.banners.iter().rposition(|banner| {
                self.replying != Some(*banner)
                    && self
                        .find(*banner)
                        .is_some_and(|kept| kept.alert != Alert::Persistent)
            }) else {
                break;
            };
            self.banners.remove(oldest);
        }
        self.posts
    }

    pub fn remove(&mut self, ids: &[u32]) {
        self.notifications.retain(|kept| !ids.contains(&kept.id));
        self.forget_missing_banners();
    }

    pub fn find(&self, id: u32) -> Option<&Notification> {
        self.notifications.iter().find(|kept| kept.id == id)
    }

    pub fn dismiss_banner(&mut self, id: u32, post: u64) -> bool {
        let Some(kept) = self.find(id).filter(|kept| kept.post == post) else {
            return false;
        };
        let forgotten = !kept.kept;
        self.banners.retain(|banner| *banner != id);
        if forgotten {
            self.remove(&[id]);
        }
        forgotten
    }

    pub fn set_center_open(&mut self, open: bool) {
        self.center_open = open;
        if open {
            self.banners.clear();
            self.notifications.retain(|kept| kept.kept);
        }
    }

    pub fn groups(&self) -> Vec<Vec<&Notification>> {
        grouped(self.notifications.iter())
    }

    pub fn banner_groups(&self) -> Vec<Vec<&Notification>> {
        grouped(
            self.notifications
                .iter()
                .filter(|kept| self.banners.contains(&kept.id)),
        )
    }

    pub fn all_ids(&self) -> Vec<u32> {
        self.notifications.iter().map(|kept| kept.id).collect()
    }

    fn forget_missing_banners(&mut self) {
        let notifications = &self.notifications;
        self.banners
            .retain(|banner| notifications.iter().any(|kept| kept.id == *banner));
    }
}

fn grouped<'a>(
    notifications: impl Iterator<Item = &'a Notification>,
) -> Vec<Vec<&'a Notification>> {
    let mut groups: Vec<Vec<&Notification>> = Vec::new();
    for notification in notifications {
        match groups
            .iter_mut()
            .find(|group| notification.grouped && group[0].app_id == notification.app_id)
        {
            Some(group) => group.push(notification),
            None => groups.push(vec![notification]),
        }
    }
    groups
}

pub enum Age {
    Now,
    Minutes(u64),
    Hours(u64),
    Days(u64),
}

pub fn age(posted: u64, now: u64) -> Age {
    let minutes = now.saturating_sub(posted) / 60;
    match minutes {
        0 => Age::Now,
        1..60 => Age::Minutes(minutes),
        60..1440 => Age::Hours(minutes / 60),
        _ => Age::Days(minutes / 1440),
    }
}

pub fn plain_text(markup: &str) -> String {
    let mut text = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(start) = rest.find(['<', '&']) {
        text.push_str(&rest[..start]);
        rest = &rest[start..];
        let read = if rest.starts_with('&') {
            rest.find(';')
                .and_then(|end| Some((unescape(&rest[..=end]).ok()?, end + 1)))
        } else {
            let named =
                rest[1..].starts_with(|next: char| next == '/' || next.is_ascii_alphabetic());
            rest.find('>')
                .filter(|_| named)
                .map(|end| (Cow::Borrowed(""), end + 1))
        };
        let (read, length) = read.unwrap_or((Cow::Borrowed(&rest[..1]), 1));
        text.push_str(&read);
        rest = &rest[length..];
    }
    text.push_str(rest);
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32, app_id: &str) -> Notification {
        Notification {
            id,
            app_id: app_id.into(),
            app_name: app_id.into(),
            icon: None,
            picture: None,
            summary: String::new(),
            body: String::new(),
            actions: Vec::new(),
            posted: 0,
            post: 0,
            critical: false,
            resident: false,
            reply_placeholder: String::new(),
            alert: Alert::Temporary,
            kept: true,
            grouped: true,
            sounds: true,
        }
    }

    fn ids(store: &Store) -> Vec<u32> {
        store.notifications.iter().map(|kept| kept.id).collect()
    }

    #[test]
    fn a_replacement_moves_to_the_top_and_only_its_own_timer_ends_its_banner() {
        let mut store = Store::default();
        let first = store.post(note(1, "mail"));
        store.post(note(2, "chat"));
        let replacement = store.post(note(1, "mail"));
        store.dismiss_banner(1, first);
        assert_eq!(ids(&store), [1, 2]);
        assert_eq!(store.banners, [1, 2]);
        store.dismiss_banner(1, replacement);
        assert_eq!(store.banners, [2]);
    }

    #[test]
    fn banners_and_the_center_share_one_list() {
        let mut store = Store::default();
        let post = store.post(note(1, "mail"));
        store.dismiss_banner(1, post);
        assert_eq!(ids(&store), [1]);
        store.post(note(2, "mail"));
        store.remove(&[2]);
        assert!(store.banners.is_empty() && ids(&store) == [1]);
    }

    #[test]
    fn opening_the_center_or_a_silenced_notification_keeps_it_out_of_banners() {
        let mut store = Store::default();
        store.post(note(1, "mail"));
        store.set_center_open(true);
        assert!(store.banners.is_empty());
        store.post(note(2, "mail"));
        store.set_center_open(false);
        let mut silenced = note(3, "mail");
        silenced.alert = Alert::None;
        store.post(silenced);
        assert!(store.banners.is_empty());
        assert_eq!(ids(&store), [3, 2, 1]);
    }

    #[test]
    fn only_the_newest_banners_stay_on_screen() {
        let mut store = Store::default();
        for id in 1..=NOTIFICATION_MAX_BANNERS as u32 + 2 {
            store.post(note(id, "chat"));
        }
        assert_eq!(store.banners.len(), NOTIFICATION_MAX_BANNERS);
        assert_eq!(store.banners[0], NOTIFICATION_MAX_BANNERS as u32 + 2);
    }

    #[test]
    fn each_app_keeps_only_its_newest_notifications_and_the_list_its_newest_overall() {
        let mut store = Store::default();
        for id in 1..=NOTIFICATION_KEPT_PER_APP as u32 + 3 {
            store.post(note(id, "chatty"));
        }
        store.post(note(1000, "quiet"));
        assert_eq!(store.groups()[1].len(), NOTIFICATION_KEPT_PER_APP);
        for id in 0..NOTIFICATION_KEPT as u32 + 3 {
            store.post(note(2000 + id, &format!("app-{id}")));
        }
        assert_eq!(store.notifications.len(), NOTIFICATION_KEPT);
    }

    #[test]
    fn groups_gather_each_apps_notifications_in_the_order_of_its_newest() {
        let mut store = Store::default();
        for (id, app) in [(1, "mail"), (2, "chat"), (3, "mail"), (4, "news")] {
            store.post(note(id, app));
        }
        let groups: Vec<Vec<u32>> = store
            .groups()
            .iter()
            .map(|group| group.iter().map(|kept| kept.id).collect())
            .collect();
        assert_eq!(groups, [vec![4], vec![3, 1], vec![2]]);
        store.remove(&[3, 1]);
        assert_eq!(ids(&store), [4, 2]);
        store.remove(&store.all_ids());
        assert!(store.notifications.is_empty());
    }

    #[test]
    fn an_app_whose_notifications_are_not_grouped_keeps_each_one_apart() {
        let mut store = Store::default();
        for id in 1..=2 {
            let mut apart = note(id, "mail");
            apart.grouped = false;
            store.post(apart);
        }
        assert_eq!(store.groups().len(), 2);
    }

    #[test]
    fn a_picture_is_read_past_its_padding_made_small_and_refused_when_it_lies() {
        let raw = |stride, channels, height| Raw {
            width: 2,
            height,
            stride,
            channels,
            bytes: &[1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12],
        };
        let pixels = |raw: Raw, side| match raw.shrunk(side) {
            Some(Picture::Pixels(width, height, pixels)) => Some((width, height, pixels.to_vec())),
            _ => None,
        };
        assert_eq!(
            pixels(raw(8, 3, 2), 2),
            Some((
                2,
                2,
                vec![1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]
            ))
        );
        assert_eq!(pixels(raw(8, 3, 2), 1), Some((1, 1, vec![1, 2, 3, 255])));
        assert_eq!(pixels(raw(8, 3, 3), 2), None);
        assert_eq!(pixels(raw(8, 2, 2), 2), None);
        assert_eq!(pixels(raw(usize::MAX, 3, 2), 2), None);
    }

    #[test]
    fn only_a_key_named_default_is_the_default_action() {
        let mut opened = note(1, "mail");
        opened.actions = vec![
            "reply".into(),
            "default".into(),
            "default".into(),
            "Open".into(),
        ];
        assert!(opened.has_default_action());
        opened.actions.drain(2..);
        assert!(!opened.has_default_action());
    }

    #[test]
    fn ages_read_as_now_minutes_hours_and_days() {
        assert!(matches!(age(100, 159), Age::Now));
        assert!(matches!(age(0, 5 * 60), Age::Minutes(5)));
        assert!(matches!(age(0, 3 * 3600 + 59), Age::Hours(3)));
        assert!(matches!(age(0, 2 * 86_400), Age::Days(2)));
        assert!(matches!(age(500, 100), Age::Now));
    }

    #[test]
    fn markup_is_read_as_plain_text() {
        assert_eq!(
            plain_text("<b>Hi</b> &amp; <i>bye</i> &lt;3"),
            "Hi & bye <3"
        );
    }

    #[test]
    fn a_less_than_sign_that_opens_no_tag_and_an_ampersand_that_opens_no_entity_stay_in_the_text() {
        assert_eq!(plain_text("usage < 10% free"), "usage < 10% free");
        assert_eq!(
            plain_text("AT&T; &#39;&#x41;&#60;i&#62; 1 <b"),
            "AT&T; 'A<i> 1 <b"
        );
    }

    #[test]
    fn the_desktop_switch_style_critical_urgency_and_a_zero_timeout_choose_how_long_a_banner_stays()
    {
        use AlertStyle::*;
        assert_eq!(alert(Temporary, true, false, -1), Alert::Temporary);
        assert_eq!(
            alert(Temporary, true, false, 2000),
            Alert::TemporaryFor(2000)
        );
        assert_eq!(alert(Temporary, true, false, 0), Alert::Persistent);
        assert_eq!(alert(Persistent, true, false, 2000), Alert::Persistent);
        assert_eq!(alert(Persistent, false, false, -1), Alert::None);
        assert_eq!(alert(Temporary, false, true, -1), Alert::Persistent);
        assert_eq!(Alert::Temporary.millis(), Some(NOTIFICATION_BANNER_MS));
        assert_eq!(Alert::Persistent.millis(), Option::None);
    }

    #[test]
    fn persistent_banners_stay_on_screen_however_many_arrive_and_push_out_temporary_ones() {
        let mut store = Store::default();
        store.post(note(1, "news"));
        for id in 2..=5 {
            let mut alerting = note(id, "mail");
            alerting.alert = Alert::Persistent;
            store.post(alerting);
        }
        assert_eq!(store.banners, [5, 4, 3, 2]);
        let groups: Vec<usize> = store.banner_groups().iter().map(Vec::len).collect();
        assert_eq!(groups, [4]);
    }

    #[test]
    fn the_notification_being_answered_stays_however_many_arrive_until_the_answer_ends() {
        let mut store = Store::default();
        store.post(note(1, "chat"));
        store.replying = Some(1);
        for id in 2..=NOTIFICATION_KEPT_PER_APP as u32 + 2 {
            store.post(note(id, "chat"));
        }
        assert_eq!(store.banners.len(), NOTIFICATION_MAX_BANNERS);
        assert_eq!(store.banners.last(), Some(&1));
        assert_eq!(store.notifications.len(), NOTIFICATION_KEPT_PER_APP + 1);
        for id in 0..NOTIFICATION_KEPT as u32 {
            store.post(note(1000 + id, &format!("app-{id}")));
        }
        assert_eq!(store.notifications.len(), NOTIFICATION_KEPT + 1);
        assert!(store.find(1).is_some() && store.banners.contains(&1));
        store.replying = None;
        store.post(note(2000, "chat"));
        assert!(store.find(1).is_none() && !store.banners.contains(&1));
    }

    #[test]
    fn a_banner_of_an_app_kept_out_of_the_center_leaves_with_its_notification() {
        let mut store = Store::default();
        let mut passing = note(1, "mail");
        passing.kept = false;
        let post = store.post(passing);
        assert!(store.dismiss_banner(1, post));
        assert!(store.notifications.is_empty());
        let post = store.post(note(2, "mail"));
        assert!(!store.dismiss_banner(2, post));
        assert_eq!(ids(&store), [2]);
        let mut unseen = note(3, "mail");
        unseen.kept = false;
        unseen.alert = Alert::None;
        store.post(unseen);
        assert_eq!(ids(&store), [2]);
    }

    #[test]
    fn buttons_leave_out_the_default_action_and_the_reply() {
        let mut mail = note(1, "mail");
        mail.actions = [
            "default",
            "Open",
            "archive",
            "Archive",
            "inline-reply",
            "Reply",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(mail.buttons(), [("archive", "Archive")]);
        assert!(mail.can_reply());
    }
}
