use ctappearance::preferences::{Setting, ValueKind};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Sound {
    pub alert_sound: String,
    pub effects_output: Option<String>,
    #[serde(deserialize_with = "alert_volume")]
    pub alert_volume: f32,
    pub interface_sounds: bool,
    pub volume_feedback: bool,
}

impl Sound {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "alert-sound",
            ValueKind::Text,
            "The alert sound: the name of a sound of an installed sound theme, such as bell or message-new-instant.",
        ),
        Setting::new(
            "effects-output",
            ValueKind::Text,
            "The output device that plays alerts and sound effects, by its PulseAudio name; without it, the selected output device plays them.",
        ),
        Setting::new(
            "alert-volume",
            ValueKind::Number(0.0, 1.0),
            "The volume of alerts and sound effects, from 0 (silent) to 1 (as loud as the output volume).",
        ),
        Setting::new(
            "interface-sounds",
            ValueKind::Switch,
            "Actions of the interface, such as taking a screenshot, play a sound.",
        ),
        Setting::new(
            "volume-feedback",
            ValueKind::Switch,
            "Changing the volume plays a sound at the new volume.",
        ),
    ];

    pub fn load() -> Sound {
        crate::load("sound")
    }
}

impl Default for Sound {
    fn default() -> Sound {
        Sound {
            alert_sound: "bell".to_owned(),
            effects_output: None,
            alert_volume: 1.0,
            interface_sounds: true,
            volume_feedback: false,
        }
    }
}

fn alert_volume<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=1.0)
}
