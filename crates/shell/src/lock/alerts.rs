use std::collections::BTreeMap;
use std::path::PathBuf;

use bk::extension::connection;
use bk::prelude::*;
use bk::style::continuous_corner;
use config::{Notifications, Previews};
use ctdesign::{BODY, HEADLINE};
use design::{
    LOCK_BANNER_ICON, LOCK_BANNER_PADDING, LOCK_STACK_INSET, LOCK_STACK_PEEK,
    NOTIFICATION_BODY_LINES, NOTIFICATION_RADIUS, NOTIFICATION_TEXT_GAP,
};
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use services::bus::{Feed, Live};
use services::lock_layout::{place_notifications, put};
use torin::prelude::{Area, Content, Direction};
use zbus::{MatchRule, MessageStream};

use super::{Piece, plate, use_shape};
use crate::localize::tr;
use crate::shared::look::veil::behind;
use crate::shared::orders::NOTIFICATIONS;

const ALERTED: &str = "Alerted";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Alerted {
    app_id: String,
    app_name: String,
    icon: Option<PathBuf>,
    summary: String,
    body: String,
    count: usize,
}

pub(super) fn watch(sender: UnboundedSender<Feed<Vec<Alerted>>>) {
    async_io::block_on(async {
        if let Err(error) = follow(&sender).await {
            eprintln!("The lock screen does not hear notifications: {error}");
        }
    });
}

pub(super) fn sample(sender: UnboundedSender<Feed<Vec<Alerted>>>) {
    let alerted = |app_name: &str, count: i64| Alerted {
        app_id: app_name.to_owned(),
        app_name: app_name.to_owned(),
        icon: None,
        summary: String::new(),
        body: match count {
            1 => tr!("lock-notification").to_owned(),
            _ => tr!("lock-notifications", count = count).to_string(),
        },
        count: count as usize,
    };
    let shown = vec![
        alerted(tr!("calendar"), 2),
        alerted(tr!("widget-reminders"), 1),
    ];
    _ = sender.unbounded_send(Feed::Ready(shown));
}

async fn follow(sender: &UnboundedSender<Feed<Vec<Alerted>>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(NOTIFICATIONS.name)?
        .path(NOTIFICATIONS.path)?
        .interface(NOTIFICATIONS.interface)?
        .member(ALERTED)?
        .build();
    let mut signals = MessageStream::for_match_rule(rule, &bus, None).await?;
    let mut shown = Vec::new();
    while let Some(message) = signals.next().await {
        let Ok((app_id, app_name, icon, summary, body)) =
            message?
                .body()
                .deserialize::<(String, String, String, String, String)>()
        else {
            continue;
        };
        let icon = (!icon.is_empty()).then(|| PathBuf::from(icon));
        arrive(
            &mut shown,
            Alerted {
                app_id,
                app_name,
                icon,
                summary,
                body,
                count: 1,
            },
        );
        if sender.unbounded_send(Feed::Ready(shown.clone())).is_err() {
            break;
        }
    }
    Ok(())
}

fn arrive(shown: &mut Vec<Alerted>, alerted: Alerted) {
    let before = shown
        .iter()
        .position(|kept| kept.app_id == alerted.app_id)
        .map_or(0, |at| shown.remove(at).count);
    shown.insert(
        0,
        Alerted {
            count: before + alerted.count,
            ..alerted
        },
    );
}

#[derive(PartialEq)]
pub(super) struct Banners {
    pub(super) live: Live<Vec<Alerted>>,
    pub(super) screen: Size2D,
    pub(super) centered_below: Option<Option<f32>>,
    pub(super) taken: Vec<Area>,
    pub(super) widgets: Vec<Area>,
    pub(super) shown_at: State<Vec<Area>>,
    pub(super) over_song: bool,
}

