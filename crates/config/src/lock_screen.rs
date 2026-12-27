use std::ops::RangeInclusive;
use std::time::Duration;

use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

pub const NEVER_ASK: i64 = -1;
pub const CLOCK_WEIGHTS: RangeInclusive<f32> = 1.0..=1000.0;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct LockScreen {
    pub display_sleep_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_sleep_battery_seconds: Option<u64>,
    pub idle_timeout_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_delay_seconds: Option<i64>,
    pub show_user: bool,
    pub show_message: bool,
    pub message: String,
    pub show_power_buttons: bool,
    pub show_large_clock: bool,
    pub clock_typeface: ClockTypeface,
    #[serde(deserialize_with = "clock_weight")]
    pub clock_weight: f32,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum ClockTypeface {
    #[default]
    Soft,
    Rounded,
    Stencil,
    Serif,
    Slab,
    Rail,
}

impl ClockTypeface {
    pub const ALL: [ClockTypeface; 6] = [
        ClockTypeface::Soft,
        ClockTypeface::Rounded,
        ClockTypeface::Stencil,
        ClockTypeface::Serif,
        ClockTypeface::Slab,
        ClockTypeface::Rail,
    ];

    pub fn key(self) -> &'static str {
        match self {
            ClockTypeface::Soft => "soft",
            ClockTypeface::Rounded => "rounded",
            ClockTypeface::Stencil => "stencil",
            ClockTypeface::Serif => "serif",
            ClockTypeface::Slab => "slab",
            ClockTypeface::Rail => "rail",
        }
    }
}

fn clock_weight<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, CLOCK_WEIGHTS)
}

impl LockScreen {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "display-sleep-seconds",
            ValueKind::Integer(0, i64::MAX),
            "Seconds without input before the displays turn off; 0 never. The screen locks by it, so only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "display-sleep-battery-seconds",
            ValueKind::Integer(0, i64::MAX),
            "display-sleep-seconds while on battery; the same as on power when unset. Only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "idle-timeout-seconds",
            ValueKind::Integer(0, i64::MAX),
            "Seconds without input before the screen locks while password-delay-seconds is unset; 0 never. Only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "password-delay-seconds",
            ValueKind::Integer(NEVER_ASK, i64::MAX),
            "Seconds after the displays turn off before the screen locks; -1 never. Only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "show-user",
            ValueKind::Switch,
            "Whether the lock screen shows the person's name and picture.",
        ),
        Setting::new(
            "show-message",
            ValueKind::Switch,
            "Whether the lock screen shows its message.",
        ),
        Setting::new(
            "message",
            ValueKind::Text,
            "The message of the lock screen.",
        ),
        Setting::new(
            "show-power-buttons",
            ValueKind::Switch,
            "Whether the lock screen shows Sleep, Restart and Shut Down. Only the person at the computer changes it.",
        )
        .read_only(),
        Setting::new(
            "show-large-clock",
            ValueKind::Switch,
            "Whether the lock screen shows the date and the large clock.",
        ),
        Setting::new(
            "clock-typeface",
            ValueKind::Choice(&["soft", "rounded", "stencil", "serif", "slab", "rail"]),
            "Typeface of the lock screen's large clock.",
        ),
        Setting::new(
            "clock-weight",
            ValueKind::Number(*CLOCK_WEIGHTS.start() as f64, *CLOCK_WEIGHTS.end() as f64),
            "How thick the digits of the lock screen's large clock are.",
        ),
    ];
}

impl Default for LockScreen {
    fn default() -> LockScreen {
        LockScreen {
            display_sleep_seconds: 600,
            display_sleep_battery_seconds: None,
            idle_timeout_seconds: 600,
            password_delay_seconds: None,
            show_user: true,
            show_message: false,
            message: String::new(),
            show_power_buttons: false,
            show_large_clock: true,
            clock_typeface: ClockTypeface::Soft,
            clock_weight: 700.0,
        }
    }
}

impl LockScreen {
    pub fn load() -> LockScreen {
        crate::load("lock-screen")
    }

    pub fn display_sleep(&self, on_battery: bool) -> Option<Duration> {
        let seconds = match on_battery {
            true => self
                .display_sleep_battery_seconds
                .unwrap_or(self.display_sleep_seconds),
            false => self.display_sleep_seconds,
        };
        (seconds > 0).then_some(Duration::from_secs(seconds))
    }

    pub fn lock_after(&self, on_battery: bool) -> Option<Duration> {
        let idle = (self.idle_timeout_seconds > 0)
            .then_some(Duration::from_secs(self.idle_timeout_seconds));
        let Some(delay) = self.password_delay_seconds else {
            return idle;
        };
        let delay = Duration::from_secs(u64::try_from(delay).ok()?);
        match self.display_sleep(on_battery) {
            Some(sleep) => sleep.checked_add(delay),
            None => idle,
        }
    }

    pub fn password_delay(&self) -> i64 {
        self.password_delay_seconds
            .unwrap_or(match self.idle_timeout_seconds {
                0 => NEVER_ASK,
                idle => idle
                    .saturating_sub(self.display_sleep_seconds)
                    .try_into()
                    .unwrap_or(i64::MAX),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_turn_off_and_lock_together_after_ten_minutes() {
        let settings = LockScreen::default();
        let ten_minutes = Some(Duration::from_secs(600));
        for on_battery in [true, false] {
            assert_eq!(settings.display_sleep(on_battery), ten_minutes);
            assert_eq!(settings.lock_after(on_battery), ten_minutes);
        }
        assert_eq!(settings.password_delay(), 0);
    }

    #[test]
    fn a_password_delay_counts_from_the_display_and_a_display_that_never_sleeps_still_locks() {
        let mut settings = LockScreen {
            display_sleep_battery_seconds: Some(60),
            password_delay_seconds: Some(5),
            ..LockScreen::default()
        };
        assert_eq!(settings.lock_after(true), Some(Duration::from_secs(65)));
        assert_eq!(settings.lock_after(false), Some(Duration::from_secs(605)));
        settings.display_sleep_seconds = 0;
        assert_eq!(settings.lock_after(false), Some(Duration::from_secs(600)));
        settings.password_delay_seconds = Some(NEVER_ASK);
        assert_eq!(settings.lock_after(true), None);
        settings.password_delay_seconds = Some(i64::MAX);
        assert!(settings.lock_after(true).is_some());
    }
}
