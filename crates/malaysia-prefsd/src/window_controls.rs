use ctappearance::traffic::{ButtonVisual, Glyph, TrafficInput, inset, rounded, visual};
use ctdesign::{
    ButtonKind, Rgba, Segment, TITLEBAR, TITLEBAR_CLIENT_HEIGHT, TRAFFIC_GLYPHS,
    TRAFFIC_RING_WIDTH, TrafficHalo, TrafficLooks,
};

use crate::portal::css_color;

const ADWAITA_HEADERBAR_START: u32 = 6;
const ADWAITA_BACKDROP_BARS: &str =
    "headerbar:backdrop > windowhandle, toolbarview > .top-bar:backdrop > windowhandle";
const BACKDROP_DIMMED: [&str; 5] = [
    "toolbarview > .top-bar:backdrop > windowhandle > box > :not(headerbar)",
    "headerbar:backdrop > windowhandle > box > :not(box):not(widget)",
    "headerbar:backdrop > windowhandle > box > box > :not(windowcontrols)",
    "headerbar:backdrop > windowhandle > box > widget > :not(box)",
    "headerbar:backdrop > windowhandle > box > widget > box > :not(windowcontrols)",
];

fn lights(
    looks: &TrafficLooks,
    focused: bool,
    group_hovered: bool,
    pressed: Option<ButtonKind>,
) -> [ButtonVisual; 3] {
    visual(
        looks,
        TrafficInput {
            focused,
            group_hovered,
            pressed,
            zoom_supported: true,
            fullscreen: false,
        },
    )
}

fn gtk_name(kind: ButtonKind) -> &'static str {
    match kind {
        ButtonKind::Close => "close",
        ButtonKind::Minimize => "minimize",
        ButtonKind::Maximize => "maximize",
    }
}

fn glyph_svg(index: usize, color: Rgba) -> String {
    let ink = css_color(color);
    let stroke = TRAFFIC_GLYPHS.stroke;
    let lines = |segments: &[Segment], cap: &str| -> String {
        segments
            .iter()
            .map(|Segment { a, b }| {
                format!(
                    "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{ink}' stroke-width='{stroke}' stroke-linecap='{cap}'/>",
                    a.0, a.1, b.0, b.1
                )
            })
            .collect()
    };
    let body = match Glyph::of(index, false, false) {
        Glyph::Close => lines(TRAFFIC_GLYPHS.close, "round"),
        Glyph::Minimize => lines(TRAFFIC_GLYPHS.minimize, "butt"),
        _ => TRAFFIC_GLYPHS
            .zoom
            .iter()
            .map(|triangle| {
                let [first, second, third] = rounded(triangle);
                let corners: String = [second, third, first]
                    .iter()
                    .map(|corner| {
                        format!(
                            " L{} {} Q{} {} {} {}",
                            corner.enter.0,
                            corner.enter.1,
                            corner.vertex.0,
                            corner.vertex.1,
                            corner.exit.0,
                            corner.exit.1
                        )
                    })
                    .collect();
                format!(
                    "<path fill='{ink}' d='M{} {}{corners} Z'/>",
                    first.exit.0, first.exit.1
                )
            })
            .collect(),
    };
    let diameter = TITLEBAR.buttons.diameter;
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {diameter} {diameter}'>{body}</svg>"
    )
}

fn data_url(svg: &str) -> String {
    let encoded: String = svg
        .bytes()
        .map(|byte| match byte.is_ascii_alphanumeric() {
            true => char::from(byte).to_string(),
            false => format!("%{byte:02X}"),
        })
        .collect();
    format!("url(\"data:image/svg+xml,{encoded}\")")
}

fn gradient(colors: &[Rgba]) -> String {
    let last = (colors.len() - 1) as f32;
    let stops: Vec<String> = colors
        .iter()
        .enumerate()
        .map(|(index, color)| format!("{} {:.2}%", css_color(*color), index as f32 / last * 100.0))
        .collect();
    format!("linear-gradient(to bottom, {})", stops.join(", "))
}

fn images(index: usize, visual: &ButtonVisual, fill: &[Rgba]) -> String {
    match visual.glyph {
        Some(color) => format!("{}, {}", data_url(&glyph_svg(index, color)), gradient(fill)),
        None => gradient(fill),
    }
}

