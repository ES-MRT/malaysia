use std::f32::consts::SQRT_2;
use std::io;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use ctappearance::preferences::{Setting, ValueKind};
use ctappearance::xdg;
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
    pub enhancements: Enhancements,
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
        Setting::new(
            "enhancements.enabled",
            ValueKind::Switch,
            "Sound Enhancements: what plays on the selected output device passes through Malaysia's equalizer and tone controls.",
        ),
        Setting::new(
            "enhancements.preset",
            ValueKind::Choice(&["flat", "bass", "voice", "cinema", "night", "custom"]),
            "The equalizer preset; custom plays enhancements.preamp and the filters of enhancements.equalizer.",
        ),
        Setting::new(
            "enhancements.bass",
            ValueKind::Number(-12.0, 12.0),
            "Bass, in decibels: the gain of a low shelf.",
        ),
        Setting::new(
            "enhancements.treble",
            ValueKind::Number(-12.0, 12.0),
            "Treble, in decibels: the gain of a high shelf.",
        ),
        Setting::new(
            "enhancements.preamp",
            ValueKind::Number(-12.0, 12.0),
            "The custom equalizer's preamp, in decibels: the gain before every filter.",
        ),
        Setting::new(
            "enhancements.equalizer",
            ValueKind::List,
            "The custom equalizer: up to 64 filters, each with a type (peaking, low-shelf or high-shelf), a frequency in hertz, a gain from -12 to 12 decibels and a width q.",
        ),
        Setting::new(
            "enhancements.boost",
            ValueKind::Number(0.0, 150.0),
            "Boost, in percent of the sound's own level; above 100 a limiter keeps it from clipping.",
        ),
        Setting::new(
            "enhancements.night",
            ValueKind::Switch,
            "Night Mode: loud sounds are lowered and quiet ones raised.",
        ),
        Setting::new(
            "enhancements.surround",
            ValueKind::Switch,
            "Surround Sound for headphones: each speaker of a 7.1 layout is heard from its place around the head.",
        ),
        Setting::new(
            "enhancements.clarity",
            ValueKind::Number(0.0, 100.0),
            "Clarity, in percent: how much of the treble is added back, softly saturated.",
        ),
        Setting::new(
            "enhancements.ambience",
            ValueKind::Number(0.0, 100.0),
            "Ambience, in percent: how much of a small room's reverberation is added.",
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
            enhancements: Enhancements::default(),
        }
    }
}

fn alert_volume<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, 0.0..=1.0)
}

pub const EQUALIZER_GAIN: RangeInclusive<f32> = -12.0..=12.0;
pub const BOOST: RangeInclusive<f32> = 0.0..=150.0;
pub const EFFECT_AMOUNT: RangeInclusive<f32> = 0.0..=100.0;
pub const EQUALIZER_BANDS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
const FREQUENCY: RangeInclusive<f32> = 20.0..=20000.0;
const Q: RangeInclusive<f32> = 0.1..=10.0;
const MOST_FILTERS: usize = 64;
const BAND_REACH: f32 = 0.05;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "kebab-case")]
pub struct Enhancements {
    pub enabled: bool,
    pub preset: EqualizerPreset,
    #[serde(deserialize_with = "gain")]
    pub bass: f32,
    #[serde(deserialize_with = "gain")]
    pub treble: f32,
    #[serde(deserialize_with = "gain")]
    pub preamp: f32,
    #[serde(deserialize_with = "valid_filters")]
    pub equalizer: Vec<Filter>,
    #[serde(deserialize_with = "boost")]
    pub boost: f32,
    pub night: bool,
    pub surround: bool,
    #[serde(deserialize_with = "effect_amount")]
    pub clarity: f32,
    #[serde(deserialize_with = "effect_amount")]
    pub ambience: f32,
}

