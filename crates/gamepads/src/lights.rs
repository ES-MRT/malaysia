use std::fs;
use std::io;

use config::{Device, HomeLight, LightBar, PlayerLight};

use crate::devices::Controller;

const PLAYERS: usize = 4;
pub const DUALSENSE_PLAYERS: [u8; PLAYERS] = [0b00100, 0b01010, 0b10101, 0b11011];
const XPAD_PLAYER_ONE: usize = 6;
const HOME_DIM: u32 = 4;

pub fn light(controller: &Controller, device: &Device, connected: usize) -> io::Result<()> {
    let player = player_of(device.player, connected);
    let leds = fs::read_dir(format!("/sys{}/device/leds", controller.main.sysfs));
    for led in leds.into_iter().flatten().flatten() {
        let path = led.path();
        let most = fs::read_to_string(path.join("max_brightness"))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(1);
        for (file, value) in writes(&led.file_name().to_string_lossy(), most, device, player) {
            fs::write(path.join(file), value)?;
        }
    }
    Ok(())
}

fn player_of(chosen: PlayerLight, connected: usize) -> Option<usize> {
    match chosen {
        PlayerLight::Automatic => Some(connected.min(PLAYERS - 1)),
        PlayerLight::One => Some(0),
        PlayerLight::Two => Some(1),
        PlayerLight::Three => Some(2),
        PlayerLight::Four => Some(3),
        PlayerLight::Off => None,
    }
}

fn writes(
    name: &str,
    most: u32,
    device: &Device,
    player: Option<usize>,
) -> Vec<(&'static str, String)> {
    let [red, green, blue] = color(device.light_bar);
    let lit = |on: bool| ("brightness", if on { most } else { 0 }.to_string());
    let bar_on = device.light_bar != LightBar::Off;
    if name.starts_with("xpad") {
        return vec![(
            "brightness",
            player.map_or(0, |p| XPAD_PLAYER_ONE + p).to_string(),
        )];
    }
    let mut parts = name.rsplit(':');
    let (function, colour) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let number = function
        .strip_prefix("player-")
        .and_then(|number| number.parse::<usize>().ok())
        .map(|number| number - 1);
    match (function, colour, number) {
        ("indicator", "rgb", _) => vec![
            ("multi_intensity", format!("{red} {green} {blue}")),
            lit(bar_on),
        ],
        ("red", _, _) => vec![("brightness", red.to_string())],
        ("green", _, _) => vec![("brightness", green.to_string())],
        ("blue", _, _) => vec![("brightness", blue.to_string())],
        ("global", _, _) => vec![lit(bar_on)],
        (_, "blue", Some(PLAYERS)) => vec![(
            "brightness",
            match device.home_light {
                HomeLight::On => most,
                HomeLight::Dim => most.div_ceil(HOME_DIM),
                HomeLight::Off => 0,
            }
            .to_string(),
        )],
        (_, "white", Some(led)) => vec![lit(
            player.is_some_and(|p| DUALSENSE_PLAYERS[p] >> led & 1 == 1)
        )],
        (_, _, Some(led)) => vec![lit(player.is_some_and(|p| led <= p))],
        _ => Vec::new(),
    }
}

pub const fn color(bar: LightBar) -> [u8; 3] {
    match bar {
        LightBar::Blue => [0, 0, 255],
        LightBar::Red => [255, 0, 0],
        LightBar::Green => [0, 255, 0],
        LightBar::Pink => [255, 32, 160],
        LightBar::White => [255, 255, 255],
        LightBar::Off => [0, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(player_bar: LightBar, home_light: HomeLight) -> Device {
        Device {
            light_bar: player_bar,
            home_light,
            ..Device::default()
        }
    }

    fn lit_leds(prefix: &str, count: usize, player: Option<usize>) -> Vec<usize> {
        let device = device(LightBar::Blue, HomeLight::On);
        (1..=count)
            .filter(|n| {
                writes(&format!("{prefix}{n}"), 1, &device, player)
                    == [("brightness", "1".to_owned())]
            })
            .collect()
    }

    #[test]
    fn each_player_lights_the_pattern_its_own_console_shows() {
        let dualsense: Vec<_> = (0..4)
            .map(|p| lit_leds("input9:white:player-", 5, Some(p)))
            .collect();
        assert_eq!(
            dualsense,
            [vec![3], vec![2, 4], vec![1, 3, 5], vec![1, 2, 4, 5]]
        );
        let switch: Vec<_> = (0..4)
            .map(|p| lit_leds("0005:057E:2009.0001:green:player-", 4, Some(p)))
            .collect();
        assert_eq!(
            switch,
            [vec![1], vec![1, 2], vec![1, 2, 3], vec![1, 2, 3, 4]]
        );
        assert!(lit_leds("input9:white:player-", 5, None).is_empty());
        let xpad = |player| writes("xpad0", 15, &device(LightBar::Blue, HomeLight::On), player);
        assert_eq!(xpad(Some(2)), [("brightness", "8".to_owned())]);
        assert_eq!(xpad(None), [("brightness", "0".to_owned())]);
    }

    #[test]
    fn controllers_nobody_configured_light_a_different_number_each() {
        let chosen = Device::default().player;
        let lit: Vec<_> = (0..PLAYERS).map(|n| player_of(chosen, n)).collect();
        assert_eq!(lit, [Some(0), Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn the_light_bar_takes_its_colour_on_both_playstation_drivers_and_the_home_light_dims() {
        let pink = device(LightBar::Pink, HomeLight::Dim);
        assert_eq!(
            writes("input9:rgb:indicator", 255, &pink, Some(0)),
            [
                ("multi_intensity", "255 32 160".to_owned()),
                ("brightness", "255".to_owned())
            ]
        );
        assert_eq!(
            writes("input7:green", 255, &pink, Some(0)),
            [("brightness", "32".to_owned())]
        );
        let off = device(LightBar::Off, HomeLight::Off);
        assert_eq!(
            writes("input7:global", 1, &off, Some(0)),
            [("brightness", "0".to_owned())]
        );
        assert_eq!(
            writes("input9:rgb:indicator", 255, &off, Some(0))[1],
            ("brightness", "0".to_owned())
        );
        let home = |light| {
            writes(
                "0005:057E:2009.0001:blue:player-5",
                15,
                &device(LightBar::Blue, light),
                Some(0),
            )
        };
        assert_eq!(home(HomeLight::Dim), [("brightness", "4".to_owned())]);
        assert_eq!(home(HomeLight::Off), [("brightness", "0".to_owned())]);
    }
}
