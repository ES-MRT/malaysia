use std::path::PathBuf;

use ctdesign::{NOTIFICATION_KEPT, NOTIFICATION_KEPT_PER_APP, NOTIFICATION_MAX_BANNERS};

pub const DEFAULT_ACTION: &str = "default";

#[derive(Clone, PartialEq)]
pub struct Notification {
    pub id: u32,
    pub app_id: String,
    pub app_name: String,
    pub icon: Option<PathBuf>,
    pub summary: String,
    pub body: String,
    pub actions: Vec<String>,
    pub posted: u64,
    pub post: u64,
}

impl Notification {
    pub fn has_default_action(&self) -> bool {
        self.actions
            .iter()
            .step_by(2)
            .any(|key| key == DEFAULT_ACTION)
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Store {
    pub notifications: Vec<Notification>,
    pub banners: Vec<u32>,
    pub do_not_disturb: bool,
    pub center_open: bool,
    posts: u64,
}

impl Store {
    pub fn post(&mut self, mut notification: Notification) -> u64 {
        self.posts += 1;
        notification.post = self.posts;
        let id = notification.id;
        let app_id = notification.app_id.clone();
        self.notifications.retain(|kept| kept.id != id);
        self.notifications.insert(0, notification);
        let mut seen = 0;
        self.notifications.retain(|kept| {
            seen += usize::from(kept.app_id == app_id);
            kept.app_id != app_id || seen <= NOTIFICATION_KEPT_PER_APP
        });
        self.notifications.truncate(NOTIFICATION_KEPT);
        self.banners.retain(|banner| *banner != id);
        if !self.do_not_disturb && !self.center_open {
            self.banners.insert(0, id);
            self.banners.truncate(NOTIFICATION_MAX_BANNERS);
        }
        self.forget_missing_banners();
        self.posts
    }

    pub fn remove(&mut self, ids: &[u32]) {
        self.notifications.retain(|kept| !ids.contains(&kept.id));
        self.forget_missing_banners();
    }

    pub fn find(&self, id: u32) -> Option<&Notification> {
        self.notifications.iter().find(|kept| kept.id == id)
    }

    pub fn dismiss_banner(&mut self, id: u32, post: u64) {
        if self.find(id).is_some_and(|kept| kept.post == post) {
            self.banners.retain(|banner| *banner != id);
        }
    }

    pub fn set_center_open(&mut self, open: bool) {
        self.center_open = open;
        if open {
            self.banners.clear();
        }
    }

    pub fn groups(&self) -> Vec<Vec<&Notification>> {
        let mut groups: Vec<Vec<&Notification>> = Vec::new();
        for notification in &self.notifications {
            match groups
                .iter_mut()
                .find(|group| group[0].app_id == notification.app_id)
            {
                Some(group) => group.push(notification),
                None => groups.push(vec![notification]),
            }
        }
        groups
    }

    pub fn ids_of_app(&self, app_id: &str) -> Vec<u32> {
        self.notifications
            .iter()
            .filter(|kept| kept.app_id == app_id)
            .map(|kept| kept.id)
            .collect()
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
    let mut in_tag = false;
    for character in markup.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(character),
            _ => {}
        }
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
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
            summary: String::new(),
            body: String::new(),
            actions: Vec::new(),
            posted: 0,
            post: 0,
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
    fn opening_the_center_or_do_not_disturb_keeps_new_notifications_out_of_banners() {
        let mut store = Store::default();
        store.post(note(1, "mail"));
        store.set_center_open(true);
        assert!(store.banners.is_empty());
        store.post(note(2, "mail"));
        store.set_center_open(false);
        store.do_not_disturb = true;
        store.post(note(3, "mail"));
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
        assert_eq!(store.ids_of_app("chatty").len(), NOTIFICATION_KEPT_PER_APP);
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
        store.remove(&store.ids_of_app("mail"));
        assert_eq!(ids(&store), [4, 2]);
        store.remove(&store.all_ids());
        assert!(store.notifications.is_empty());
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
}
