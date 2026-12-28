use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use ctappearance::icon_style::IconTone;
use serde::{Deserialize, Deserializer, Serialize};

use crate::displays::offers;
use crate::widgets::{Widget, WidgetSize, valid_widgets};

pub const LOCK_CLOCK_STRETCH: RangeInclusive<f32> = 1.0..=2.5;
pub const LOCK_CLOCK_SIZES: RangeInclusive<f32> = 0.7..=1.5;
pub const LOCK_USER_SIZES: RangeInclusive<f32> = 0.7..=2.0;
pub const LOCK_ROW_SLOTS: usize = 4;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct LockCustom {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_font: Option<String>,
    #[serde(deserialize_with = "clock_stretch")]
    pub clock_stretch: f32,
    #[serde(deserialize_with = "clock_size")]
    pub clock_size: f32,
    pub clock_solid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_color: Option<[u8; 3]>,
    pub clock_side: ClockSide,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_at: Option<(f32, f32)>,
    pub date: LockDate,
    pub beside_date: BesideDate,
    #[serde(deserialize_with = "user_size")]
    pub user_size: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_at: Option<(f32, f32)>,
    pub center_notifications: bool,
    pub hide_personal: bool,
    #[serde(deserialize_with = "valid_widgets")]
    pub row: Vec<Widget>,
    pub row_at_foot: bool,
    #[serde(deserialize_with = "valid_widgets")]
    pub loose: Vec<Widget>,
    pub desktop_widgets: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub widget_style: Option<WidgetStyle>,
    pub song: SongPlace,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub song_at: Option<(f32, f32)>,
    pub song_vinyl: bool,
    pub song_tints: bool,
    #[serde(deserialize_with = "crate::valid_entries")]
    pub displays: BTreeMap<String, LockDisplay>,
    #[serde(deserialize_with = "crate::tolerant_table")]
    pub player: LockPlayer,
}

impl Default for LockCustom {
    fn default() -> LockCustom {
        LockCustom {
            clock_font: None,
            clock_stretch: 1.0,
            clock_size: 1.0,
            clock_solid: false,
            clock_color: None,
            clock_side: ClockSide::Center,
            clock_at: None,
            date: LockDate::Short,
            beside_date: BesideDate::Nothing,
            user_size: 1.0,
            user_at: None,
            center_notifications: false,
            hide_personal: false,
            row: Vec::new(),
            row_at_foot: false,
            loose: Vec::new(),
            desktop_widgets: false,
            widget_style: None,
            song: SongPlace::Hidden,
            song_at: None,
            song_vinyl: false,
            song_tints: true,
            displays: BTreeMap::new(),
            player: LockPlayer::default(),
        }
    }
}

impl LockCustom {
    pub fn only_clock(self) -> LockCustom {
        LockCustom {
            clock_at: None,
            row: Vec::new(),
            loose: Vec::new(),
            desktop_widgets: false,
            song: SongPlace::Hidden,
            ..self
        }
    }

    pub fn row_slots(&self) -> usize {
        self.row.iter().map(|widget| widget.size.lock_slots()).sum()
    }

    pub fn shown_on(&self, display: &str) -> LockDisplay {
        let displays = lock_displays();
        self.shown_at(place_of(display, &displays), &displays)
    }

    fn kept_at(&self, index: usize, displays: &[String]) -> LockDisplay {
        let kept = displays.get(index).and_then(|name| self.displays.get(name));
        kept.copied().unwrap_or_default()
    }

    pub fn shown_at(&self, index: usize, displays: &[String]) -> LockDisplay {
        match (index, self.kept_at(index, displays)) {
            (0, kept @ (LockDisplay::Player | LockDisplay::OverSong)) => kept,
            (0, _) => LockDisplay::LikeMain,
            (_, LockDisplay::LikeMain) => self.shown_at(0, displays),
            (_, LockDisplay::Continued) if !self.shown_at(index - 1, displays).plays() => {
                LockDisplay::Clock
            }
            (_, shown) => shown,
        }
    }