impl Default for Enhancements {
    fn default() -> Enhancements {
        Enhancements {
            enabled: false,
            preset: EqualizerPreset::Flat,
            bass: 0.0,
            treble: 0.0,
            preamp: 0.0,
            equalizer: bands([0.0; 10]),
            boost: 100.0,
            night: false,
            surround: false,
            clarity: 0.0,
            ambience: 0.0,
        }
    }
}

impl Enhancements {
    pub const NODE: &str = "malaysia.sound-enhancements";

    pub fn surround_responses() -> Option<PathBuf> {
        xdg::data_dirs()
            .into_iter()
            .map(|dir| dir.join("malaysia/surround"))
            .find(|responses| responses.is_dir())
    }

    pub fn preamp_gain(&self) -> f32 {
        self.preset
            .curve()
            .map_or(self.preamp, |(preamp, _)| preamp)
    }

    pub fn filters(&self) -> Vec<Filter> {
        match self.preset.curve() {
            Some((_, gains)) => bands(gains),
            None => self.equalizer.clone(),
        }
    }

    pub fn band_gains(&self) -> [f32; 10] {
        let filters = self.filters();
        EQUALIZER_BANDS.map(|frequency| {
            filters
                .iter()
                .find(|filter| filter.is_band(frequency))
                .map_or(0.0, |filter| filter.gain)
        })
    }

    pub fn with_preset(&self, preset: EqualizerPreset) -> Enhancements {
        Enhancements {
            preset,
            night: preset == EqualizerPreset::Night,
            surround: preset == EqualizerPreset::Cinema,
            ..self.clone()
        }
    }

    fn custom(&self) -> Enhancements {
        Enhancements {
            preset: EqualizerPreset::Custom,
            preamp: self.preamp_gain(),
            equalizer: self.filters(),
            ..self.clone()
        }
    }

