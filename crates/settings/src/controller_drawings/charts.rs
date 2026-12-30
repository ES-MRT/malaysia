use ctdesign::Rgba;

use super::{Shades, document};

pub(super) const GATE_WIDTH: f32 = 200.0;
pub(super) const GATE_HEIGHT: f32 = 150.0;
pub(super) const GATE: [(&str, f32, f32); 8] = [
    ("R", 22.0, 30.0),
    ("N", 100.0, 75.0),
    ("1", 60.0, 30.0),
    ("2", 60.0, 120.0),
    ("3", 100.0, 30.0),
    ("4", 100.0, 120.0),
    ("5", 140.0, 30.0),
    ("6", 140.0, 120.0),
];
pub(super) const SLOT_WIDTH: f32 = 64.0;
pub(super) const SLOT_HEIGHT: f32 = 150.0;
const STICK_GRAPH: f32 = 132.0;
const CURVE_CHART: f32 = 96.0;
const TRACK_SHADE: f32 = 25.0 / 255.0;

fn polyline(points: impl Iterator<Item = (f32, f32)>) -> String {
    let points: Vec<String> = points.map(|(x, y)| format!("{x:.1} {y:.1}")).collect();
    format!("M{}", points.join("L"))
}

pub(super) fn slot_step(count: usize) -> f32 {
    (SLOT_HEIGHT - 40.0) / (count.max(2) - 1) as f32
}

pub fn stick_graph_svg(x: f32, y: f32, dead: f32, trail: bool, accent: Rgba) -> String {
    let accent = accent.to_hex();
    let centre = STICK_GRAPH / 2.0;
    let radius = centre - 6.0;
    let mut o = format!(
        r##"<circle cx="{centre}" cy="{centre}" r="{radius}" fill="#ffffff" stroke="#000" stroke-opacity=".14"/><circle cx="{centre}" cy="{centre}" r="{}" fill="none" stroke="#000" stroke-opacity=".25" stroke-dasharray="3 3"/><path d="M{centre} {}V{}M{} {centre}H{}" stroke="#000" stroke-opacity=".1"/><circle cx="{centre}" cy="{centre}" r="{}" fill="{accent}" fill-opacity=".18" stroke="{accent}" stroke-width="1"/>"##,
        radius * 0.95,
        centre - radius,
        centre + radius,
        centre - radius,
        centre + radius,
        (radius * dead).max(2.0)
    );
    if trail {
        let path = polyline((0..13).map(|step| {
            let along = step as f32 / 12.0;
            (
                centre + radius * x * along * (1.0 - 0.25 * (along * 5.0).sin()),
                centre + radius * y * along * (1.0 + 0.3 * (along * 4.0).sin()),
            )
        }));
        o += &format!(
            r#"<path d="{path}" fill="none" stroke="{accent}" stroke-opacity=".45" stroke-width="1.5"/>"#
        );
    }
    o += &format!(
        r##"<circle cx="{:.1}" cy="{:.1}" r="6" fill="{accent}" stroke="#fff" stroke-width="1.5"/>"##,
        centre + radius * x,
        centre + radius * y
    );
    document(STICK_GRAPH, STICK_GRAPH, &o)
}

pub fn curve_chart_svg(power: f32, mark: Option<f32>, accent: Rgba) -> String {
    let accent = accent.to_hex();
    let side = CURVE_CHART - 12.0;
    let path = polyline((0..21).map(|step| {
        let along = step as f32 / 20.0;
        (6.0 + side * along, 6.0 + side * (1.0 - along.powf(power)))
    }));
    let mut o = format!(
        r##"<rect x="6" y="6" width="{side}" height="{side}" rx="4" fill="#ffffff" stroke="#000" stroke-opacity=".14"/><path d="M6 {}L{} 6" stroke="#000" stroke-opacity=".18" stroke-dasharray="3 3"/><path d="{path}" fill="none" stroke="{accent}" stroke-width="2" stroke-linecap="round"/>"##,
        6.0 + side,
        6.0 + side
    );
    if let Some(mark) = mark {
        o += &format!(
            r##"<circle cx="{:.1}" cy="{:.1}" r="4.5" fill="{accent}" stroke="#fff" stroke-width="1.5"/>"##,
            6.0 + side * mark,
            6.0 + side * (1.0 - mark.powf(power))
        );
    }
    document(CURVE_CHART, CURVE_CHART, &o)
}

