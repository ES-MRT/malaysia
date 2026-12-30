use config::{Curve, Pedal, Stick, Triggers};

pub fn stick((x, y): (f32, f32), stick: &Stick) -> (f32, f32) {
    let x = if stick.invert_x { -x } else { x };
    let y = if stick.invert_y { -y } else { y };
    let reach = x.hypot(y);
    if reach <= stick.dead_zone {
        return (0.0, 0.0);
    }
    let travel = (reach - stick.dead_zone) / (stick.outer - stick.dead_zone).max(f32::EPSILON);
    let shaped = curved(travel.clamp(0.0, 1.0), stick.curve, stick.custom);
    (x / reach * shaped, y / reach * shaped)
}

pub fn travel(level: f32, start: f32, end: f32, curve: Curve, custom: f32) -> f32 {
    let travel = (level - start) / (end - start).max(f32::EPSILON);
    curved(travel.clamp(0.0, 1.0), curve, custom)
}

pub fn trigger(level: f32, triggers: &Triggers) -> f32 {
    let shaped = travel(
        level,
        triggers.start,
        triggers.end,
        triggers.curve,
        triggers.custom,
    );
    match triggers.as_buttons {
        true => f32::from(u8::from(shaped >= 0.5)),
        false => shaped,
    }
}

pub fn pedal(level: f32, pedal: &Pedal) -> f32 {
    let level = if pedal.invert { 1.0 - level } else { level };
    travel(level, pedal.start, pedal.end, pedal.curve, pedal.custom)
}

pub fn steering(offset: f32, dead_zone: f32, curve: Curve, custom: f32, invert: bool) -> f32 {
    let offset = if invert { -offset } else { offset };
    let reach = offset.abs();
    if reach <= dead_zone {
        return 0.0;
    }
    curved(
        ((reach - dead_zone) / (1.0 - dead_zone).max(f32::EPSILON)).min(1.0),
        curve,
        custom,
    ) * offset.signum()
}

pub fn curved(travel: f32, curve: Curve, custom: f32) -> f32 {
    travel.powf(curve.power(custom))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stick_inside_its_dead_zone_is_still_and_past_its_outer_zone_is_full() {
        let shape = Stick::default();
        assert_eq!(stick((0.05, 0.05), &shape), (0.0, 0.0));
        let (x, y) = stick((0.0, -0.97), &shape);
        assert_eq!((x, y), (0.0, -1.0));
        let (x, _) = stick((0.5, 0.0), &shape);
        assert!((x - (0.5 - 0.08) / (0.95 - 0.08)).abs() < 1e-5);
    }

    #[test]
    fn a_smooth_curve_answers_less_in_the_middle_and_the_same_at_the_ends() {
        let smooth = Stick {
            curve: Curve::Smooth,
            dead_zone: 0.0,
            outer: 1.0,
            ..Stick::default()
        };
        assert!(stick((0.5, 0.0), &smooth).0 < 0.5);
        assert_eq!(stick((1.0, 0.0), &smooth).0, 1.0);
    }

    #[test]
    fn an_inverted_axis_turns_round_before_the_dead_zone() {
        let inverted = Stick {
            invert_y: true,
            dead_zone: 0.0,
            outer: 1.0,
            ..Stick::default()
        };
        assert_eq!(stick((0.0, 0.4), &inverted), (0.0, -0.4));
    }

    #[test]
    fn a_trigger_counts_from_its_start_reaches_full_at_its_end_and_as_a_button_turns_on_halfway() {
        let triggers = Triggers::default();
        assert_eq!(trigger(0.04, &triggers), 0.0);
        assert_eq!(trigger(0.96, &triggers), 1.0);
        let buttons = Triggers {
            as_buttons: true,
            ..triggers
        };
        assert_eq!(trigger(0.4, &buttons), 0.0);
        assert_eq!(trigger(0.6, &buttons), 1.0);
    }

    #[test]
    fn steering_keeps_its_side_and_an_inverted_pedal_reads_from_the_other_end() {
        assert_eq!(steering(-0.5, 0.0, Curve::Linear, 1.0, false), -0.5);
        assert_eq!(steering(0.02, 0.05, Curve::Linear, 1.0, false), 0.0);
        assert_eq!(steering(0.5, 0.0, Curve::Linear, 1.0, true), -0.5);
        let pedal_shape = Pedal {
            start: 0.0,
            end: 1.0,
            invert: true,
            ..Pedal::default()
        };
        assert_eq!(pedal(0.25, &pedal_shape), 0.75);
    }
}
