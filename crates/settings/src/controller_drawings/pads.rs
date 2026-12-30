use super::kinds::KINDS;
use super::{
    CENTRED, DpadStyle, Face, Kind, Light, Look, Pad, Piece, Shades, Shoulders, document, rounded,
    tone,
};

pub(super) const INK: &str = "#1d1d1f";
pub(super) const PALE: &str = "#f2f2f7";
pub(super) const FIT: (f64, f64, f64) = (15.0, 17.0, 0.9);
pub(super) const FACE_PIECES: [Piece; 4] = [Piece::South, Piece::West, Piece::East, Piece::North];
const FAINT: &str = r#"stroke-opacity=".55""#;
const PLAYSTATION_SHAPES: [&str; 4] = [
    "M-3 -3L3 3M3 -3L-3 3",
    "M-3 -3H3V3H-3Z",
    "M3.3 0A3.3 3.3 0 1 1 -3.3 0A3.3 3.3 0 1 1 3.3 0Z",
    "M0 -3.6L3.6 2.7H-3.6Z",
];
const ARMS: [(Piece, u32); 4] = [
    (Piece::Up, 0),
    (Piece::Right, 90),
    (Piece::Down, 180),
    (Piece::Left, 270),
];
const SHADOW: [(f64, &str, Option<f64>); 3] = [
    (0.0, "#000000", Some(0.3)),
    (0.6, "#000000", Some(0.12)),
    (1.0, "#000000", Some(0.0)),
];

pub(super) fn kind(pad: Pad) -> &'static Kind {
    &KINDS[pad as usize]
}

fn stroked(color: &str, width: f64, extra: &str) -> String {
    format!(
        r#"fill="none" stroke="{color}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round" {extra}"#
    )
}

