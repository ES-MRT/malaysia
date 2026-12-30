use config::MouseKind;
use ctdesign::Rgba;

use super::charts::*;
use super::pads::*;
use super::wheels::*;
use super::*;
use crate::mouse_drawings::mouse_svg;

const PADS: [Pad; 10] = [
    Pad::Xbox360,
    Pad::XboxOne,
    Pad::Elite,
    Pad::DualShock4,
    Pad::DualSense,
    Pad::SwitchPro,
    Pad::Switch2Pro,
    Pad::Steam2026,
    Pad::Steam2015,
    Pad::Generic,
];
const BLUE: Rgba = Rgba::rgb8(0x00, 0x78, 0xf9);

fn looks() -> [Look; 3] {
    [
        Look::default(),
        Look {
            lit: [
                Piece::South,
                Piece::LeftTrigger,
                Piece::Up,
                Piece::LeftStick,
                Piece::Touchpad,
                Piece::LeftPad,
            ]
            .into_iter()
            .collect(),
            left_trigger: Some(0.62),
            ..Look::default()
        },
        Look {
            lit: [
                Piece::LeftShoulder,
                Piece::RightShoulder,
                Piece::Mute,
                Piece::RightPad,
                Piece::Home,
                Piece::Small(0),
            ]
            .into_iter()
            .collect(),
            left_stick: (0.5, -0.4),
            right_stick: (-1.0, 1.0),
            right_trigger: Some(1.0),
            ..Look::default()
        },
    ]
}

fn well_formed(svg: &str) {
    if let Err(error) = roxmltree::Document::parse(svg) {
        panic!("{error}: {svg}");
    }
}

#[test]
fn every_drawing_is_a_well_formed_svg_in_every_look_and_light() {
    for light in [Light::Accent(BLUE), Light::Multicolor] {
        for pad in PADS {
            for look in looks() {
                well_formed(&pad_svg(pad, &look, light));
            }
        }
        for style in 1..=6 {
            for angle in [-120.0, 0.0, 45.0] {
                well_formed(&wheel_svg(angle, style, light));
                well_formed(&flat_wheel_svg(angle, style, light));
            }
        }
    }
    for pad in PADS {
        well_formed(&pad_icon_svg(pad));
    }
    well_formed(wheel_icon_svg());
    well_formed(&stick_graph_svg(0.42, -0.3, 0.08, true, BLUE));
    well_formed(&curve_chart_svg(1.6, Some(0.5), BLUE));
    well_formed(&traces_svg(
        &[&[0.0, 0.5, 1.0], &[1.0, 0.2]],
        3,
        474.0,
        110.0,
        &[BLUE, BLUE],
    ));
    well_formed(&bar_svg(0.62, 22.0, 110.0, [Some(0.05), Some(0.95)], BLUE));
    well_formed(&gate_svg("R", BLUE));
    well_formed(&slot_svg(3, 1, BLUE));
}

#[test]
fn a_trace_with_fewer_samples_than_the_chart_ends_at_its_right_edge() {
    let drawn = traces_svg(&[&[0.0, 1.0]], 5, 48.0, 20.0, &[BLUE]);
    assert!(drawn.contains("M34.0 15.0L44.0 5.0"));
}

#[test]
fn two_different_drawings_never_share_a_gradient_id() {
    let [plain, lit, _] = looks();
    let ids = |svg: String| {
        svg.split("id=\"")
            .skip(1)
            .map(|rest| rest[..8].to_owned())
            .collect::<Vec<_>>()
    };
    let plain = ids(pad_svg(Pad::DualSense, &plain, Light::Accent(BLUE)));
    let lit = ids(pad_svg(Pad::DualSense, &lit, Light::Accent(BLUE)));
    assert!(plain.iter().all(|id| !lit.contains(id)));
}

#[test]
fn no_gradient_lies_on_an_ellipse_because_skia_paints_it_solid() {
    let shaded_ellipses = |svg: String| {
        svg.split("<ellipse")
            .skip(1)
            .filter(|rest| rest[..rest.find('>').unwrap_or(rest.len())].contains("url("))
            .count()
    };
    for pad in PADS {
        for look in looks() {
            assert_eq!(shaded_ellipses(pad_svg(pad, &look, Light::Multicolor)), 0);
        }
    }
    for style in 1..=6 {
        assert_eq!(shaded_ellipses(wheel_svg(0.0, style, Light::Multicolor)), 0);
        assert_eq!(
            shaded_ellipses(flat_wheel_svg(0.0, style, Light::Multicolor)),
            0
        );
    }
    for kind in [
        MouseKind::Basic,
        MouseKind::Sides,
        MouseKind::Ergonomic,
        MouseKind::Gaming,
        MouseKind::Mmo,
        MouseKind::Vertical,
        MouseKind::Trackball,
    ] {
        for top in [true, false] {
            assert_eq!(shaded_ellipses(mouse_svg(kind, top, &[], &[], BLUE)), 0);
        }
    }
}
