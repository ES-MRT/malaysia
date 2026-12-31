use futures_channel::mpsc::UnboundedReceiver;
use services::sound::Volume;

use crate::shared::base::bus::Requests;

const WAVE_CENTRE: f32 = 10.4;
const WAVE_RADII: [f32; 3] = [3.0, 5.6, 8.2];
const WAVE_COS: f32 = 0.766;
const WAVE_SIN: f32 = 0.643;
const UNLIT: f32 = 0.25;

static VOLUME_KEYS: Requests<Volume> = Requests::new();

pub(crate) fn volume_keys() -> UnboundedReceiver<Volume> {
    VOLUME_KEYS.receiver()
}

pub(crate) fn volume_key_pressed(volume: Volume) {
    VOLUME_KEYS.send_all(volume);
}

pub(crate) fn speaker_glyph(volume: Volume) -> String {
    let waves: String = match volume.muted {
        true => r#"<path d="M4.2 4.2 17.8 17.8"/>"#.to_owned(),
        false => WAVE_RADII
            .iter()
            .enumerate()
            .map(|(index, radius)| {
                let lit = volume.level > index as f32 / WAVE_RADII.len() as f32;
                let opacity = if lit { 1.0 } else { UNLIT };
                let x = WAVE_CENTRE + radius * WAVE_COS;
                let (top, bottom) = (11.0 - radius * WAVE_SIN, 11.0 + radius * WAVE_SIN);
                format!(
                    r#"<path stroke-opacity="{opacity}" d="M{x:.2} {top:.2}A{radius} {radius} 0 0 1 {x:.2} {bottom:.2}"/>"#
                )
            })
            .collect(),
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 22 22"><path fill="currentColor" d="M5.4 8.9h2.2l3.6-3.1v10.4l-3.6-3.1H5.4a.8.8 0 0 1-.8-.8V9.7a.8.8 0 0 1 .8-.8Z"/><g fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round">{waves}</g></svg>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speaker_lights_one_wave_per_third_of_the_volume_and_shows_a_slash_when_muted() {
        let lit = |level, muted| {
            speaker_glyph(Volume {
                level,
                muted,
                playing: false,
            })
            .matches(r#"stroke-opacity="1""#)
            .count()
        };
        assert_eq!(lit(0.0, false), 0);
        assert_eq!(lit(0.5, false), 2);
        assert_eq!(lit(1.0, false), 3);
        assert_eq!(lit(1.0, true), 0);
        assert!(
            speaker_glyph(Volume {
                level: 1.0,
                muted: true,
                playing: false
            })
            .contains("M4.2 4.2")
        );
    }
}
