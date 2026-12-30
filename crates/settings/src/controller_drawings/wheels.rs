use super::{CENTRED, Light, Shades, document, rounded, tone};

const LINE: &str =
    r##"stroke="#000000" stroke-opacity=".6" stroke-width="1" stroke-linejoin="round""##;
const RACING_YELLOW: &str = "#ffcc00";
const BASE: &str = r##"<path d="M60 96H140Q150 96 150 106V176H50V106Q50 96 60 96Z" fill="#48484a"/><rect x="38" y="176" width="124" height="12" rx="4" fill="#2c2c2e"/><rect x="84" y="188" width="32" height="10" rx="3" fill="#636366"/>"##;
const WHEEL_ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="300" height="200" viewBox="0 0 300 200"><circle cx="104" cy="100" r="72" fill="none" stroke="#2c2c2e" stroke-width="22"/><path d="M36 92H172V112H128L114 166H94L80 112H36Z" fill="#3a3a3c"/><rect x="214" y="70" width="28" height="100" rx="8" fill="#3a3a3c"/><rect x="254" y="50" width="28" height="120" rx="8" fill="#3a3a3c"/></svg>"##;

fn accent(light: Light) -> String {
    match light {
        Light::Accent(color) => color.to_hex(),
        Light::Multicolor => RACING_YELLOW.to_owned(),
    }
}

fn arc(from: f64, to: f64, radius: f64) -> String {
    let point = |angle: f64| {
        let angle = angle.to_radians();
        (100.0 + radius * angle.sin(), 100.0 - radius * angle.cos())
    };
    let ((x0, y0), (x1, y1)) = (point(from), point(to));
    let large = u8::from((to - from).rem_euclid(360.0) > 180.0);
    format!("M{x0:.1} {y0:.1}A{radius} {radius} 0 {large} 1 {x1:.1} {y1:.1}")
}

fn highlight(d: &str, opacity: f64) -> String {
    format!(
        r##"<path d="{d}" fill="none" stroke="#ffffff" stroke-opacity="{opacity}" stroke-width="1.1" stroke-linecap="round"/>"##
    )
}

