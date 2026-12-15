use ctdesign::{
    DOCK_DOT, DOCK_END_PADDING, DOCK_HEIGHT, DOCK_ICON, DOCK_RADIUS, DOCK_SEPARATOR_LENGTH,
    DOCK_SEPARATOR_SLOT, DOCK_TILE_SIZE,
};

pub const MAGNIFY_REACH: f32 = 3.75;
pub const SCREEN_MARGIN: f32 = 0.035;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Icon,
    Separator,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub icon: f32,
    pub pitch: f32,
    pub thickness: f32,
    pub radius: f32,
    pub end_padding: f32,
    pub separator: f32,
    pub separator_length: f32,
    pub dot: f32,
}

impl Metrics {
    pub fn new(icon: f32) -> Metrics {
        let scaled = |measured: f32| measured * icon / DOCK_ICON;
        Metrics {
            icon,
            pitch: scaled(DOCK_TILE_SIZE),
            thickness: scaled(DOCK_HEIGHT),
            radius: scaled(DOCK_RADIUS),
            end_padding: scaled(DOCK_END_PADDING),
            separator: scaled(DOCK_SEPARATOR_SLOT),
            separator_length: scaled(DOCK_SEPARATOR_LENGTH),
            dot: DOCK_DOT,
        }
    }

    fn rest_length(&self, slots: &[Slot]) -> f32 {
        slots.iter().map(|slot| self.slot_length(*slot)).sum()
    }

    fn slot_length(&self, slot: Slot) -> f32 {
        match slot {
            Slot::Icon => self.pitch,
            Slot::Separator => self.separator,
        }
    }
}

pub fn fitted_icon(requested: f32, screen_length: f32, slots: &[Slot]) -> f32 {
    let rest = Metrics::new(requested);
    let length = rest.rest_length(slots) + 2.0 * rest.end_padding;
    let available = screen_length * (1.0 - 2.0 * SCREEN_MARGIN);
    match length > available && length > 0.0 {
        true => requested * available / length,
        false => requested,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub start: f32,
    pub length: f32,
    pub size: f32,
}

impl Placed {
    pub fn center(&self) -> f32 {
        self.start + self.length / 2.0
    }
}

pub fn falloff(distance_in_pitches: f32) -> f32 {
    match distance_in_pitches.abs() < MAGNIFY_REACH {
        true => (1.0 + (std::f32::consts::PI * distance_in_pitches / MAGNIFY_REACH).cos()) / 2.0,
        false => 0.0,
    }
}

pub fn layout(
    slots: &[Slot],
    metrics: &Metrics,
    largesize: f32,
    center: f32,
    pointer: Option<f32>,
    magnified: f32,
    placed: &mut Vec<Placed>,
) -> (f32, f32) {
    placed.clear();
    let rest_start = center - metrics.rest_length(slots) / 2.0;
    let mut cursor = rest_start;
    let gap = metrics.pitch - metrics.icon;
    for slot in slots {
        let rest = metrics.slot_length(*slot);
        let rest_center = cursor + rest / 2.0;
        cursor += rest;
        let size = match slot {
            Slot::Separator => metrics.icon,
            Slot::Icon => {
                let grow = pointer.map_or(0.0, |at| falloff((at - rest_center) / metrics.pitch));
                metrics.icon + (largesize.max(metrics.icon) - metrics.icon) * grow * magnified
            }
        };
        let length = match slot {
            Slot::Separator => rest,
            Slot::Icon => size + gap,
        };
        placed.push(Placed {
            start: 0.0,
            length,
            size,
        });
    }
    let total: f32 = placed.iter().map(|slot| slot.length).sum();
    let first = pointer.map_or(center - total / 2.0, |at| {
        anchored_start(slots, metrics, placed, rest_start, at)
    });
    let mut start = first;
    for slot in placed.iter_mut() {
        slot.start = start;
        start += slot.length;
    }
    (
        first - metrics.end_padding,
        total + 2.0 * metrics.end_padding,
    )
}

fn anchored_start(
    slots: &[Slot],
    metrics: &Metrics,
    placed: &[Placed],
    rest_start: f32,
    pointer: f32,
) -> f32 {
    let mut rest_cursor = rest_start;
    let mut grown_before = 0.0;
    for (slot, grown) in slots.iter().zip(placed) {
        let rest = metrics.slot_length(*slot);
        let share_before = ((pointer - rest_cursor) / rest).clamp(0.0, 1.0);
        grown_before += (grown.length - rest) * share_before;
        rest_cursor += rest;
    }
    rest_start - grown_before
}

pub fn slot_at(placed: &[Placed], main: f32) -> Option<usize> {
    placed
        .iter()
        .position(|slot| (slot.start..slot.start + slot.length).contains(&main))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn laid_out(pointer: Option<f32>) -> (Vec<Placed>, f32, f32) {
        let slots = [Slot::Icon; 9];
        let mut placed = Vec::new();
        let (start, length) = layout(
            &slots,
            &Metrics::new(48.0),
            128.0,
            500.0,
            pointer,
            1.0,
            &mut placed,
        );
        (placed, start, length)
    }

    #[test]
    fn the_icon_under_the_pointer_reaches_largesize_and_far_icons_keep_tilesize() {
        let (placed, ..) = laid_out(Some(500.0));
        assert_eq!(placed[4].size, 128.0);
        assert_eq!(placed[0].size, 48.0);
        assert!(placed[3].size > 48.0 && placed[3].size < 128.0);
        assert!((placed[3].size - placed[5].size).abs() < 1e-3);
    }

    #[test]
    fn the_spread_fades_out_before_the_fourth_icon_and_the_second_grows_as_on_the_mac() {
        assert!(falloff(3.7) > 0.0);
        assert_eq!(falloff(3.75), 0.0);
        assert_eq!(falloff(0.0), 1.0);
        assert!((falloff(2.0) - 0.45).abs() < 0.01);
    }

    #[test]
    fn the_bar_stays_centred_and_grows_while_magnified() {
        let (_, rest_start, rest_length) = laid_out(None);
        let (_, start, length) = laid_out(Some(500.0));
        assert!(length > rest_length);
        assert!((rest_start + rest_length / 2.0 - 500.0).abs() < 1e-3);
        assert!((start + length / 2.0 - 500.0).abs() < 1e-3);
    }

    #[test]
    fn the_icon_under_the_pointer_keeps_its_rest_centre_as_on_the_mac() {
        let (rest, ..) = laid_out(None);
        let (placed, start, length) = laid_out(Some(rest[1].center()));
        assert!((placed[1].center() - rest[1].center()).abs() < 1e-3);
        assert!(start + length / 2.0 > 500.0);
    }

    #[test]
    fn the_measured_dock_at_59_points_keeps_its_measures() {
        let metrics = Metrics::new(DOCK_ICON);
        assert_eq!(metrics.thickness, DOCK_HEIGHT);
        assert_eq!(metrics.pitch, DOCK_TILE_SIZE);
    }

    #[test]
    fn a_dock_wider_than_the_screen_shrinks_its_icons_to_fit() {
        let slots = [Slot::Icon; 30];
        let icon = fitted_icon(128.0, 1280.0, &slots);
        let metrics = Metrics::new(icon);
        let length = 30.0 * metrics.pitch + 2.0 * metrics.end_padding;
        assert!((length - 1280.0 * (1.0 - 2.0 * SCREEN_MARGIN)).abs() < 1e-2);
        assert_eq!(fitted_icon(48.0, 1920.0, &slots[..5]), 48.0);
    }
}