impl Component for Banners {
    fn render(&self) -> impl IntoElement {
        let over_song = self.over_song;
        let settings = use_hook(Notifications::load);
        let heights = use_state(BTreeMap::<String, f32>::new);
        let shown = match &*self.live.feed.read() {
            Feed::Ready(shown) if settings.lock_screen => shown.clone(),
            _ => Vec::new(),
        };
        let measured: Vec<f32> = shown
            .iter()
            .map(|alerted| {
                let peek = if alerted.count > 1 {
                    LOCK_STACK_PEEK
                } else {
                    0.0
                };
                let least = LOCK_BANNER_ICON + 2.0 * LOCK_BANNER_PADDING + peek;
                heights
                    .read()
                    .get(&alerted.app_id)
                    .copied()
                    .unwrap_or(least)
            })
            .collect();
        let places = place_notifications(
            &measured,
            self.centered_below,
            &self.taken,
            &self.widgets,
            self.screen,
        );
        let mut shown_at = self.shown_at;
        let banners: Vec<Area> = places.iter().flatten().copied().collect();
        use_side_effect_with_deps(&banners, move |banners| {
            shown_at.set_if_modified(banners.clone());
        });
        rect().expanded().children(
            shown
                .into_iter()
                .zip(places)
                .filter_map(|(alerted, place)| {
                    let previews = settings.previews_of(&alerted.app_id) == Previews::Always;
                    let (app_id, mut heights) = (alerted.app_id.clone(), heights);
                    let place = put(place?).key(&app_id);
                    let banner = rect()
                        .width(Size::fill())
                        .on_sized(move |event: Event<SizedEventData>| {
                            let height = event.area.height();
                            if heights.peek().get(&app_id) != Some(&height) {
                                heights.write().insert(app_id.clone(), height);
                            }
                        })
                        .child(Banner {
                            alerted,
                            previews,
                            over_song,
                        });
                    Some(place.child(banner).into_element())
                }),
        )
    }
}

#[derive(PartialEq)]
struct Banner {
    alerted: Alerted,
    previews: bool,
    over_song: bool,
}

impl Component for Banner {
    fn render(&self) -> impl IntoElement {
        let measure = use_shape(
            Piece::Banner(self.alerted.app_id.clone()),
            NOTIFICATION_RADIUS,
        );
        let [veil, ink] = plate(self.over_song);
        let Alerted {
            app_name,
            icon,
            summary,
            body,
            count,
            ..
        } = &self.alerted;
        let title = match self.previews && !summary.is_empty() {
            true => summary.clone(),
            false => app_name.clone(),
        };
        let stacked = *count as i64;
        let line = match (self.previews, count) {
            (true, _) => body.clone(),
            (false, 1) => tr!("lock-notification").to_string(),
            (false, _) => tr!("lock-notifications", count = stacked).to_string(),
        };
        let icon: Element = match icon {
            Some(path) => Image::contents_of_file(path)
                .size(LOCK_BANNER_ICON)
                .app_icon()
                .into(),
            None => Image::system(Symbol::Bell)
                .size(LOCK_BANNER_ICON / 2.0)
                .color(ink)
                .into(),
        };
        let card = rect()
            .a11y_role(AccessibilityRole::ListItem)
            .a11y_alt(format!("{title} {line}"))
            .width(Size::fill())
            .padding(LOCK_BANNER_PADDING)
            .corner_radius(continuous_corner(NOTIFICATION_RADIUS))
            .background(color(veil))
            .direction(Direction::Horizontal)
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .on_sized(measure)
            .child(
                rect()
                    .width(Size::px(LOCK_BANNER_ICON))
                    .height(Size::px(LOCK_BANNER_ICON))
                    .center()
                    .child(icon),
            )
            .child(
                rect()
                    .width(Size::flex(1.0))
                    .child(
                        text(title, HEADLINE, ink)
                            .width(Size::fill())
                            .text_overflow(TextOverflow::Ellipsis),
                    )
                    .child(
                        text(line, BODY, ink)
                            .width(Size::fill())
                            .max_lines(NOTIFICATION_BODY_LINES)
                            .text_overflow(TextOverflow::Ellipsis),
                    ),
            );
        let peek = (*count > 1).then(|| behind(1, LOCK_STACK_INSET, LOCK_STACK_PEEK, veil));
        rect().width(Size::fill()).child(card).maybe_child(peek)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(app_id: &str, summary: &str) -> Alerted {
        Alerted {
            app_id: app_id.to_owned(),
            app_name: app_id.to_owned(),
            icon: None,
            summary: summary.to_owned(),
            body: String::new(),
            count: 1,
        }
    }

    #[test]
    fn a_second_notification_of_an_app_stacks_on_its_card_and_brings_it_to_the_top() {
        let mut shown = Vec::new();
        arrive(&mut shown, from("mail", "first"));
        arrive(&mut shown, from("chat", "hello"));
        arrive(&mut shown, from("mail", "second"));
        let order: Vec<(&str, &str, usize)> = shown
            .iter()
            .map(|alerted| {
                (
                    alerted.app_id.as_str(),
                    alerted.summary.as_str(),
                    alerted.count,
                )
            })
            .collect();
        assert_eq!(order, [("mail", "second", 2), ("chat", "hello", 1)]);
    }
}