    pub fn with_imported(&self, equalizer_apo: &str) -> Option<Enhancements> {
        let within = |number: &str, range: RangeInclusive<f32>| {
            number.parse().ok().filter(|number| range.contains(number))
        };
        let mut preamp = 0.0;
        let mut equalizer = Vec::new();
        for line in equalizer_apo.trim_start_matches('\u{feff}').lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let filter = match words[..] {
                [] => continue,
                [comment, ..] if comment.starts_with('#') => continue,
                ["Preamp:", gain, "dB"] => {
                    preamp = within(gain, EQUALIZER_GAIN)?;
                    continue;
                }
                ["Filter:", ref filter @ ..] | ["Filter", _, ref filter @ ..] => filter,
                _ => return None,
            };
            match *filter {
                ["OFF", ..] => {}
                [
                    "ON",
                    kind,
                    "Fc",
                    frequency,
                    "Hz",
                    "Gain",
                    gain,
                    "dB",
                    "Q",
                    q,
                ] => {
                    equalizer.push(Filter {
                        kind: match kind {
                            "PK" => FilterKind::Peaking,
                            "LSC" => FilterKind::LowShelf,
                            "HSC" => FilterKind::HighShelf,
                            _ => return None,
                        },
                        frequency: within(frequency, FREQUENCY)?,
                        gain: within(gain, EQUALIZER_GAIN)?,
                        q: within(q, Q)?,
                    });
                }
                _ => return None,
            }
        }
        (1..=MOST_FILTERS)
            .contains(&equalizer.len())
            .then(|| Enhancements {
                preset: EqualizerPreset::Custom,
                preamp,
                equalizer,
                ..self.clone()
            })
    }

    pub fn filters_off_the_bands(&self) -> usize {
        let filters = self.filters();
        let on_a_band = |band: &&f32| filters.iter().any(|filter| filter.is_band(**band));
        filters.len() - EQUALIZER_BANDS.iter().filter(on_a_band).count()
    }

    pub fn with_preamp(&self, gain: f32) -> Enhancements {
        Enhancements {
            preamp: gain,
            ..self.custom()
        }
    }

    pub fn with_band(&self, band: usize, gain: f32) -> Enhancements {
        let mut custom = self.custom();
        let moved = Filter::band(EQUALIZER_BANDS[band], gain);
        match custom
            .equalizer
            .iter_mut()
            .find(|filter| filter.is_band(moved.frequency))
        {
            Some(filter) => *filter = moved,
            None => custom.equalizer.push(moved),
        }
        custom
    }

    pub fn store(&self) -> io::Result<()> {
        let table = toml::Table::try_from(self).map_err(io::Error::other)?;
        crate::store_at("sound", &["enhancements"], table.into())
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum EqualizerPreset {
    #[default]
    Flat,
    Bass,
    Voice,
    Cinema,
    Night,
    Custom,
}

impl EqualizerPreset {
    pub const NAMED: [EqualizerPreset; 5] = [
        EqualizerPreset::Flat,
        EqualizerPreset::Bass,
        EqualizerPreset::Voice,
        EqualizerPreset::Cinema,
        EqualizerPreset::Night,
    ];

    fn curve(self) -> Option<(f32, [f32; 10])> {
        match self {
            EqualizerPreset::Flat => Some((0.0, [0.0; 10])),
            EqualizerPreset::Bass => {
                Some((-2.0, [6.0, 5.0, 4.0, 2.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]))
            }
            EqualizerPreset::Voice => {
                Some((0.0, [-2.0, -3.0, -2.0, 1.0, 4.0, 4.0, 3.0, 2.0, 0.0, -2.0]))
            }
            EqualizerPreset::Cinema => {
                Some((-1.0, [4.0, 3.0, 1.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 2.0]))
            }
            EqualizerPreset::Night => {
                Some((0.0, [-4.0, -3.0, -1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 0.0, -1.0]))
            }
            EqualizerPreset::Custom => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Filter {
    #[serde(rename = "type")]
    pub kind: FilterKind,
    #[serde(deserialize_with = "frequency")]
    pub frequency: f32,
    #[serde(deserialize_with = "gain")]
    pub gain: f32,
    #[serde(deserialize_with = "q")]
    pub q: f32,
}

impl Filter {
    fn band(frequency: f32, gain: f32) -> Filter {
        Filter {
            kind: FilterKind::Peaking,
            frequency,
            gain,
            q: SQRT_2,
        }
    }

    fn is_band(&self, frequency: f32) -> bool {
        self.kind == FilterKind::Peaking && (self.frequency / frequency - 1.0).abs() < BAND_REACH
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum FilterKind {
    Peaking,
    LowShelf,
    HighShelf,
}

fn bands(gains: [f32; 10]) -> Vec<Filter> {
    EQUALIZER_BANDS
        .iter()
        .zip(gains)
        .map(|(frequency, gain)| Filter::band(*frequency, gain))
        .collect()
}

fn gain<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, EQUALIZER_GAIN)
}

fn boost<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, BOOST)
}

fn effect_amount<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, EFFECT_AMOUNT)
}

fn frequency<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, FREQUENCY)
}

fn q<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    crate::clamped(deserializer, Q)
}

