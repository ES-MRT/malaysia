use std::path::PathBuf;

use ctdesign::MENUBAR_HEIGHT;
use malaysia_config::{Dock, Orientation};
use malaysia_design::{DOCK_EDGE_GAP, DOCK_HEIGHT, DOCK_ICON, SPOTLIGHT_TOP_FRACTION};

fn file() -> Option<PathBuf> {
    Some(ctappearance::xdg::config_home()?.join("malaysia/haibara-position"))
}

pub fn load() -> Option<(f32, f32)> {
    let text = std::fs::read_to_string(file()?).ok()?;
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

pub fn save((x, y): (f32, f32)) {
    let Some(file) = file() else { return };
    let text = format!("{} {}\n", x.round(), y.round());
    if let Err(error) = ctappearance::replace_file(&file, text.as_bytes(), 0o600) {
        eprintln!("the search window's place was not saved: {error}");
    }
}

pub fn default_spot(screen: (f32, f32), width: f32) -> (f32, f32) {
    (
        ((screen.0 - width) / 2.0).round(),
        (screen.1 * SPOTLIGHT_TOP_FRACTION).round(),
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
