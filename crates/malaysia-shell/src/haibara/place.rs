use std::path::PathBuf;

use ctdesign::MENUBAR_HEIGHT;
use malaysia_config::{Dock, Orientation};
use malaysia_design::{DOCK_EDGE_GAP, DOCK_HEIGHT, DOCK_ICON, SPOTLIGHT_APPS_HEIGHT};

fn file() -> Option<PathBuf> {
    Some(ctappearance::xdg::config_home()?.join("malaysia/haibara-position"))
}

pub type Spot = ((f32, f32), (f32, f32));

pub fn load() -> Option<Spot> {
    parse(&std::fs::read_to_string(file()?).ok()?)
}

fn parse(text: &str) -> Option<Spot> {
    let numbers: Vec<f32> = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [x, y, width, height] = numbers[..] else {
        return None;
    };
    Some(((x, y), (width, height)))
}

pub fn save(((x, y), (width, height)): Spot) {
    let Some(file) = file() else { return };
    let text = format!("{} {} {width} {height}\n", x.round(), y.round());
    if let Err(error) = ctappearance::replace_file(&file, text.as_bytes(), 0o600) {
        eprintln!("the search window's place was not saved: {error}");
    }
}

pub fn default_spot(screen: (f32, f32), width: f32) -> (f32, f32) {
    (
        ((screen.0 - width) / 2.0).round(),
        ((screen.1 - SPOTLIGHT_APPS_HEIGHT) / 2.0).round(),
    )
}

pub fn dock_edges() -> [f32; 3] {
    let dock = Dock::load();
    let reach = match dock.autohide {
        true => 0.0,
        false => DOCK_EDGE_GAP + DOCK_HEIGHT * dock.tilesize / DOCK_ICON,
    };
    match dock.orientation {
        Orientation::Left => [reach, 0.0, 0.0],
        Orientation::Right => [0.0, reach, 0.0],
        Orientation::Bottom => [0.0, 0.0, reach],
    }
}

pub fn clamp(
    (x, y): (f32, f32),
    size: (f32, f32),
    screen: (f32, f32),
    [left, right, bottom]: [f32; 3],
) -> (f32, f32) {
    let top = MENUBAR_HEIGHT as f32;
    (
        x.min(screen.0 - right - size.0).max(left),
        y.min(screen.1 - bottom - size.1).max(top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_place_keeps_the_screen_it_was_saved_on_and_older_files_are_ignored() {
        assert_eq!(
            parse("300 200 1920 1080\n"),
            Some(((300.0, 200.0), (1920.0, 1080.0)))
        );
        assert_eq!(parse("300 200\n"), None);
    }

    #[test]
    fn the_window_opens_where_the_mac_opens_it_on_two_screens() {
        assert_eq!(default_spot((2560.0, 1440.0), 640.0), (960.0, 432.0));
        assert_eq!(default_spot((1920.0, 1200.0), 640.0), (640.0, 312.0));
    }

    #[test]
    fn the_window_stops_at_the_screen_edges_and_under_the_menu_bar() {
        let (screen, size, free) = ((1920.0, 1080.0), (640.0, 57.0), [0.0; 3]);
        assert_eq!(
            clamp((5000.0, 5000.0), size, screen, free),
            (1280.0, 1023.0)
        );
        assert_eq!(
            clamp((-80.0, -80.0), size, screen, free),
            (0.0, MENUBAR_HEIGHT as f32)
        );
        assert_eq!(clamp((300.0, 200.0), size, screen, free), (300.0, 200.0));
        assert_eq!(
            clamp((0.0, 0.0), (844.0, 577.0), (800.0, 500.0), free).1,
            MENUBAR_HEIGHT as f32
        );
    }

    #[test]
    fn the_window_stops_short_of_the_dock_on_its_side() {
        let (screen, size) = ((1280.0, 720.0), (844.0, 577.0));
        assert_eq!(
            clamp((218.0, 288.0), size, screen, [0.0, 0.0, 70.0]),
            (218.0, 73.0)
        );
        assert_eq!(clamp((0.0, 288.0), size, screen, [80.0, 0.0, 0.0]).0, 80.0);
        assert_eq!(
            clamp((900.0, 30.0), size, screen, [0.0, 80.0, 0.0]).0,
            356.0
        );
    }
}