fn pressed_fill(visual: &ButtonVisual, backdrop: Rgba) -> [Rgba; 4] {
    visual.fill.map(|color| {
        let dodge = |channel: f32, ground: f32| {
            ((channel * color.a + ground * (1.0 - color.a)) / (1.0 - visual.dodge)).min(1.0)
        };
        Rgba {
            r: dodge(color.r, backdrop.r),
            g: dodge(color.g, backdrop.g),
            b: dodge(color.b, backdrop.b),
            a: 1.0,
        }
    })
}

fn shadow(ring: &[Rgba; 3], halo: TrafficHalo) -> String {
    let width = TRAFFIC_RING_WIDTH;
    format!(
        "inset 0 {width}px 0 0 {}, inset 0 -{width}px 0 0 {}, inset 0 0 0 {width}px {}, 0 {}px {}px {}",
        css_color(ring[0]),
        css_color(ring[2]),
        css_color(ring[1]),
        halo.dy,
        halo.blur * 2.0,
        css_color(halo.color)
    )
}

pub fn css(scheme: &str, looks: &TrafficLooks) -> String {
    let buttons = &TITLEBAR.buttons;
    let diameter = buttons.diameter;
    let edge = (inset(TITLEBAR_CLIENT_HEIGHT) as u32).saturating_sub(ADWAITA_HEADERBAR_START);
    let focused = lights(looks, true, false, None);
    let hovered = lights(looks, true, true, None);
    let mut out = format!("@media (prefers-color-scheme: {scheme}) {{\n");
    let mut rule = |selector: &str, body: String| {
        out.push_str(&format!("  {selector} {{ {body} }}\n"));
    };
    rule(
        "windowcontrols",
        format!("border-spacing: {}px;", buttons.spacing),
    );
    rule(
        "windowcontrols.start:dir(ltr)",
        format!("margin-left: {edge}px;"),
    );
    rule(
        "windowcontrols.end:dir(ltr)",
        format!("margin-right: {edge}px;"),
    );
    rule(ADWAITA_BACKDROP_BARS, "filter: none;".into());
    rule(&BACKDROP_DIMMED.join(", "), "filter: opacity(0.5);".into());
    for (index, button) in buttons.order.iter().enumerate() {
        let name = gtk_name(button.kind);
        let pressed = lights(looks, true, true, Some(button.kind))[index];
        let button = format!("windowcontrols > button.{name}");
        rule(
            &button,
            "min-width: 0; min-height: 0; padding: 0; margin: 0; border: none; box-shadow: none; background: none;".into(),
        );
        rule(
            &format!("{button} > image"),
            format!(
                "min-width: 0; min-height: 0; padding: 0; -gtk-icon-size: {diameter}px; color: transparent; border: none; border-radius: {}px; box-shadow: {}; background-image: {}; background-color: {};",
                diameter as f32 / 2.0,
                shadow(&focused[index].ring, looks.halo),
                gradient(&focused[index].fill),
                css_color(looks.backdrop)
            ),
        );
        rule(
            &format!("windowcontrols:hover > button.{name}:not(:disabled) > image"),
            format!(
                "background-image: {}; background-position: center; background-repeat: no-repeat; background-size: {diameter}px {diameter}px; box-shadow: {};",
                images(index, &hovered[index], &hovered[index].fill),
                shadow(&hovered[index].ring, looks.halo)
            ),
        );
        rule(
            &format!("{button}:active:not(:disabled) > image"),
            format!(
                "background-image: {};",
                images(index, &pressed, &pressed_fill(&pressed, looks.backdrop))
            ),
        );
    }
    rule("windowcontrols > button:disabled", "filter: none;".into());
    rule(
        "windowcontrols > button:backdrop > image, windowcontrols > button:disabled > image",
        format!(
            "background-image: {}; box-shadow: {};",
            gradient(&looks.inactive.fill),
            shadow(&looks.inactive.ring, looks.halo)
        ),
    );
    out.push_str("}\n");
    out
}

#[cfg(test)]
mod tests {
    use ctappearance::{AppearanceConfig, resolve};

    use super::*;

    #[test]
    fn each_light_is_drawn_on_its_own_button_and_shows_its_glyph_only_on_hover() {
        let looks = resolve(&AppearanceConfig::default(), None, false).traffic_lights;
        let css = css("light", &looks);
        for name in ["close", "minimize", "maximize"] {
            let hover = format!(
                "windowcontrols:hover > button.{name}:not(:disabled) > image {{ background-image: url(\"data:image/svg+xml,"
            );
            assert!(css.contains(&format!("windowcontrols > button.{name} > image {{")));
            assert!(css.contains(&hover), "{name}");
        }
        assert_eq!(css.matches("data:image/svg+xml").count(), 6);
    }
}