    pub fn player_span(&self, display: &str) -> Vec<String> {
        let displays = lock_displays();
        let continues = |index| self.shown_at(index, &displays) == LockDisplay::Continued;
        span(place_of(display, &displays), &displays, |_, next| {
            continues(next)
        })
    }

    pub fn song_backdrop_span(&self, display: &str) -> Vec<String> {
        let displays = lock_displays();
        self.song_backdrop_at(place_of(display, &displays), &displays)
    }

    fn song_backdrop_at(&self, index: usize, displays: &[String]) -> Vec<String> {
        let colored = |index| match self.shown_at(index, displays) {
            LockDisplay::OverSong => true,
            shown => shown.plays() && self.player.tinted,
        };
        let joined = |index, next| {
            let (one, other) = (self.kept_at(index, displays), self.kept_at(next, displays));
            colored(index)
                && colored(next)
                && one != LockDisplay::LikeMain
                && other != LockDisplay::LikeMain
                && (other == LockDisplay::Continued
                    || [one, other].contains(&LockDisplay::OverSong))
        };
        match colored(index) {
            true => span(index, displays, joined),
            false => Vec::new(),
        }
    }
}

fn place_of(display: &str, displays: &[String]) -> usize {
    let index = displays.iter().position(|known| known == display);
    index.unwrap_or_default()
}

fn span(index: usize, displays: &[String], joined: impl Fn(usize, usize) -> bool) -> Vec<String> {
    let first = (1..=index).rev().find(|next| !joined(next - 1, *next));
    let last = (index + 1..displays.len()).find(|next| !joined(next - 1, *next));
    let shown = first.unwrap_or(0)..last.unwrap_or(displays.len());
    displays.get(shown).unwrap_or_default().to_vec()
}

pub fn lock_displays() -> Vec<String> {
    let mut offers: Vec<_> = offers().into_iter().collect();
    offers.sort_by_key(|(_, offer)| (!offer.main, offer.at));
    let named = offers
        .into_iter()
        .map(|(connector, offer)| match offer.identity.is_empty() {
            true => connector,
            false => offer.identity,
        });
    named.collect()
}

fn clock_stretch<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, LOCK_CLOCK_STRETCH)
}

fn clock_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, LOCK_CLOCK_SIZES)
}

fn user_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, LOCK_USER_SIZES)
}

impl LockDisplay {
    pub fn plays(self) -> bool {
        matches!(self, LockDisplay::Player | LockDisplay::Continued)
    }
}

impl WidgetSize {
    pub fn is_accessory(self) -> bool {
        matches!(self, WidgetSize::Circle | WidgetSize::Rectangle)
    }

