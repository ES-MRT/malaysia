use std::collections::HashMap;

use bk::extension::connection;
use bk::style::text;
use bk::theme::{color, resolved};
use ctdesign::BODY;
use freya_core::prelude::*;
use futures_util::StreamExt;
use torin::prelude::{Position, Size};
use zbus::message::Type;
use zbus::zvariant::OwnedValue;
use zbus::{MatchRule, MessageStream};

const LAUNCHER_ENTRY: &str = "com.canonical.Unity.LauncherEntry";
const SHARE_OF_ICON: f32 = 0.36;
const TEXT_SHARE_OF_BADGE: f32 = 0.62;

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Badge {
    count: i64,
    visible: bool,
}

pub type Badges = HashMap<String, Badge>;

pub async fn follow(mut badges: State<Badges>) -> zbus::Result<()> {
    let bus = connection().await?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(LAUNCHER_ENTRY)?
        .member("Update")?
        .build();
    let mut updates = MessageStream::for_match_rule(rule, &bus, None).await?;
    while let Some(update) = updates.next().await {
        let update = update?;
        if let Ok((uri, properties)) = update
            .body()
            .deserialize::<(String, HashMap<String, OwnedValue>)>()
        {
            apply(&mut badges.write(), &uri, &properties);
        }
    }
    Ok(())
}

fn apply(badges: &mut Badges, uri: &str, properties: &HashMap<String, OwnedValue>) {
    let id = uri
        .trim_start_matches("application://")
        .trim_end_matches(".desktop");
    let badge = badges.entry(id.to_owned()).or_default();
    if let Some(count) = properties
        .get("count")
        .and_then(|count| i64::try_from(count).ok())
    {
        badge.count = count;
    }
    if let Some(visible) = properties
        .get("count-visible")
        .and_then(|visible| bool::try_from(visible).ok())
    {
        badge.visible = visible;
    }
}

pub fn count_of(badges: &Badges, id: &str) -> Option<i64> {
    badges
        .get(id)
        .filter(|badge| badge.visible && badge.count > 0)
        .map(|badge| badge.count)
}

pub fn badge(count: i64, icon: f32) -> Element {
    let diameter = icon * SHARE_OF_ICON;
    let resolved = resolved();
    let font = ctdesign::Font {
        size: (diameter * TEXT_SHARE_OF_BADGE).round() as u32,
        line_height: diameter.round() as u32,
        ..BODY
    };
    rect()
        .position(
            Position::new_absolute()
                .left(icon - diameter * 0.75)
                .top(-diameter * 0.25),
        )
        .min_width(Size::px(diameter))
        .height(Size::px(diameter))
        .padding((0.0, diameter * 0.25))
        .corner_radius(diameter / 2.0)
        .background(color(resolved.palette().danger))
        .center()
        .child(text(count.to_string(), font, resolved.on_accent))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn update(pairs: &[(&str, Value<'static>)]) -> HashMap<String, OwnedValue> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    #[test]
    fn a_count_shows_once_visible_and_a_later_partial_update_keeps_the_rest() {
        let mut badges = Badges::new();
        apply(
            &mut badges,
            "application://mail.desktop",
            &update(&[("count", Value::I64(3))]),
        );
        assert_eq!(count_of(&badges, "mail"), None);
        apply(
            &mut badges,
            "application://mail.desktop",
            &update(&[("count-visible", Value::Bool(true))]),
        );
        assert_eq!(count_of(&badges, "mail"), Some(3));
        apply(
            &mut badges,
            "application://mail.desktop",
            &update(&[("count", Value::I64(0))]),
        );
        assert_eq!(count_of(&badges, "mail"), None);
    }
}
