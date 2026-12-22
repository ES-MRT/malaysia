use ctappearance::traffic::{ButtonVisual, Glyph, TrafficInput, inset, rounded, visual};
use ctdesign::{
    ButtonKind, Rgba, Segment, TITLEBAR, TITLEBAR_CLIENT_HEIGHT, TRAFFIC_GLYPHS,
    TRAFFIC_RING_WIDTH, TrafficHalo, TrafficLooks,
};

use crate::portal::css_color;

const ADWAITA_HEADERBAR_START: u32 = 6;
const GTK3_HEADER_SPACING: u32 = 6;
const GTK3_TITLEBUTTON_ICON: u32 = 16;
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

fn embedded_glyph(index: usize, color: Rgba) -> String {
    data_url(&glyph_svg(index, color))
}

fn glyph_file(index: usize, _: Rgba) -> String {
    format!("url(\"{}\")", glyph_file_name(index))
}

pub fn glyph_file_name(index: usize) -> String {
    format!("glyph-{index}.svg")
}

pub fn gtk3_glyphs(looks: &TrafficLooks) -> [String; 3] {
    let glyphs = [looks.close, looks.minimize, looks.zoom].map(|look| look.glyph);
    std::array::from_fn(|index| glyph_svg(index, glyphs[index]))
}

fn images(
    glyph: fn(usize, Rgba) -> String,
    index: usize,
    visual: &ButtonVisual,
    fill: &[Rgba],
) -> String {
    match visual.glyph {
        Some(color) => format!("{}, {}", glyph(index, color), gradient(fill)),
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

struct Selectors {
    names: fn(ButtonKind) -> &'static [&'static str],
    glyph: fn(usize, Rgba) -> String,
    light: &'static str,
    hovered: &'static str,
    pressed: &'static str,
    inactive: &'static str,
    disc: &'static str,
}

const GTK4: Selectors = Selectors {
    names: gtk_names,
    glyph: embedded_glyph,
    light: "windowcontrols > button.{} > image",
    hovered: "windowcontrols:hover > button.{}:not(:disabled) > image",
    pressed: "windowcontrols > button.{}:active:not(:disabled) > image",
    inactive: "windowcontrols > button:backdrop > image, windowcontrols > button:disabled > image",
    disc: "-gtk-icon-size: {d}px; padding: 0; color: transparent; border: none;",
};

const GTK3: Selectors = Selectors {
    names: gtk_names,
    glyph: glyph_file,
    light: "headerbar button.titlebutton.{}",
    hovered: "headerbar button.titlebutton.{}:hover:not(:disabled)",
    pressed: "headerbar button.titlebutton.{}:active:not(:disabled)",
    inactive: "headerbar button.titlebutton:backdrop, headerbar button.titlebutton:disabled",
    disc: "padding: 0; margin: 0; border: none;",
};

const FIREFOX: Selectors = Selectors {
    names: firefox_names,
    glyph: embedded_glyph,
    light: ".{} > .toolbarbutton-icon",
    hovered: ".titlebar-buttonbox:hover .{}:not([disabled]) > .toolbarbutton-icon",
    pressed: ".titlebar-buttonbox .{}:hover:active:not([disabled]) > .toolbarbutton-icon",
    inactive: ".titlebar-button:-moz-window-inactive > .toolbarbutton-icon",
    disc: "transition: none;",
};

fn gtk_names(kind: ButtonKind) -> &'static [&'static str] {
    match kind {
        ButtonKind::Close => &["close"],
        ButtonKind::Minimize => &["minimize"],
        ButtonKind::Maximize => &["maximize"],
    }
}

fn firefox_names(kind: ButtonKind) -> &'static [&'static str] {
    match kind {
        ButtonKind::Close => &["titlebar-close"],
        ButtonKind::Minimize => &["titlebar-min"],
        ButtonKind::Maximize => &["titlebar-max", "titlebar-restore"],
    }
}