    pub fn lock_slots(self) -> usize {
        match self {
            WidgetSize::Circle => 1,
            WidgetSize::Rectangle => 2,
            _ => LOCK_ROW_SLOTS + 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ClockSide {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LockDate {
    #[default]
    Short,
    Full,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum BesideDate {
    #[default]
    Nothing,
    Forecast,
    Batteries,
    UpNext,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum SongPlace {
    #[default]
    Hidden,
    TopRight,
    Center,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum LockDisplay {
    #[default]
    LikeMain,
    OverSong,
    Clock,
    Wallpaper,
    Player,
    Continued,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct WidgetStyle {
    pub look: WidgetLook,
    pub tone: IconTone,
    pub color: [u8; 3],
}

impl Default for WidgetStyle {
    fn default() -> WidgetStyle {
        WidgetStyle {
            look: WidgetLook::Light,
            tone: IconTone::Automatic,
            color: [0x0a, 0x84, 0xff],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetLook {
    #[default]
    Light,
    Dark,
    Clear,
    Tinted,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct LockPlayer {
    pub spread: bool,
    pub vinyl: bool,
    pub wide_waveform: bool,
    pub tinted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pieces: Option<PlayerPieces>,
}

impl Default for LockPlayer {
    fn default() -> LockPlayer {
        LockPlayer {
            spread: false,
            vinyl: false,
            wide_waveform: false,
            tinted: true,
            pieces: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct PlayerPieces {
    pub art: (usize, f32, f32),
    pub facts: (usize, f32, f32),
    pub waveform: [f32; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LockScreen;

    fn shown(roles: &[LockDisplay]) -> Vec<LockDisplay> {
        let displays: Vec<String> = (0..roles.len()).map(|index| index.to_string()).collect();
        let custom = LockCustom {
            displays: displays
                .iter()
                .cloned()
                .zip(roles.iter().copied())
                .collect(),
            ..LockCustom::default()
        };
        (0..roles.len())
            .map(|index| custom.shown_at(index, &displays))
            .collect()
    }

    #[test]
    fn a_display_only_continues_a_player_and_follows_the_main_one_unless_told_otherwise() {
        use LockDisplay::{Clock, Continued, LikeMain, OverSong, Player, Wallpaper};
        assert_eq!(shown(&[LikeMain, LikeMain]), [LikeMain, LikeMain]);
        assert_eq!(shown(&[Wallpaper, Wallpaper]), [LikeMain, Wallpaper]);
        assert_eq!(
            shown(&[LikeMain, Player, Continued]),
            [LikeMain, Player, Continued]
        );
        assert_eq!(
            shown(&[LikeMain, Continued, Continued]),
            [LikeMain, Clock, Clock]
        );
        assert_eq!(
            shown(&[Player, LikeMain, Continued]),
            [Player, Player, Continued]
        );
        assert_eq!(shown(&[OverSong, LikeMain]), [OverSong, OverSong]);
    }

    #[test]
    fn the_songs_backdrop_crosses_the_displays_that_follow_one_another() {
        use LockDisplay::{Clock, Continued, LikeMain, OverSong, Player};
        let displays = ["one", "two", "three"].map(str::to_owned);
        let spans = |roles: [LockDisplay; 3], tinted: bool| {
            let custom = LockCustom {
                displays: displays.iter().cloned().zip(roles).collect(),
                player: LockPlayer {
                    tinted,
                    ..LockPlayer::default()
                },
                ..LockCustom::default()
            };
            [0, 1, 2].map(|index| custom.song_backdrop_at(index, &displays).len())
        };
        assert_eq!(spans([OverSong, Player, Continued], true), [3, 3, 3]);
        assert_eq!(spans([OverSong, Player, Continued], false), [1, 0, 0]);
        assert_eq!(spans([OverSong, LikeMain, Clock], true), [1, 1, 0]);
        assert_eq!(spans([LikeMain, Player, Player], true), [0, 1, 1]);
    }

    #[test]
    fn what_was_customized_reads_back_as_it_was_written() {
        let custom = LockCustom {
            clock_at: Some((960.0, 120.0)),
            clock_color: Some([255, 0, 10]),
            widget_style: Some(WidgetStyle::default()),
            song: SongPlace::Center,
            displays: BTreeMap::from([("DEL U27 @DP-1".to_owned(), LockDisplay::Player)]),
            player: LockPlayer {
                pieces: Some(PlayerPieces {
                    art: (0, 1.0, 2.0),
                    facts: (1, 3.0, 4.0),
                    waveform: [0.0, 5.0, 200.0, 60.0],
                }),
                ..LockPlayer::default()
            },
            ..LockCustom::default()
        };
        let written = toml::to_string(&custom).unwrap();
        assert_eq!(toml::from_str::<LockCustom>(&written).unwrap(), custom);
    }

    #[test]
    fn a_wrong_value_loses_only_itself_and_personal_data_stays_hidden() {
        let table = r#"
            [custom]
            hide-personal = true
            clock-side = "sideways"
            song = "center"
            [custom.player]
            vinyl = true
            spread = 3
        "#;
        let custom = crate::tolerant::<LockScreen>(table.parse().unwrap()).custom;
        assert!(custom.hide_personal && custom.player.vinyl);
        assert_eq!(custom.song, SongPlace::Center);
        assert_eq!(custom.clock_side, ClockSide::Center);
    }
}