pub fn traces_svg(
    series: &[&[f32]],
    samples: usize,
    width: f32,
    height: f32,
    colors: &[Rgba],
) -> String {
    let mut o = format!(
        r##"<rect x="0.5" y="0.5" width="{}" height="{}" rx="6" fill="#ffffff" stroke="#000" stroke-opacity=".12"/>"##,
        width - 1.0,
        height - 1.0
    );
    for share in [0.25, 0.5, 0.75] {
        o += &format!(
            r##"<path d="M1 {}H{}" stroke="#000" stroke-opacity=".08"/>"##,
            height * share,
            width - 1.0
        );
    }
    for (values, color) in series.iter().zip(colors) {
        let missing = samples - values.len();
        let path = polyline(values.iter().enumerate().map(|(index, value)| {
            (
                4.0 + (width - 8.0) * (missing + index) as f32 / (samples - 1) as f32,
                height - 5.0 - (height - 10.0) * value,
            )
        }));
        o += &format!(
            r#"<path d="{path}" fill="none" stroke="{}" stroke-width="1.8" stroke-linejoin="round" stroke-linecap="round"/>"#,
            color.to_hex()
        );
    }
    document(width, height, &o)
}

pub fn bar_svg(part: f32, width: f32, height: f32, marks: [Option<f32>; 2], color: Rgba) -> String {
    let corner = if width < 20.0 { width / 2.0 } else { 6.0 };
    let tenth = |value: f32| (value * 10.0).round() / 10.0;
    let mut o = format!(
        r##"<clipPath id="§"><rect x="4" width="{width}" height="{height}" rx="{corner}"/></clipPath><rect x="4" width="{width}" height="{height}" rx="{corner}" fill="#000000" fill-opacity="{TRACK_SHADE}"/><rect x="4" y="{}" width="{width}" height="{}" fill="{}" clip-path="url(#§)"/>"##,
        tenth(height * (1.0 - part)),
        tenth(height * part).max(1.0),
        color.to_hex()
    );
    for mark in marks.into_iter().flatten() {
        o += &format!(
            r##"<rect y="{}" width="{}" height="1.5" fill="#ff9500"/>"##,
            tenth(height * (1.0 - mark)),
            width + 8.0
        );
    }
    Shades::default().svg(&o, width + 8.0, height)
}

pub fn gate_svg(gear: &str, accent: Rgba) -> String {
    let (_, x, y) = GATE
        .into_iter()
        .find(|(name, ..)| *name == gear)
        .unwrap_or(GATE[1]);
    document(
        GATE_WIDTH,
        GATE_HEIGHT,
        &format!(
            r##"<rect x="0.5" y="0.5" width="199" height="149" rx="12" fill="#ffffff" stroke="#000" stroke-opacity=".12"/><path d="M22 75H140M22 75V30M60 30V120M100 30V120M140 30V120" fill="none" stroke="#c7c7cc" stroke-width="12" stroke-linecap="round"/><circle cx="{x}" cy="{y}" r="13" fill="{}" stroke="#fff" stroke-width="2"/>"##,
            accent.to_hex()
        ),
    )
}

pub fn slot_svg(count: usize, selected: usize, accent: Rgba) -> String {
    document(
        SLOT_WIDTH,
        SLOT_HEIGHT,
        &format!(
            r##"<rect x="0.5" y="0.5" width="63" height="149" rx="12" fill="#ffffff" stroke="#000" stroke-opacity=".12"/><path d="M20 20V130" stroke="#c7c7cc" stroke-width="12" stroke-linecap="round"/><circle cx="20" cy="{}" r="12" fill="{}" stroke="#fff" stroke-width="2"/>"##,
            20.0 + slot_step(count) * selected as f32,
            accent.to_hex()
        ),
    )
}

pub fn paddles_svg(accent: Rgba) -> String {
    document(
        100.0,
        150.0,
        &format!(
            r##"<circle cx="50" cy="75" r="30" fill="none" stroke="#2c2c2e" stroke-width="9"/><path d="M20 70H80V82H62L56 104H44L38 82H20Z" fill="#3a3a3c"/><rect x="4" y="50" width="12" height="50" rx="5" fill="{}"/><rect x="84" y="50" width="12" height="50" rx="5" fill="#8e8e93"/><path d="M6 111H14M86 111H94M90 107V115" stroke="#000" stroke-opacity=".6" stroke-width="2" stroke-linecap="round"/>"##,
            accent.to_hex()
        ),
    )
}
