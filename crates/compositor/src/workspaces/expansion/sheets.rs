use smithay::utils::{Logical, Point};

pub fn beside(
    slot: Point<f64, Logical>,
    scale: f64,
    window: Point<f64, Logical>,
    sheet: Point<f64, Logical>,
) -> Point<f64, Logical> {
    slot + (sheet - window).upscale(scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_keeps_its_place_on_its_window_at_the_windows_scale() {
        let slot = Point::from((100.0, 50.0));
        let window = Point::from((200.0, 100.0));
        let sheet = Point::from((400.0, 130.0));
        assert_eq!(beside(slot, 0.5, window, sheet), Point::from((200.0, 65.0)));
        assert_eq!(beside(slot, 0.5, window, window), slot);
    }
}