fn plate(d: &str, fill: &str) -> String {
    format!(r#"<path d="{d}" fill="{fill}" {LINE}/>"#)
}

fn slot(x: f64, y: f64, width: f64, height: f64) -> String {
    format!(
        r##"<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="{}" fill="#1a1b1e"/>"##,
        width.min(height) / 2.0
    ) + &highlight(
        &format!("M{} {}H{}", x + 2.0, y + height + 0.9, x + width - 2.0),
        0.5,
    )
}

fn tube(shades: &mut Shades, inner: f64, dark: &str, light: &str) -> String {
    let middle = (inner + 1.0) / 2.0;
    let lighter = tone(light, 0.14);
    shades.radial(
        &[
            (rounded(inner, 3), dark, None),
            (rounded(middle - 0.03, 3), light, None),
            (rounded(middle + 0.035, 3), &lighter, None),
            (1.0, dark, None),
        ],
        CENTRED,
    )
}

fn ring(shades: &mut Shades, outer: f64, inner: f64, dark: &str, light: &str) -> String {
    format!(
        r#"<path fill-rule="evenodd" d="M{} 100a{outer} {outer} 0 1 0 {} 0a{outer} {outer} 0 1 0 {} 0ZM{} 100a{inner} {inner} 0 1 0 {} 0a{inner} {inner} 0 1 0 {} 0Z" fill="{}" {LINE}/>"#,
        100.0 - outer,
        2.0 * outer,
        -2.0 * outer,
        100.0 - inner,
        2.0 * inner,
        -2.0 * inner,
        tube(shades, inner / outer, dark, light)
    )
}

fn button(shades: &mut Shades, x: f64, y: f64, radius: f64, color: &str) -> String {
    format!(
        r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="{}" stroke="#000000" stroke-opacity=".55" stroke-width=".8"/><ellipse cx="{x}" cy="{}" rx="{}" ry="{}" fill="#ffffff" opacity=".3"/>"##,
        shades.ball(color),
        rounded(y - radius * 0.45, 1),
        rounded(radius * 0.55, 1),
        rounded(radius * 0.27, 1)
    )
}

fn hub(shades: &mut Shades, x: f64, y: f64, radius: f64, color: &str) -> String {
    format!(
        r##"<circle cx="{x}" cy="{y}" r="{radius}" fill="{}" {LINE}/><circle cx="{x}" cy="{y}" r="{}" fill="none" stroke="#ffffff" stroke-opacity=".16" stroke-width="1.6"/>"##,
        shades.ball(color),
        rounded(radius * 0.58, 1)
    )
}

fn mark(shades: &mut Shades, accent: &str, (x, y, width, height): (f64, f64, f64, f64)) -> String {
    format!(
        r##"<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="2" fill="{}" stroke="#000000" stroke-opacity=".35" stroke-width=".6"/>"##,
        shades.slab(accent)
    )
}

fn shadow(shades: &mut Shades, cy: f64, rx: f64) -> String {
    let fill = shades.radial(
        &[
            (0.0, "#000000", Some(0.34)),
            (0.6, "#000000", Some(0.14)),
            (1.0, "#000000", Some(0.0)),
        ],
        CENTRED,
    );
    format!(r#"<circle r="1" transform="matrix({rx} 0 0 5 100 {cy})" fill="{fill}"/>"#)
}

pub fn wheel_svg(angle: f32, style: u8, light: Light) -> String {
    let accent = accent(light);
    let mut shades = Shades::default();
    let metal = shades.linear(&[
        (0.0, "#f1f2f4", None),
        (0.5, "#b9bdc4", None),
        (1.0, "#80848c", None),
    ]);
    let dark = shades.linear(&[
        (0.0, "#5a5d64", None),
        (0.5, "#34363b", None),
        (1.0, "#1a1b1e", None),
    ]);
    let shades = &mut shades;
    let mut o = String::new();
    match style {
        1 => {
            o += &plate("M24 92H176V112H128L112 176H88L72 112H24Z", &dark);
            o += &highlight("M30 93.3H170", 0.3);
            o += &ring(shades, 88.5, 71.5, "#0f1012", "#4a4d53");
            o += &hub(shades, 100.0, 104.0, 24.0, "#2a2c30");
            for x in [46.0, 60.0, 140.0, 154.0] {
                o += &button(shades, x, 102.0, 5.0, "#9a9ea6");
            }
            o += &mark(shades, &accent, (96.0, 11.5, 8.0, 17.0));
        }
        2 | 6 => {
            for x in [36, 130] {
                o += &format!(
                    r#"<rect x="{x}" y="72" width="34" height="13" rx="4" fill="{metal}" {LINE}/>"#
                );
            }
            o += &plate("M24 90H176V112H134L114 174H86L66 112H24Z", &metal);
            o += &highlight("M30 91.3H170", 0.8);
            o += &slot(34.0, 97.0, 22.0, 7.0);
            o += &slot(144.0, 97.0, 22.0, 7.0);
            o += &slot(96.5, 134.0, 7.0, 26.0);
            o += &ring(shades, 87.5, 72.5, "#0f1012", "#4a4d53");
            for from in [52.0, 262.0] {
                o += &format!(
                    r##"<path d="{}" fill="none" stroke="#0c0c0d" stroke-width="21" stroke-linecap="round"/><path d="{}" fill="none" stroke="#ffffff" stroke-opacity=".13" stroke-width="5" stroke-linecap="round"/>"##,
                    arc(from, from + 46.0, 80.0),
                    arc(from + 2.0, from + 44.0, 82.0)
                );
            }
            o += &hub(shades, 100.0, 102.0, 25.0, "#34363b");
            o += &mark(shades, &accent, (96.0, 12.0, 8.0, 16.0));
        }
        3 => {
            let grip = shades.sideways(&[
                (0.0, "#0e0f10", None),
                (0.45, "#4a4d53", None),
                (1.0, "#111214", None),
            ]);
            for x in [10, 156] {
                o += &format!(
                    r#"<rect x="{x}" y="42" width="34" height="116" rx="16" fill="{grip}" {LINE}/>"#
                );
            }
            o += &plate(
                "M36 62Q36 52 46 52H154Q164 52 164 62V118Q164 128 154 130L126 148H74L46 130Q36 128 36 118Z",
                &dark,
            );
            o += &highlight("M48 53.3H152", 0.4);
            o += &mark(shades, &accent, (92.0, 52.6, 16.0, 5.4));
            let glare = shades.linear(&[(0.0, "#ffffff", Some(0.26)), (1.0, "#ffffff", Some(0.0))]);
            o += &format!(
                r##"<rect x="72" y="70" width="56" height="30" rx="5" fill="#0b0c0e" stroke="#ffffff" stroke-opacity=".3" stroke-width="1.2"/><path d="M80 92V84M88 92V80M96 92V86M104 92V78M112 92V82M120 92V88" fill="none" stroke="#4f8cff" stroke-width="3" stroke-linecap="round"/><rect x="73" y="71" width="54" height="14" rx="4" fill="{glare}"/>"##
            );
            for (index, color) in ["#34c759", "#ffcc00", "#ff3b30"]
                .into_iter()
                .flat_map(|color| [color; 3])
                .enumerate()
            {
                let x = 76 + index * 6;
                o += &format!(
                    r#"<circle cx="{x}" cy="63.5" r="3.4" fill="{color}" opacity=".25"/><circle cx="{x}" cy="63.5" r="1.9" fill="{color}"/>"#
                );
            }
            for (x, y, color) in [
                (55.0, 74.0, "#ff3b30"),
                (55.0, 94.0, "#ffcc00"),
                (145.0, 74.0, "#34c759"),
                (145.0, 94.0, "#2f7df6"),
                (55.0, 114.0, "#c4c8cf"),
                (145.0, 114.0, "#c4c8cf"),
            ] {
                o += &button(shades, x, y, 6.0, color);
            }
            for (x, y) in [(80, 120), (100, 126), (120, 120)] {
                o += &format!(
                    r##"<circle cx="{x}" cy="{y}" r="8.5" fill="{}" {LINE}/><path d="M{x} {}V{}" stroke="#1d1d1f" stroke-width="2" stroke-linecap="round"/>"##,
                    shades.ball("#b4b8c0"),
                    y - 1,
                    y - 7
                );
            }
        }
        4 => {
            o += &plate(
                "M22 88H178V108L132 118V126L122 160H110L112 126H88L90 160H78L68 126V118L22 108Z",
                &dark,
            );
            o += &highlight("M28 89.3H172", 0.3);
            o += &format!(
                r#"<path fill-rule="evenodd" d="M46.5 170.5A88.5 88.5 0 1 1 153.5 170.5ZM52.6 153.5A71.5 71.5 0 1 1 147.4 153.5Z" fill="{}" {LINE}/>"#,
                tube(shades, 71.5 / 88.5, "#0f1012", "#4a4d53")
            );
            o += &format!(
                r#"<rect x="72" y="82" width="56" height="44" rx="12" fill="{}" {LINE}/>"#,
                shades.slab("#2a2c30")
            );
            o += &highlight("M80 83.3H120", 0.3);
            o += r##"<circle cx="100" cy="104" r="11" fill="none" stroke="#ffffff" stroke-opacity=".2" stroke-width="2"/>"##;
            for (x, color) in [
                (38.0, "#ff3b30"),
                (51.0, "#c4c8cf"),
                (149.0, "#c4c8cf"),
                (162.0, "#34c759"),
            ] {
                o += &button(shades, x, 98.0, 4.5, color);
            }
            o += &mark(shades, &accent, (95.0, 11.5, 10.0, 17.0));
        }
        _ => {
            o += &plate("M22 93H178V107H122L108 178H92L78 107H22Z", &metal);
            o += &highlight("M28 94.3H172", 0.8);
            for x in [30.0, 50.0, 134.0, 154.0] {
                o += &slot(x, 97.0, 16.0, 6.0);
            }
            o += &slot(97.0, 130.0, 6.0, 14.0);
            o += &slot(97.0, 150.0, 6.0, 14.0);
            o += &ring(shades, 87.5, 76.5, "#4a2a0e", "#b9824a");
            for angle in (30..360).step_by(30) {
                let angle = f64::from(angle).to_radians();
                o += &format!(
                    r##"<circle cx="{:.1}" cy="{:.1}" r="1.5" fill="#ecd3ae" stroke="#4a2a0e" stroke-width=".5"/>"##,
                    100.0 + 82.0 * angle.sin(),
                    100.0 - 82.0 * angle.cos()
                );
            }
            o += &hub(shades, 100.0, 100.0, 19.0, "#d3d6dc");
            o += &format!(
                r#"<circle cx="100" cy="100" r="8" fill="{}" {LINE}/>"#,
                shades.ball("#3a3c41")
            );
            o += &mark(shades, &accent, (96.5, 13.0, 7.0, 10.0));
        }
    }
    let mut wheel = format!(r#"<g transform="rotate({angle} 100 100)">{o}</g>"#);
    if !matches!(style, 3 | 4) {
        wheel += &highlight(&arc(318.0, 42.0, 85.0), 0.3);
    }
    let drawing = if style == 6 {
        format!(
            r##"{}<path d="M60 96H140Q150 96 150 106V176H50V106Q50 96 60 96Z" fill="{dark}" {LINE}/><rect x="38" y="176" width="124" height="12" rx="4" fill="{}" {LINE}/>{}<rect x="84" y="188" width="32" height="9" rx="3" fill="{}" {LINE}/><circle cx="141" cy="169" r="3.2" fill="#6fe05a" opacity=".25"/><circle cx="141" cy="169" r="1.7" fill="#7fe36a"/><g transform="translate(100 88) scale(.84) translate(-100 -100)">{wheel}</g>"##,
            shadow(shades, 197.0, 74.0),
            shades.slab("#2a2c30"),
            highlight("M42 177.3H158", 0.3),
            shades.slab("#6c6f76")
        )
    } else {
        shadow(shades, 194.5, 62.0) + &wheel
    };
    std::mem::take(shades).svg(&drawing, 200.0, 200.0)
}

pub fn flat_wheel_svg(angle: f32, style: u8, light: Light) -> String {
    let accent = accent(light);
    let grand_touring = format!(
        r##"<circle cx="100" cy="100" r="80" fill="none" stroke="#2c2c2e" stroke-width="22"/><path d="M24 90H176V112H134L114 174H86L66 112H24Z" fill="#8e8e93"/><circle cx="100" cy="102" r="25" fill="#1d1d1f"/><rect x="96" y="12" width="8" height="16" rx="2" fill="{accent}"/>"##
    );
    let wheel = match style {
        1 => format!(
            r##"<circle cx="100" cy="100" r="80" fill="none" stroke="#2c2c2e" stroke-width="22"/><path d="M24 92H176V112H128L112 176H88L72 112H24Z" fill="#3a3a3c"/><circle cx="100" cy="104" r="24" fill="#1d1d1f"/><rect x="96" y="11.5" width="8" height="17" rx="2" fill="{accent}"/>"##
        ),
        3 => format!(
            r##"<rect x="10" y="42" width="34" height="116" rx="16" fill="#1d1d1f"/><rect x="156" y="42" width="34" height="116" rx="16" fill="#1d1d1f"/><path d="M36 62Q36 52 46 52H154Q164 52 164 62V118Q164 128 154 130L126 148H74L46 130Q36 128 36 118Z" fill="#3a3a3c"/><rect x="92" y="52" width="16" height="6" rx="2" fill="{accent}"/><rect x="72" y="70" width="56" height="30" rx="5" fill="#111113" stroke="#8e8e93" stroke-width="1.5"/>"##
        ),
        4 => format!(
            r##"<path d="M48 162A80 80 0 1 1 152 162Z" fill="none" stroke="#2c2c2e" stroke-width="22" stroke-linejoin="round"/><path d="M22 88H178V108L132 118V126L122 160H110L112 126H88L90 160H78L68 126V118L22 108Z" fill="#3a3a3c"/><rect x="72" y="82" width="56" height="44" rx="12" fill="#1d1d1f"/><rect x="95" y="11.5" width="10" height="17" rx="2" fill="{accent}"/>"##
        ),
        5 => format!(
            r##"<circle cx="100" cy="100" r="82" fill="none" stroke="#8a5a2b" stroke-width="20"/><path d="M22 93H178V107H122L108 178H92L78 107H22Z" fill="#c7c7cc" stroke="#8e8e93"/><circle cx="100" cy="100" r="19" fill="#e5e5ea" stroke="#8e8e93" stroke-width="2"/><circle cx="100" cy="100" r="8" fill="#48484a"/><rect x="96.5" y="13" width="7" height="10" rx="2" fill="{accent}"/>"##
        ),
        _ => grand_touring,
    };
    let wheel = format!(r#"<g transform="rotate({angle} 100 100)">{wheel}</g>"#);
    let drawing = if style == 6 {
        format!(
            r#"{BASE}<g transform="translate(100 88) scale(.84) translate(-100 -100)">{wheel}</g>"#
        )
    } else {
        wheel
    };
    document(200.0, 200.0, &drawing)
}

pub fn wheel_icon_svg() -> &'static str {
    WHEEL_ICON
}