pub fn pad_svg(pad: Pad, look: &Look, light: Light) -> String {
    let kind = kind(pad);
    let (accent, own_faces) = match light {
        Light::Accent(color) => (color.to_hex(), None),
        Light::Multicolor => (kind.multicolor.0.to_owned(), kind.multicolor.1),
    };
    let accent = accent.as_str();
    let lit = |piece| look.lit.contains(piece);
    let tint = |piece, color| if lit(piece) { accent } else { color };
    let dark = kind.dark;
    let fg = if dark { PALE } else { INK };
    let edge = if dark {
        r##"stroke="#f2f2f7" stroke-opacity=".5""##
    } else {
        r##"stroke="#000000" stroke-opacity=".55""##
    };
    let d = kind.outline;
    let mut shades = Shades::default();
    let mut o = format!(
        r#"<circle r="1" transform="matrix(122 0 0 6.5 150 195.5)" fill="{}"/>"#,
        shades.radial(&SHADOW, CENTRED)
    );
    let trigger_color = if dark { "#6c6f76" } else { "#c9ccd2" };
    let triggers = [
        (Piece::LeftTrigger, look.left_trigger),
        (Piece::RightTrigger, look.right_trigger),
    ];
    let trigger_fill = |shades: &mut Shades,
                        (piece, level): (Piece, Option<f32>),
                        seen: f64,
                        whole: f64| match level {
        None => shades.slab(tint(piece, trigger_color)),
        Some(level) => {
            let at = rounded(seen * (1.0 - f64::from(level)) / whole, 3);
            let (light, shade) = (tone(trigger_color, 0.28), tone(accent, -0.3));
            shades.linear(&[
                (0.0, &light, None),
                (at, trigger_color, None),
                (at, accent, None),
                (1.0, &shade, None),
            ])
        }
    };
    match &kind.shoulders {
        Shoulders::Boxed(boxes) => {
            for (index, (x, y, width, height)) in boxes.iter().enumerate() {
                let fill = match index {
                    0 | 1 => trigger_fill(&mut shades, triggers[index], *height, height + 12.0),
                    2 => shades.slab(tint(Piece::LeftShoulder, "#c9ccd2")),
                    _ => shades.slab(tint(Piece::RightShoulder, "#c9ccd2")),
                };
                o += &format!(
                    r##"<rect x="{x}" y="{y}" width="{width}" height="{}" rx="5" fill="{fill}" stroke="#000000" stroke-opacity=".6" stroke-width="1.2"/>"##,
                    height + 12.0
                );
            }
        }
        Shoulders::Traced(sides) => {
            for (side, trigger) in sides.iter().zip(triggers) {
                let (x, top, y) = (side.x, side.top, side.top - 10.0);
                o += &format!(
                    r##"<path d="M{} {}V{}Q{} {y} {} {y}H{}Q{} {y} {} {}V{}Z" fill="{}" stroke="#000000" stroke-opacity=".6" stroke-width="1.2"/><path d="M{} {}H{}" stroke="#ffffff" stroke-opacity=".5" stroke-width="1.1" stroke-linecap="round"/>"##,
                    x - 15.0,
                    top + 18.0,
                    y + 7.0,
                    x - 15.0,
                    x - 8.0,
                    x + 8.0,
                    x + 15.0,
                    x + 15.0,
                    y + 7.0,
                    top + 18.0,
                    trigger_fill(&mut shades, trigger, 12.0, 30.0),
                    x - 8.0,
                    y + 1.5,
                    x + 8.0,
                );
            }
        }
    }
    let fill = kind.fill;
    let body = if fill == "#ffffff" {
        [
            "#ffffff".to_owned(),
            "#f2f3f5".to_owned(),
            "#c6c9d0".to_owned(),
        ]
    } else if !dark {
        [tone(fill, 0.1), tone(fill, -0.02), tone(fill, -0.2)]
    } else {
        [tone(fill, 0.16), fill.to_owned(), tone(fill, -0.38)]
    };
    let body = shades.linear(&[
        (0.0, &body[0], None),
        (0.5, &body[1], None),
        (1.0, &body[2], None),
    ]);
    if let (true, Shoulders::Traced(sides)) = (kind.bumpers, &kind.shoulders) {
        let (color, light) = if dark {
            ("#5a5d64", 0.35)
        } else {
            ("#d5d8dd", 0.8)
        };
        for (side, piece) in sides
            .iter()
            .zip([Piece::LeftShoulder, Piece::RightShoulder])
        {
            let color = tint(piece, color);
            let fill = shades.linear(&[
                (0.0, &tone(color, 0.35), None),
                (0.45, color, None),
                (1.0, &tone(color, -0.45), None),
            ]);
            o += &format!(
                r##"<path d="{}" fill="{fill}" stroke="#000000" stroke-opacity=".6" stroke-width="1.1" stroke-linejoin="round"/><path d="{}" fill="none" stroke="#ffffff" stroke-opacity="{light}" stroke-width="1" stroke-linecap="round"/>"##,
                side.bumper, side.light
            );
        }
    }
    o += &format!(r#"<path d="{d}" fill="{body}"/>"#);
    let extra = kind
        .extra_lit
        .iter()
        .enumerate()
        .filter(|(_, piece)| lit(**piece))
        .fold(0, |index, (bit, _)| index | 1 << bit);
    o += &kind.extra[extra].replace("ACCENT", accent);
    let sides = shades.sideways(&[
        (0.0, "#000000", Some(0.2)),
        (0.09, "#000000", Some(0.0)),
        (0.91, "#000000", Some(0.0)),
        (1.0, "#000000", Some(0.2)),
    ]);
    let sheen = shades.linear(&[(0.0, "#ffffff", Some(0.2)), (0.5, "#ffffff", Some(0.0))]);
    o += &format!(r#"<path d="{d}" fill="{sides}"/><path d="{d}" fill="{sheen}"/>"#);
    if let (true, Shoulders::Traced(sides)) = (kind.bumpers, &kind.shoulders) {
        let shadow = shades.linear(&[(0.0, "#000000", Some(0.2)), (1.0, "#000000", Some(0.0))]);
        for side in sides {
            o += &format!(r#"<path d="{}" fill="{shadow}"/>"#, side.shadow);
        }
    }
    o += &format!(
        r##"<path d="{d}" fill="none" stroke="#1d1d1f" stroke-opacity="{}" stroke-width="1.4" stroke-linejoin="round"/>"##,
        if dark { 1.0 } else { 0.8 }
    );
    let moves = [
        (Piece::LeftStick, look.left_stick),
        (Piece::RightStick, look.right_stick),
    ];
    for (stick, (piece, (along, down))) in kind.sticks.iter().zip(moves) {
        let Some(stick) = stick else { continue };
        let travel = stick.well - stick.cap;
        let (x, y) = (
            stick.x + f64::from(along) * travel,
            stick.y + f64::from(down) * travel,
        );
        let well = if kind.well.is_some() || !kind.dark_wells {
            shades.radial(
                &[
                    (0.0, "#7c8088", None),
                    (0.7, "#b4b8c0", None),
                    (1.0, "#f4f5f7", None),
                ],
                CENTRED,
            )
        } else {
            shades.radial(
                &[
                    (0.0, "#040405", None),
                    (0.72, "#151618", None),
                    (1.0, "#44474d", None),
                ],
                CENTRED,
            )
        };
        let on = lit(piece) || (along, down) != (0.0, 0.0);
        let cap = shades.ball(if on { accent } else { "#45484e" });
        let dimple = shades.radial(
            &[
                (0.0, "#000000", Some(0.38)),
                (0.8, "#000000", Some(0.1)),
                (1.0, "#ffffff", Some(0.16)),
            ],
            (0.5, 0.38, 0.62),
        );
        o += &format!(
            r##"<circle cx="{}" cy="{}" r="{}" fill="{well}" stroke="#000000" stroke-opacity=".45" stroke-width="1"/><circle cx="{x}" cy="{y}" r="{}" fill="{cap}" stroke="#000000" stroke-opacity=".7" stroke-width="1"/><circle cx="{x}" cy="{y}" r="{}" fill="{dimple}"/>"##,
            stick.x,
            stick.y,
            stick.well,
            stick.cap,
            rounded(stick.cap * 0.6, 1)
        );
    }
    if let Some(dpad) = kind.dpad {
        let (x, y, arm, width) = (dpad.x, dpad.y, dpad.arm, dpad.width);
        let half = width / 2.0;
        let dpad_fill = kind.dpad_fill.unwrap_or("#2c2d31");
        let line = format!(
            r#"stroke="{}" stroke-opacity=".55" stroke-width="1.1" stroke-linejoin="round""#,
            if dark && kind.dpad_fill.is_none() {
                PALE
            } else {
                "#000000"
            }
        );
        if let DpadStyle::Disc | DpadStyle::Facet = dpad.style {
            let base = match kind.dpad_base {
                Some(base) => {
                    let (shade, light) = (tone(base, -0.25), tone(base, 0.3));
                    shades.radial(
                        &[(0.0, &shade, None), (0.8, base, None), (1.0, &light, None)],
                        CENTRED,
                    )
                }
                None => "none".into(),
            };
            o += &format!(
                r#"<circle cx="{x}" cy="{y}" r="{}" fill="{base}" {edge} stroke-width="1.1"/>"#,
                arm + 3.0
            );
        }
        if let DpadStyle::Facet = dpad.style {
            let reach = arm * 0.7;
            o += &format!(
                r#"<path d="M{} {}L{} {}M{} {}L{} {}" {}/>"#,
                x - reach,
                y - reach,
                x + reach,
                y + reach,
                x + reach,
                y - reach,
                x - reach,
                y + reach,
                stroked(fg, 1.1, FAINT)
            );
        }
        if let DpadStyle::Keys = dpad.style {
            let shoulder = -arm + width * 0.72;
            for (piece, angle) in ARMS {
                o += &format!(
                    r#"<path d="M{} {}H{half}V{shoulder}L0 {}L{} {shoulder}Z" transform="translate({x} {y}) rotate({angle})" fill="{}" {line}/>"#,
                    -half,
                    -arm,
                    shoulder + half * 0.9,
                    -half,
                    shades.slab(tint(piece, dpad_fill))
                );
            }
        } else {
            let reach = arm - half;
            o += &format!(
                r#"<path d="M{} {}h{width}v{reach}h{reach}v{width}h{}v{reach}h{}v{}h{}v{}h{reach}Z" fill="{}" {line}/>"#,
                x - half,
                y - arm,
                -reach,
                -width,
                -reach,
                -reach,
                -width,
                shades.slab(dpad_fill)
            );
            o += &format!(
                r##"<path d="M{} {}h{}" stroke="#ffffff" stroke-opacity=".35" stroke-width="1" stroke-linecap="round"/><circle cx="{x}" cy="{y}" r="{}" fill="#000000" opacity=".18"/>"##,
                x - half + 1.5,
                y - arm + 1.4,
                width - 3.0,
                rounded(half * 0.55, 1)
            );
            for (_, angle) in ARMS.into_iter().filter(|(piece, _)| lit(*piece)) {
                o += &format!(
                    r#"<rect x="{}" y="{}" width="{}" height="{}" rx="1.5" transform="translate({x} {y}) rotate({angle})" fill="{accent}"/>"#,
                    -half + 1.0,
                    -arm + 1.0,
                    width - 2.0,
                    reach - 1.0
                );
            }
        }
    }
    let radius = kind.face_radius;
    for (index, (x, y)) in kind.face_buttons.into_iter().enumerate() {
        let on = lit(FACE_PIECES[index]);
        let color = kind
            .face_colors
            .map(|colors| colors[index])
            .or(kind.face_fill)
            .unwrap_or(if dark { "#2a2b2f" } else { "#f4f5f7" });
        let own = own_faces.filter(|_| on).map(|colors| colors[index]);
        if let Some(own) = own {
            o += &format!(
                r#"<circle cx="{x}" cy="{y}" r="{}" fill="{own}" opacity=".38"/>"#,
                rounded(radius + 3.2, 1)
            );
        }
        let fill = shades.ball(own.unwrap_or(if on { accent } else { color }));
        o += &format!(
            r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="{fill}" stroke="{}" stroke-opacity=".5" stroke-width="1"/><ellipse cx="{x}" cy="{}" rx="{}" ry="{}" fill="#ffffff" opacity="{}"/>"##,
            if dark && kind.face_colors.is_none() {
                PALE
            } else {
                "#000000"
            },
            rounded(y - radius * 0.46, 1),
            rounded(radius * 0.56, 1),
            rounded(radius * 0.27, 1),
            if kind.face_colors.is_some() || on {
                0.3
            } else {
                0.16
            }
        );
        if kind.face == Face::PlayStation {
            let ink = if on || dark || kind.face_fill.is_some() {
                "#ffffff"
            } else {
                INK
            };
            o += &format!(
                r#"<path d="{}" transform="translate({x} {y}) scale({:.2})" {}/>"#,
                PLAYSTATION_SHAPES[index],
                radius / 7.5,
                stroked(ink, 1.4, "")
            );
        }
    }
    let small = if dark { "#4a4d53" } else { "#eceef1" };
    for (index, (left, top, width, height, corner)) in kind.small.iter().enumerate() {
        let fill = shades.slab(tint(Piece::Small(index as u8), small));
        o += &format!(
            r#"<rect x="{left}" y="{top}" width="{width}" height="{height}" rx="{corner}" fill="{fill}" {edge} stroke-width="1"/>"#
        );
    }
    if let Some((x, y, r)) = kind.home {
        let fill = shades.ball(tint(Piece::Home, "#c4c8cf"));
        o += &format!(
            r##"<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}" stroke="#000000" stroke-opacity=".55" stroke-width="1"/>"##
        );
    }
    o += kind.over;
    shades.svg(
        &format!(
            r#"<g transform="translate({} {}) scale({})">{o}</g>"#,
            FIT.0, FIT.1, FIT.2
        ),
        300.0,
        200.0,
    )
}

pub fn pad_icon_svg(pad: Pad) -> String {
    let kind = kind(pad);
    let dark = kind.dark;
    let fg = if dark { PALE } else { INK };
    let (d, fill) = (kind.outline, kind.fill);
    let mut o = String::new();
    if let Shoulders::Boxed(boxes) = kind.shoulders {
        for (x, y, width, height) in boxes {
            o += &format!(
                r##"<rect x="{x}" y="{y}" width="{width}" height="{}" rx="5" fill="{fill}" stroke="#1d1d1f" stroke-width="7"/>"##,
                height + 12.0
            );
        }
    }
    o += &format!(
        r##"<path d="{d}" fill="{fill}"/>{}<path d="{d}" fill="none" stroke="#1d1d1f" stroke-width="7" stroke-linejoin="round"/>"##,
        kind.extra_icon
    );
    let dark_wells = kind.dark_wells;
    for stick in kind.sticks.iter().flatten() {
        o += &format!(
            r##"<circle cx="{}" cy="{}" r="{}" fill="{}" stroke="{}" stroke-width="4" stroke-opacity="{}"/><circle cx="{}" cy="{}" r="{}" fill="#3a3a3c"/>"##,
            stick.x,
            stick.y,
            stick.well,
            kind.well
                .unwrap_or(if dark_wells { "#000000" } else { "#d1d1d6" }),
            if dark_wells { PALE } else { INK },
            if dark_wells { 0.6 } else { 1.0 },
            stick.x,
            stick.y,
            stick.cap
        );
    }
    if let Some(dpad) = kind.dpad {
        let (x, y, arm, width) = (dpad.x, dpad.y, dpad.arm, dpad.width);
        let half = width / 2.0;
        let dpad_fill = if dark {
            fg
        } else {
            kind.dpad_fill.unwrap_or(fg)
        };
        if let DpadStyle::Disc | DpadStyle::Facet = dpad.style {
            o += &format!(
                r#"<circle cx="{x}" cy="{y}" r="{}" fill="{}" stroke="{fg}" stroke-width="4"/>"#,
                arm + 3.0,
                kind.dpad_base.unwrap_or("none")
            );
        }
        if let DpadStyle::Keys = dpad.style {
            let shoulder = -arm + width * 0.72;
            for (_, angle) in ARMS {
                o += &format!(
                    r#"<path d="M{} {}H{half}V{shoulder}L0 {}L{} {shoulder}Z" transform="translate({x} {y}) rotate({angle})" fill="{dpad_fill}" stroke="{fg}" stroke-width="1.6" stroke-linejoin="round"/>"#,
                    -half,
                    -arm,
                    shoulder + half * 0.9,
                    -half
                );
            }
        } else {
            let reach = arm - half;
            o += &format!(
                r#"<path d="M{} {}h{width}v{reach}h{reach}v{width}h{}v{reach}h{}v{}h{}v{}h{reach}Z" fill="{dpad_fill}" stroke="{fg}" stroke-width="2" stroke-linejoin="round"/>"#,
                x - half,
                y - arm,
                -reach,
                -width,
                -reach,
                -reach,
                -width
            );
        }
    }
    for (x, y) in kind.face_buttons {
        o += &format!(
            r#"<circle cx="{x}" cy="{y}" r="{}" fill="{fg}"/>"#,
            kind.face_radius * 0.82
        );
    }
    document(300.0, 200.0, &o)
}
