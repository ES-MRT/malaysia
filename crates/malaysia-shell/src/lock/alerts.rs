use std::path::PathBuf;

use bk::extension::connection;
use bk::prelude::*;
use bk::style::continuous_corner;
use ctdesign::{BODY, HEADLINE};
use cursetools::bus::{Feed, Live};
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use malaysia_config::{Notifications, Previews};
use malaysia_design::{
    LOCK_BANNER_ICON, LOCK_BANNER_PADDING, LOCK_STACK_INSET, LOCK_STACK_PEEK,
    NOTIFICATION_BODY_LINES, NOTIFICATION_GAP, NOTIFICATION_RADIUS, NOTIFICATION_TEXT_GAP,
};
use torin::prelude::{Direction, Gaps};
use zbus::{MatchRule, MessageStream};

use super::{Piece, Shapes};
use crate::localize::tr;
use crate::notifications::view::veil;
use crate::notifications::{NAME, PATH};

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

async fn follow(sender: &UnboundedSender<Feed<Vec<Alerted>>>) -> zbus::Result<()> {
    let bus = connection().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)?
        .interface(NAME)?
        .member(ALERTED)?
        .build();
    let mut signals = MessageStream::for_match_rule(rule, &bus, None).await?;
    let mut shown = Vec::new();
    while let Some(message) = signals.next().await {
        let (app_id, app_name, icon, summary, body): (String, String, String, String, String) =
            message?.body().deserialize()?;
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
}

impl Component for Banners {
    fn render(&self) -> impl IntoElement {
        let settings = Notifications::load();
        let Feed::Ready(shown) = self.live.feed.read().clone() else {
            return rect().into_element();
        };
        if !settings.lock_screen {
            return rect().into_element();
        }
        rect()
            .width(Size::fill())
            .spacing(NOTIFICATION_GAP)
            .children(shown.into_iter().map(|alerted| {
                let previews = match settings.app(&alerted.app_id).previews {
                    Previews::Default => settings.previews,
                    chosen => chosen,
                };
                Banner {
                    alerted,
                    previews: previews == Previews::Always,
                }
                .into_element()
            }))
            .into_element()
    }
}

#[derive(PartialEq)]
struct Banner {
    alerted: Alerted,
    previews: bool,
}

impl Component for Banner {
    fn render(&self) -> impl IntoElement {
        let shapes = use_consume::<Shapes>();
        let palette = Palette::current();
        let Alerted {
            app_id,
            app_name,
            icon,
            summary,
            body,
            count,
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
                .color(palette.secondary_label)
                .into(),
        };
        let card = rect()
            .a11y_role(AccessibilityRole::ListItem)
            .a11y_alt(format!("{title} {line}"))
            .width(Size::fill())
            .padding(LOCK_BANNER_PADDING)
            .corner_radius(continuous_corner(NOTIFICATION_RADIUS))
            .background(color(veil()))
            .direction(Direction::Horizontal)
            .cross_align(Alignment::Center)
            .spacing(NOTIFICATION_TEXT_GAP)
            .on_sized(shapes.measure(Piece::Banner(app_id.clone()), NOTIFICATION_RADIUS))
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
                        text(title, HEADLINE, palette.label)
                            .width(Size::fill())
                            .text_overflow(TextOverflow::Ellipsis),
                    )
                    .child(
                        text(line, BODY, palette.label)
                            .width(Size::fill())
                            .max_lines(NOTIFICATION_BODY_LINES)
                            .text_overflow(TextOverflow::Ellipsis),
                    ),
            );
        let peek = (*count > 1).then(|| {
            rect()
                .width(Size::fill())
                .height(Size::px(LOCK_STACK_PEEK))
                .padding(Gaps::new_symmetric(0.0, LOCK_STACK_INSET))
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::fill())
                        .corner_radius({
                            let mut bottom = CornerRadius::default();
                            bottom.fill_bottom(LOCK_STACK_PEEK);
                            bottom
                        })
                        .background(color(veil()))
                        .on_sized(shapes.measure(Piece::Behind(app_id.clone()), LOCK_STACK_PEEK)),
                )
        });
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