fn push_lights(rule: &mut dyn FnMut(&str, String), looks: &TrafficLooks, selectors: &Selectors) {
    let diameter = TITLEBAR.buttons.diameter;
    let focused = lights(looks, true, false, None);
    let hovered = lights(looks, true, true, None);
    for (index, button) in TITLEBAR.buttons.order.iter().enumerate() {
        let selector = |template: &str| {
            (selectors.names)(button.kind)
                .iter()
                .map(|name| template.replace("{}", name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let pressed = lights(looks, true, true, Some(button.kind))[index];
        rule(
            &selector(selectors.light),
            format!(
                "{} min-width: {diameter}px; min-height: {diameter}px; border-radius: {}px; box-shadow: {}; background-image: {}; background-color: {}; background-position: center; background-repeat: no-repeat; background-size: {diameter}px {diameter}px;",
                selectors.disc.replace("{d}", &diameter.to_string()),
                diameter as f32 / 2.0,
                shadow(&focused[index].ring, looks.halo),
                gradient(&focused[index].fill),
                css_color(looks.backdrop)
            ),
        );
        rule(
            &selector(selectors.hovered),
            format!(
                "background-image: {}; box-shadow: {};",
                images(
                    selectors.glyph,
                    index,
                    &hovered[index],
                    &hovered[index].fill
                ),
                shadow(&hovered[index].ring, looks.halo)
            ),
        );
        rule(
            &selector(selectors.pressed),
            format!(
                "background-image: {};",
                images(
                    selectors.glyph,
                    index,
                    &pressed,
                    &pressed_fill(&pressed, looks.backdrop)
                )
            ),
        );
    }
    rule(
        selectors.inactive,
        format!(
            "background-image: {}; box-shadow: {};",
            gradient(&looks.inactive.fill),
            shadow(&looks.inactive.ring, looks.halo)
        ),
    );
}

fn edge() -> u32 {
    (inset(TITLEBAR_CLIENT_HEIGHT) as u32).saturating_sub(ADWAITA_HEADERBAR_START)
}

fn in_scheme(scheme: &str, rules: String) -> String {
    format!("@media (prefers-color-scheme: {scheme}) {{\n{rules}}}\n")
}

fn rules(push: impl FnOnce(&mut dyn FnMut(&str, String))) -> String {
    let mut out = String::new();
    push(&mut |selector, body| out.push_str(&format!("  {selector} {{ {body} }}\n")));
    out
}

pub fn gtk4_css(scheme: &str, looks: &TrafficLooks) -> String {
    let edge = edge();
    in_scheme(
        scheme,
        rules(|rule| {
            rule(
                "windowcontrols",
                format!("border-spacing: {}px;", TITLEBAR.buttons.spacing),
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
            rule(
                "windowcontrols > button",
                "min-width: 0; min-height: 0; padding: 0; margin: 0; border: none; box-shadow: none; background: none;".into(),
            );
            rule("windowcontrols > button:disabled", "filter: none;".into());
            push_lights(rule, looks, &GTK4);
        }),
    )
}

pub fn gtk3_css(looks: &TrafficLooks) -> String {
    let edge = edge();
    let spacing = TITLEBAR.buttons.spacing.saturating_sub(GTK3_HEADER_SPACING);
    rules(|rule| {
        rule(
            "headerbar button.titlebutton > image",
            format!(
                "opacity: 0; margin: {}px;",
                (f64::from(TITLEBAR.buttons.diameter) - f64::from(GTK3_TITLEBUTTON_ICON)) / 2.0
            ),
        );
        rule(
            "headerbar box.left > button.titlebutton:first-child",
            format!("margin-left: {edge}px;"),
        );
        rule(
            "headerbar box.right > button.titlebutton:last-child",
            format!("margin-right: {edge}px;"),
        );
        rule(
            "headerbar button.titlebutton + button.titlebutton",
            format!("margin-left: {spacing}px;"),
        );
        push_lights(rule, looks, &GTK3);
    })
}

pub fn firefox_css(light: &TrafficLooks, dark: &TrafficLooks) -> String {
    let half_gap = f64::from(TITLEBAR.buttons.spacing) / 2.0;
    let edge = inset(TITLEBAR_CLIENT_HEIGHT) - half_gap;
    let scheme = |name: &str, looks: &TrafficLooks| {
        in_scheme(
            name,
            rules(|rule| {
                let mut rule = |selector: &str, body: String| {
                    rule(selector, body.replace(';', " !important;"))
                };
                push_lights(&mut rule, looks, &FIREFOX);
            }),
        )
    };
    format!(
        ".titlebar-buttonbox {{ --titlebar-button-size: {}px !important; --titlebar-button-spacing: {half_gap}px !important; --titlebar-button-end-spacing: {edge}px !important; }}\n@media (-moz-gtk-csd-reversed-placement) {{\n  .titlebar-buttonbox {{ --titlebar-button-end-spacing: {half_gap}px !important; }}\n  .titlebar-buttonbox-container {{ padding-inline-start: {edge}px !important; }}\n}}\n.browser-titlebar:-moz-window-inactive {{ opacity: 1 !important; }}\n.browser-titlebar:-moz-window-inactive > :not(.titlebar-buttonbox-container) {{ opacity: var(--inactive-titlebar-opacity) !important; }}\n{}{}",
        TITLEBAR.buttons.diameter,
        scheme("light", light),
        scheme("dark", dark)
    )
}

#[cfg(test)]
mod tests {
    use ctappearance::{AppearanceConfig, resolve};

    use super::*;

    #[test]
    fn each_light_is_drawn_on_its_own_button_and_shows_its_glyph_only_on_hover() {
        let looks = resolve(&AppearanceConfig::default(), None, false).traffic_lights;
        let css = gtk4_css("light", &looks);
        for name in ["close", "minimize", "maximize"] {
            let hover = format!(
                "windowcontrols:hover > button.{name}:not(:disabled) > image {{ background-image: url(\"data:image/svg+xml,"
            );
            assert!(css.contains(&format!("windowcontrols > button.{name} > image {{")));
            assert!(css.contains(&hover), "{name}");
        }
        assert_eq!(css.matches("data:image/svg+xml").count(), 6);
    }

    #[test]
    fn gtk3_reads_its_glyphs_from_files_beside_the_theme_and_its_colours_as_rgba() {
        let looks = resolve(&AppearanceConfig::default(), None, false).traffic_lights;
        let css = gtk3_css(&looks);
        assert!(!css.contains("data:"));
        assert!(!css.contains("rgb("));
        for index in 0..3 {
            assert_eq!(css.matches(&glyph_file_name(index)).count(), 2);
        }
    }
}