fn valid_filters<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Filter>, D::Error> {
    let entries = Vec::<toml::Value>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| entry.try_into().ok())
        .take(MOST_FILTERS)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(text: &str) -> Enhancements {
        crate::tolerant::<Sound>(text.parse().unwrap()).enhancements
    }

    #[test]
    fn enhancements_are_off_and_flat_until_stored_and_a_gain_stays_within_twelve_decibels() {
        assert_eq!(stored(""), Enhancements::default());
        assert!(!Enhancements::default().enabled);
        assert_eq!(Enhancements::default().band_gains(), [0.0; 10]);
        let loud = stored("[enhancements]\nenabled = true\nbass = 40\ntreble = -40\npreamp = 3");
        assert!(loud.enabled);
        assert_eq!((loud.bass, loud.treble, loud.preamp), (12.0, -12.0, 3.0));
    }

    #[test]
    fn boost_and_the_effects_stay_in_their_percent_and_night_mode_and_surround_are_on_only_in_their_presets()
     {
        let plain = Enhancements::default();
        assert_eq!(
            (plain.boost, plain.night, plain.surround),
            (100.0, false, false)
        );
        assert_eq!((plain.clarity, plain.ambience), (0.0, 0.0));
        let far = stored("[enhancements]\nboost = 400\nclarity = -3\nambience = 250");
        assert_eq!((far.boost, far.clarity, far.ambience), (150.0, 0.0, 100.0));
        let night = far.with_preset(EqualizerPreset::Night);
        assert_eq!((night.night, night.surround), (true, false));
        let cinema = night.with_preset(EqualizerPreset::Cinema);
        assert_eq!((cinema.night, cinema.surround), (false, true));
    }

    #[test]
    fn an_equalizer_keeps_its_valid_filters_inside_their_ranges_and_drops_the_rest() {
        let custom = stored(
            r#"[enhancements]
preset = "custom"
equalizer = [
    { type = "low-shelf", frequency = 105, gain = 6.4, q = 0.7 },
    { type = "peaking", frequency = 8800, gain = 30, q = 99 },
    { type = "notch", frequency = 50, gain = 0, q = 1 },
    { type = "peaking", gain = 3, q = 1 },
    7,
    { type = "high-shelf", frequency = 5, gain = -2, q = 0.7 },
]"#,
        );
        let filter = |kind, frequency, gain, q| Filter {
            kind,
            frequency,
            gain,
            q,
        };
        assert_eq!(
            custom.filters(),
            [
                filter(FilterKind::LowShelf, 105.0, 6.4, 0.7),
                filter(FilterKind::Peaking, 8800.0, 12.0, 10.0),
                filter(FilterKind::HighShelf, 20.0, -2.0, 0.7),
            ]
        );
        assert_eq!(custom.band_gains(), [0.0; 10]);
        let many = toml::Value::Array(vec![
            toml::Value::try_from(Filter::band(1000.0, 1.0))
                .unwrap();
            70
        ]);
        let stored_many: Enhancements = toml::Table::from_iter([("equalizer".to_owned(), many)])
            .try_into()
            .unwrap();
        assert_eq!(stored_many.equalizer.len(), MOST_FILTERS);
    }

    #[test]
    fn a_preset_plays_its_own_preamp_and_bands_and_moving_either_makes_the_equalizer_custom() {
        let bass = stored("[enhancements]\npreset = \"bass\"\npreamp = 5");
        assert_eq!(bass.preamp_gain(), -2.0);
        assert_eq!(bass.band_gains()[..5], [6.0, 5.0, 4.0, 2.0, 1.0]);
        assert_eq!(bass.filters().len(), EQUALIZER_BANDS.len());
        let moved = bass.with_band(9, -3.0);
        assert_eq!(moved.preset, EqualizerPreset::Custom);
        assert_eq!(moved.preamp_gain(), -2.0);
        assert_eq!(moved.band_gains()[..5], [6.0, 5.0, 4.0, 2.0, 1.0]);
        assert_eq!(moved.band_gains()[9], -3.0);
        assert_eq!(moved.filters().len(), EQUALIZER_BANDS.len());
        let louder = bass.with_preamp(3.0);
        assert_eq!(louder.preset, EqualizerPreset::Custom);
        assert_eq!(louder.preamp_gain(), 3.0);
        assert_eq!(louder.band_gains(), bass.band_gains());
        let shelf_only = Enhancements {
            preset: EqualizerPreset::Custom,
            equalizer: vec![Filter {
                kind: FilterKind::LowShelf,
                ..Filter::band(1000.0, 4.0)
            }],
            ..Enhancements::default()
        };
        let added = shelf_only.with_band(5, 2.0);
        assert_eq!(added.filters().len(), 2);
        assert_eq!(added.band_gains()[5], 2.0);
        let written = toml::Table::try_from(&moved).unwrap();
        assert_eq!(written.try_into::<Enhancements>().unwrap(), moved);
    }

    #[test]
    fn an_equalizer_apo_text_becomes_a_custom_equalizer_with_its_preamp_and_filters_and_one_that_cannot_play_as_written_is_refused()
     {
        let before = Enhancements {
            enabled: true,
            bass: 3.0,
            ..Enhancements::default()
        };
        let auto_eq = "\u{feff}Preamp: -6.4 dB\r\nFilter 1: ON LSC Fc 105 Hz Gain 6.5 dB Q 0.70\r\nFilter 2: ON PK Fc 1000 Hz Gain -2.6 dB Q 1.41\r\n# a note\r\n\r\nFilter 3: OFF PK Fc 50 Hz Gain 20 dB Q 1\r\nFilter: ON HSC Fc 10000 Hz Gain 3 dB Q 0.7\r\n";
        let imported = before.with_imported(auto_eq).unwrap();
        assert_eq!(imported.preset, EqualizerPreset::Custom);
        assert!(imported.enabled);
        assert_eq!(imported.bass, 3.0);
        assert_eq!(imported.preamp_gain(), -6.4);
        let filter = |kind, frequency, gain, q| Filter {
            kind,
            frequency,
            gain,
            q,
        };
        assert_eq!(
            imported.filters(),
            [
                filter(FilterKind::LowShelf, 105.0, 6.5, 0.7),
                filter(FilterKind::Peaking, 1000.0, -2.6, 1.41),
                filter(FilterKind::HighShelf, 10000.0, 3.0, 0.7),
            ]
        );
        assert_eq!(imported.band_gains()[5], -2.6);
        assert_eq!(imported.filters_off_the_bands(), 2);
        assert_eq!(before.filters_off_the_bands(), 0);
        let written = toml::Table::try_from(&imported).unwrap();
        assert_eq!(written.try_into::<Enhancements>().unwrap(), imported);
        for refused in [
            "",
            "Preamp: -3 dB\n",
            "Filter 1: OFF PK Fc 50 Hz Gain 2 dB Q 1\n",
            "Filter 1: ON PK Fc 50 Hz Gain 12.5 dB Q 1\n",
            "Preamp: -13 dB\nFilter 1: ON PK Fc 50 Hz Gain 2 dB Q 1\n",
            "Filter 1: ON PK Fc 10 Hz Gain 2 dB Q 1\n",
            "Filter 1: ON PK Fc 50 Hz Gain 2 dB Q 0\n",
            "Filter 1: ON PK Fc 50 Hz Gain NaN dB Q 1\n",
            "Filter 1: ON NO Fc 50 Hz\n",
            "Filter 1: ON LS Fc 50 Hz Gain 2 dB\n",
            "Filter 1: ON PK Fc 50 Hz Gain 2 dB BW Oct 0.5\n",
            "GraphicEQ: 20 -0.5; 21 -0.5\n",
            "Channel: L\nFilter 1: ON PK Fc 50 Hz Gain 2 dB Q 1\n",
        ] {
            assert_eq!(before.with_imported(refused), None, "{refused}");
        }
        let too_many = "Filter: ON PK Fc 50 Hz Gain 2 dB Q 1\n".repeat(MOST_FILTERS + 1);
        assert_eq!(before.with_imported(&too_many), None);
        let fixed_band = before
            .with_imported("Filter 1: ON PK Fc 31 Hz Gain 5 dB Q 1.41\n")
            .unwrap();
        assert_eq!(fixed_band.band_gains()[0], 5.0);
        assert_eq!(fixed_band.filters_off_the_bands(), 0);
        assert_eq!(fixed_band.filters()[0].frequency, 31.0);
        assert_eq!(
            fixed_band.with_band(0, 2.0).filters(),
            [Filter::band(32.0, 2.0)]
        );
    }
}
