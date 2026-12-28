use config::RefreshRate;
use smithay::output::Mode;

pub const EDID_DESCRIPTORS: std::ops::Range<usize> = 54..126;
pub const EDID_DESCRIPTOR_LENGTH: usize = 18;
const EDID_RANGE_LIMITS: u8 = 0xFD;
const EDID_MINIMUM_OFFSET: u8 = 0b11;
const EDID_RATE_OFFSET: u32 = 255;

pub fn native_rates(modes: &[Mode], preferred: usize) -> Vec<u32> {
    let mut rates: Vec<u32> = modes
        .iter()
        .filter(|mode| mode.size == modes[preferred].size)
        .map(|mode| mode.refresh as u32)
        .collect();
    rates.sort_unstable_by(|a, b| b.cmp(a));
    rates.dedup();
    rates
}

pub fn sizes(modes: &[Mode]) -> Vec<(i32, i32)> {
    let mut sizes: Vec<(i32, i32)> = modes
        .iter()
        .map(|mode| (mode.size.w, mode.size.h))
        .collect();
    sizes.sort_unstable_by_key(|&(width, height)| std::cmp::Reverse((width * height, width)));
    sizes.dedup();
    sizes
}

pub fn base(modes: &[Mode], preferred: usize, wanted: Option<(i32, i32)>) -> usize {
    wanted
        .and_then(|wanted| {
            modes
                .iter()
                .position(|mode| (mode.size.w, mode.size.h) == wanted)
        })
        .unwrap_or(preferred)
}

pub fn choose(
    modes: &[Mode],
    preferred: usize,
    wanted: Option<RefreshRate>,
    variable: bool,
) -> (usize, bool) {
    let native = || {
        modes
            .iter()
            .enumerate()
            .filter(|(_, mode)| mode.size == modes[preferred].size)
    };
    let fastest = native()
        .rev()
        .max_by_key(|(_, mode)| mode.refresh)
        .map_or(preferred, |(index, _)| index);
    match wanted {
        Some(RefreshRate::Millihertz(rate)) => (
            native()
                .find(|(_, mode)| mode.refresh as u32 == rate)
                .map_or(fastest, |(index, _)| index),
            false,
        ),
        Some(RefreshRate::Variable | RefreshRate::VariableFullScreen) | None => (fastest, variable),
    }
}

pub fn variable(
    offered: bool,
    wanted: Option<RefreshRate>,
    followed_full_screen: bool,
    varying: bool,
) -> (bool, bool) {
    let follows_full_screen = offered && wanted == Some(RefreshRate::VariableFullScreen);
    let variable = match follows_full_screen {
        true => followed_full_screen && varying,
        false => offered,
    };
    (follows_full_screen, variable)
}

pub fn variable_minimum(edid: &[u8]) -> Option<u32> {
    edid.get(EDID_DESCRIPTORS)?
        .as_chunks::<EDID_DESCRIPTOR_LENGTH>()
        .0
        .iter()
        .find(|descriptor| descriptor[..3] == [0, 0, 0] && descriptor[3] == EDID_RANGE_LIMITS)
        .map(|descriptor| {
            let offset = descriptor[4] & EDID_MINIMUM_OFFSET == EDID_MINIMUM_OFFSET;
            u32::from(descriptor[5]) + if offset { EDID_RATE_OFFSET } else { 0 }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: i32, height: i32, refresh: i32) -> Mode {
        Mode {
            size: (width, height).into(),
            refresh,
        }
    }

    fn connector() -> Vec<Mode> {
        vec![
            mode(2560, 1440, 59951),
            mode(2560, 1440, 143973),
            mode(1920, 1080, 165000),
            mode(2560, 1440, 119998),
            mode(2560, 1440, 59951),
            mode(1920, 1080, 60000),
            mode(3840, 2160, 30000),
        ]
    }

    #[test]
    fn each_resolution_is_offered_once_largest_first_and_a_stored_one_picks_its_modes() {
        assert_eq!(
            sizes(&connector()),
            [(3840, 2160), (2560, 1440), (1920, 1080)]
        );
        assert_eq!(base(&connector(), 1, Some((1920, 1080))), 2);
        assert_eq!(base(&connector(), 1, Some((800, 600))), 1);
        assert_eq!(choose(&connector(), 2, None, false), (2, false));
    }

    #[test]
    fn the_native_resolution_runs_at_its_fastest_rate_and_variable_when_the_display_can() {
        let modes = connector();
        assert_eq!(choose(&modes, 0, None, false), (1, false));
        assert_eq!(choose(&modes, 0, None, true), (1, true));
        assert_eq!(choose(&modes, 5, None, false), (2, false));
        assert_eq!(choose(&modes, 6, None, true), (6, true));
    }

    #[test]
    fn between_modes_of_one_rate_the_first_listed_runs_which_is_the_progressive_one() {
        let modes = [
            mode(1920, 1080, 60000),
            mode(1920, 1080, 60000),
            mode(1920, 1080, 50000),
        ];
        assert_eq!(choose(&modes, 0, None, false), (0, false));
        assert_eq!(choose(&modes, 2, None, false), (0, false));
    }

    #[test]
    fn a_stored_rate_is_kept_at_the_native_resolution_and_turns_variable_refresh_off() {
        let modes = connector();
        let wanted = |rate| Some(RefreshRate::Millihertz(rate));
        assert_eq!(choose(&modes, 0, wanted(119998), true), (3, false));
        assert_eq!(choose(&modes, 0, wanted(165000), true), (1, false));
        assert_eq!(
            choose(&modes, 0, Some(RefreshRate::Variable), false),
            (1, false)
        );
        assert_eq!(
            choose(&modes, 0, Some(RefreshRate::Variable), true),
            (1, true)
        );
    }

    #[test]
    fn variable_refresh_only_in_full_screen_starts_off_and_a_settings_change_keeps_a_game_varying()
    {
        let only_full_screen = Some(RefreshRate::VariableFullScreen);
        assert_eq!(variable(true, only_full_screen, false, true), (true, false));
        assert_eq!(variable(true, only_full_screen, true, true), (true, true));
        assert_eq!(variable(true, only_full_screen, true, false), (true, false));
        assert_eq!(
            variable(false, only_full_screen, true, true),
            (false, false)
        );
        assert_eq!(
            variable(true, Some(RefreshRate::Variable), true, false),
            (false, true)
        );
        assert_eq!(variable(true, None, false, false), (false, true));
    }

    #[test]
    fn the_offered_rates_are_the_native_resolutions_fastest_first_without_repeats() {
        assert_eq!(native_rates(&connector(), 0), [143973, 119998, 59951]);
        assert_eq!(native_rates(&connector(), 2), [165000, 60000]);
    }

    #[test]
    fn the_variable_minimum_comes_from_the_edid_range_limits_with_its_offset() {
        let mut edid = vec![0; 128];
        edid[72..79].copy_from_slice(&[0, 0, 0, EDID_RANGE_LIMITS, 0, 48, 144]);
        assert_eq!(variable_minimum(&edid), Some(48));
        edid[76] = 0b11;
        assert_eq!(variable_minimum(&edid), Some(303));
        edid[76] = 0b10;
        assert_eq!(variable_minimum(&edid), Some(48));
        assert_eq!(variable_minimum(&edid[..100]), None);
        assert_eq!(variable_minimum(&[0; 128]), None);
    }
}
