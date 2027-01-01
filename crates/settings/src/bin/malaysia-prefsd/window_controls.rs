use ctappearance::traffic::{ButtonVisual, Glyph, TrafficInput, rounded, visual};
use ctdesign::{
    ButtonKind, Rgba, Segment, TITLEBAR, TRAFFIC_GLOW, TRAFFIC_GLYPHS, TRAFFIC_PRESS,
    TRAFFIC_RING_WIDTH, TrafficLooks,
};

use crate::portal::css_color;

const CLEAR: &str = "image(transparent)";
const UNLIT: &str = "light-unlit.svg";
const RIM: f32 = 1.0;
const ADWAITA_HEADERBAR_HEIGHT: u32 = 46;
const ADWAITA_HEADERBAR_START: u32 = 6;
const FIREFOX_TAB_BAR_HEIGHT: u32 = 44;
const GTK3_HEADER_SPACING: u32 = 6;
const GTK3_TITLEBUTTON_ICON: u32 = 16;
const GTK4_HEADER_SPACING: u32 = 6;
const GTK_TILED: &str =
    "window.tiled-top.tiled-right.tiled-bottom.tiled-left:not(.maximized):not(.fullscreen)";
const FIREFOX_TILED: &str = ":root:is([tiled], [gtktiledwindow]:not([gtktiledwindow=\"false\"]))";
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
            close_blocked: false,
        },
    )
}

fn glyph(index: usize, ink: &str) -> String {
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
    match Glyph::of(index, false, false) {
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
    }
}

fn svg_gradient(id: &str, colors: &[Rgba]) -> String {
    let last = (colors.len() - 1) as f32;
    let stops: String = colors
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let opaque = css_color(Rgba { a: 1.0, ..*color });
            format!(
                "<stop offset='{}' stop-color='{opaque}' stop-opacity='{}'/>",
                index as f32 / last,
                color.a
            )
        })
        .collect();
    format!(
        "<linearGradient id='{id}' gradientUnits='userSpaceOnUse' x1='0' y1='0' x2='0' y2='{}'>{stops}</linearGradient>",
        TITLEBAR.buttons.diameter
    )
}

fn svg(body: &str) -> String {
    let diameter = TITLEBAR.buttons.diameter;
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {diameter} {diameter}'>{body}</svg>"
    )
}

struct Light {
    name: String,
    index: usize,
    visual: ButtonVisual,
    backdrop: Rgba,
}

impl Light {
    fn svg(&self) -> String {
        let diameter = TITLEBAR.buttons.diameter;
        let radius = diameter as f32 / 2.0;
        let inner = radius - TRAFFIC_RING_WIDTH;
        let across = inner * 2.0;
        let fill = match self.visual.dodge > 0.0 {
            true => pressed_fill(&self.visual, self.backdrop),
            false => self.visual.fill,
        };
        let glow = self.glow(&fill).map_or(String::new(), |[core, rim]| {
            let stop = |at: f32, color: Rgba| {
                format!(
                    "<stop offset='{at}' stop-color='{}' stop-opacity='{}'/>",
                    css_color(Rgba { a: 1.0, ..color }),
                    color.a
                )
            };
            format!(
                "<radialGradient id='glow' gradientUnits='userSpaceOnUse' cx='{radius}' cy='{}' r='{}'>{}{}{}</radialGradient><rect width='{diameter}' height='{diameter}' fill='url(#glow)'/>",
                TRAFFIC_GLOW.center_y,
                TRAFFIC_GLOW.radius,
                stop(0.0, core),
                stop(TRAFFIC_GLOW.middle, rim),
                stop(1.0, Rgba { a: 0.0, ..rim }),
            )
        });
        svg(&format!(
            "<defs>{}{}<mask id='disc'><circle cx='{radius}' cy='{radius}' r='{radius}' fill='white'/></mask></defs><g mask='url(#disc)'><rect width='{diameter}' height='{diameter}' fill='url(#fill)'/>{glow}<path fill='url(#ring)' fill-rule='evenodd' d='M0 0 H{diameter} V{diameter} H0 Z M{TRAFFIC_RING_WIDTH} {radius} a{inner} {inner} 0 1 0 {across} 0 a{inner} {inner} 0 1 0 -{across} 0 Z'/>{}</g>",
            svg_gradient("fill", &fill),
            svg_gradient("ring", &self.visual.ring),
            self.glyph(),
        ))
    }

    fn glyph(&self) -> String {
        let Some(color) = self.visual.glyph else {
            return String::new();
        };
        let darker = self.visual.glyph_darker;
        if darker.a == 0.0 {
            return glyph(self.index, &css_color(color));
        }
        let ink = self
            .visual
            .fill
            .map(|fill| dodged(plus_darker(darker, fill), self.backdrop, self.visual.dodge));
        format!(
            "<defs>{}</defs>{}",
            svg_gradient("ink", &ink),
            glyph(self.index, "url(#ink)")
        )
    }

    fn glow(&self, fill: &[Rgba; 4]) -> Option<[Rgba; 2]> {
        let glow = self.visual.glow;
        let at = TRAFFIC_GLOW.center_y / TITLEBAR.buttons.diameter as f32 * 3.0;
        let stop = (at as usize).min(2);
        let under = fill[stop].mix(fill[stop + 1], at - stop as f32);
        glow.iter()
            .any(|color| color.a > 0.0)
            .then(|| added_over(glow, under, 1.0 - self.visual.dodge))
    }

    fn glyph_svg(&self) -> String {
        svg(&self.glyph())
    }

    fn css_layers(&self, glyph: &str) -> String {
        let ring = self.visual.ring;
        if !self.visual.lit {
            let [first, second, third, last] = self.visual.fill;
            let rimmed = [
                over(ring[0], first),
                first,
                second,
                third,
                last,
                over(ring[2], last),
            ];
            let rim = TRAFFIC_RING_WIDTH / TITLEBAR.buttons.diameter as f32;
            let stops = [0.0, rim, 1.0 / 3.0, 2.0 / 3.0, 1.0 - rim, 1.0];
            return format!(
                "background-image: {}; background-clip: border-box;",
                css_gradient(rimmed.into_iter().zip(stops))
            );
        }
        let fill = pressed_fill(&self.visual, self.backdrop);
        let beneath = [fill[0], fill[1].mix(fill[2], 0.5), fill[3]];
        let rim = [0, 1, 2]
            .map(|at| beneath[at].mix(over(ring[at], beneath[at]), TRAFFIC_RING_WIDTH / RIM));
        let glow = self.glow(&fill).map_or(String::new(), |[core, rim]| {
            format!(
                "radial-gradient(circle {}px at 50% {}px, {}, {} {}%, {} 100%), {CLEAR}, ",
                TRAFFIC_GLOW.radius,
                TRAFFIC_GLOW.center_y,
                css_color(core),
                css_color(rim),
                TRAFFIC_GLOW.middle * 100.0,
                css_color(Rgba { a: 0.0, ..rim }),
            )
        });
        let disc = format!(
            "{glow}{}, {}",
            css_gradient(fill.into_iter().zip([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0])),
            css_gradient(rim.into_iter().zip([0.0, 0.5, 1.0]))
        );
        let ink = match self.visual.glyph {
            Some(_) => format!("{glyph}, {CLEAR}, "),
            None => String::new(),
        };
        format!("background-image: {ink}{disc}; background-clip: content-box, border-box;")
    }
}

fn over(color: Rgba, below: Rgba) -> Rgba {
    let a = color.a + below.a * (1.0 - color.a);
    let channel = |top: f32, bottom: f32| {
        (top * color.a + bottom * below.a * (1.0 - color.a)) / a.max(f32::EPSILON)
    };
    Rgba {
        r: channel(color.r, below.r),
        g: channel(color.g, below.g),
        b: channel(color.b, below.b),
        a,
    }
}

fn css_gradient(stops: impl Iterator<Item = (Rgba, f32)>) -> String {
    let stops: Vec<String> = stops
        .map(|(color, at)| format!("{} {:.2}%", css_color(color), at * 100.0))
        .collect();
    format!("linear-gradient(to bottom, {})", stops.join(", "))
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

fn embedded(light: &Light) -> String {
    format!("background-image: {};", data_url(&light.svg()))
}

fn glyph_embedded(light: &Light) -> String {
    light.css_layers(&data_url(&light.glyph_svg()))
}

fn glyph_beside_the_theme(light: &Light) -> String {
    light.css_layers(&format!("url(\"{}\")", light.name))
}

pub fn glyph_files(looks: &TrafficLooks) -> Vec<(String, String)> {
    every_light(looks)
        .into_iter()
        .filter(|light| light.visual.glyph.is_some())
        .map(|light| (light.name.clone(), light.glyph_svg()))
        .collect()
}

fn every_light(looks: &TrafficLooks) -> Vec<Light> {
    let light = |name: String, index: usize, visual: ButtonVisual| Light {
        name,
        index,
        visual,
        backdrop: looks.backdrop,
    };
    let unlit = lights(looks, false, false, None)[0];
    let mut every = vec![light(UNLIT.into(), 0, unlit)];
    for (index, button) in TITLEBAR.buttons.order.iter().enumerate() {
        for (state, hovered, pressed) in [
            ("lit", false, None),
            ("hovered", true, None),
            ("pressed", true, Some(button.kind)),
        ] {
            let visual = lights(looks, true, hovered, pressed)[index];
            every.push(light(picture_name(index, state), index, visual));
        }
    }
    every
}

fn picture_name(index: usize, state: &str) -> String {
    format!("light-{index}-{state}.svg")
}

fn pressed_fill(visual: &ButtonVisual, backdrop: Rgba) -> [Rgba; 4] {
    visual.fill.map(|color| {
        let premultiplied = [color.r, color.g, color.b].map(|channel| channel * color.a);
        dodged((premultiplied, color.a), backdrop, visual.dodge)
    })
}

fn dodged((color, alpha): ([f32; 3], f32), backdrop: Rgba, dodge: f32) -> Rgba {
    let [r, g, b] = [backdrop.r, backdrop.g, backdrop.b];
    let lifted =
        |channel: f32, ground: f32| ((channel + ground * (1.0 - alpha)) / (1.0 - dodge)).min(1.0);
    Rgba {
        r: lifted(color[0], r),
        g: lifted(color[1], g),
        b: lifted(color[2], b),
        a: 1.0,
    }
}

fn plus_darker(ink: Rgba, below: Rgba) -> ([f32; 3], f32) {
    let both = ink.a * below.a;
    let channel =
        |ink_channel: f32, under: f32| (ink_channel * ink.a + under * below.a - both).max(0.0);
    (
        [
            channel(ink.r, below.r),
            channel(ink.g, below.g),
            channel(ink.b, below.b),
        ],
        ink.a + below.a - both,
    )
}

fn added_over(added: [Rgba; 2], below: Rgba, dimming: f32) -> [Rgba; 2] {
    let lights =
        added.map(|color| [color.r, color.g, color.b].map(|light| light * color.a / dimming));
    let under = [below.r, below.g, below.b];
    let share = lights
        .iter()
        .flat_map(|light| (0..3).map(|at| light[at] / (1.0 - under[at]).max(f32::EPSILON)))
        .fold(f32::EPSILON, f32::max)
        .min(1.0);
    lights.map(|light| {
        let [r, g, b] = [0, 1, 2].map(|at| (under[at] + light[at] / share).min(1.0));
        Rgba { r, g, b, a: share }
    })
}

struct Selectors {
    names: fn(ButtonKind) -> &'static [&'static str],
    image: fn(&Light) -> String,
    light: &'static str,
    hovered: &'static str,
    pressed: &'static str,
    inactive: &'static str,
    disc: &'static str,
    grows_pressed: bool,
}

const GTK4: Selectors = Selectors {
    names: gtk_names,
    image: glyph_embedded,
    light: "windowcontrols > button.{} > image",
    hovered: "windowcontrols:hover > button.{}:not(:disabled) > image",
    pressed: "windowcontrols > button.{}:active:not(:disabled) > image",
    inactive: "windowcontrols > button:backdrop > image, windowcontrols > button:disabled > image",
    disc: "-gtk-icon-size: {i}px; min-width: {i}px; min-height: {i}px; padding: {w}px; color: transparent; border: none;",
    grows_pressed: true,
};

const GTK3: Selectors = Selectors {
    names: gtk_names,
    image: glyph_beside_the_theme,
    light: "headerbar button.titlebutton.{}",
    hovered: "headerbar button.titlebutton.{}:hover:not(:disabled)",
    pressed: "headerbar button.titlebutton.{}:active:not(:disabled)",
    inactive: "headerbar button.titlebutton:backdrop, headerbar button.titlebutton:disabled",
    disc: "min-width: {i}px; min-height: {i}px; padding: {w}px; margin: 0; border: none;",
    grows_pressed: false,
};

const FIREFOX: Selectors = Selectors {
    names: firefox_names,
    image: embedded,
    light: ".{} > .toolbarbutton-icon",
    hovered: ".titlebar-buttonbox:hover .{}:not([disabled]) > .toolbarbutton-icon",
    pressed: ".titlebar-buttonbox .{}:hover:active:not([disabled]) > .toolbarbutton-icon",
    inactive: ".titlebar-button:-moz-window-inactive > .toolbarbutton-icon",
    disc: "min-width: {d}px; min-height: {d}px; transition: none;",
    grows_pressed: true,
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
    let halo = looks.halo;
    let every = every_light(looks);
    let image = |name: &str| {
        let light = every
            .iter()
            .find(|light| light.name == name)
            .expect("every state has its light");
        (selectors.image)(light)
    };
    for (index, button) in TITLEBAR.buttons.order.iter().enumerate() {
        let selector = |template: &str| {
            (selectors.names)(button.kind)
                .iter()
                .map(|name| template.replace("{}", name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        rule(
            &selector(selectors.light),
            format!(
                "{} border-radius: {}px; box-shadow: 0 {}px {}px {}; {} background-color: transparent; background-position: center; background-repeat: no-repeat; background-size: {diameter}px {diameter}px;",
                selectors
                    .disc
                    .replace("{d}", &diameter.to_string())
                    .replace("{i}", &(diameter as f32 - 2.0 * RIM).to_string())
                    .replace("{w}", &RIM.to_string()),
                diameter as f32 / 2.0,
                halo.dy,
                halo.blur * 2.0,
                css_color(halo.color),
                image(&picture_name(index, "lit")),
            ),
        );
        rule(
            &selector(selectors.hovered),
            image(&picture_name(index, "hovered")),
        );
        let grown = match selectors.grows_pressed {
            true => format!(" transform: scale({});", TRAFFIC_PRESS.scale),
            false => String::new(),
        };
        rule(
            &selector(selectors.pressed),
            image(&picture_name(index, "pressed")) + &grown,
        );
    }
    rule(selectors.inactive, image(UNLIT));
}

fn margin(bar_height: u32) -> u32 {
    (bar_height - TITLEBAR.buttons.diameter) / 2
}

fn edge() -> u32 {
    margin(ADWAITA_HEADERBAR_HEIGHT) - ADWAITA_HEADERBAR_START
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
                &format!(
                    "windowcontrols.start:dir(ltr), {GTK_TILED} dialog windowcontrols.start:dir(ltr)"
                ),
                format!("margin-left: {edge}px;"),
            );
            rule(
                &format!(
                    "windowcontrols.end:dir(ltr), {GTK_TILED} dialog windowcontrols.end:dir(ltr)"
                ),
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
            rule(
                &format!("{GTK_TILED} windowcontrols"),
                "border-spacing: 0; margin: 0;".into(),
            );
            rule(
                &format!("{GTK_TILED} windowcontrols > button:not(:only-child)"),
                "opacity: 0;".into(),
            );
            rule(
                &format!("{GTK_TILED} windowcontrols > button:not(:only-child) > image"),
                "-gtk-icon-size: 1px; min-width: 0; min-height: 0; padding: 0; margin: 0 -1px;"
                    .into(),
            );
            rule(
                &format!("{GTK_TILED} windowcontrols.start:not(.empty):dir(ltr) + *"),
                format!("margin-left: -{GTK4_HEADER_SPACING}px;"),
            );
            rule(
                &format!("{GTK_TILED} dialog windowcontrols.start:not(.empty):dir(ltr) + *"),
                "margin-left: 0;".into(),
            );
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
                (TITLEBAR.buttons.diameter as f32 - GTK3_TITLEBUTTON_ICON as f32) / 2.0 - RIM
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
        rule(
            &format!("{GTK_TILED} headerbar button.titlebutton"),
            "min-width: 0; min-height: 0; padding: 0; margin: 0; border: none; box-shadow: none; background: none; opacity: 0;".into(),
        );
        rule(
            &format!("{GTK_TILED} headerbar button.titlebutton > image"),
            format!("margin: -{}px;", GTK3_TITLEBUTTON_ICON / 2),
        );
        let gaps = GTK3_HEADER_SPACING * (TITLEBAR.buttons.order.len() as u32 + 1);
        for (side, inner) in [("left", "right"), ("right", "left")] {
            rule(
                &format!("{GTK_TILED} headerbar box.{side}"),
                format!("margin-{inner}: -{gaps}px;"),
            );
        }
    })
}

pub fn firefox_css(light: &TrafficLooks, dark: &TrafficLooks) -> String {
    let half_gap = f64::from(TITLEBAR.buttons.spacing) / 2.0;
    let edge = f64::from(margin(FIREFOX_TAB_BAR_HEIGHT)) - half_gap;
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
        ".titlebar-buttonbox {{ --titlebar-button-size: {}px !important; --titlebar-button-spacing: {half_gap}px !important; --titlebar-button-end-spacing: {edge}px !important; }}\n@media (-moz-gtk-csd-reversed-placement) {{\n  .titlebar-buttonbox {{ --titlebar-button-end-spacing: {half_gap}px !important; }}\n  .titlebar-buttonbox-container {{ padding-inline-start: {edge}px !important; }}\n}}\n.browser-titlebar:-moz-window-inactive {{ opacity: 1 !important; }}\n.browser-titlebar:-moz-window-inactive > :not(.titlebar-buttonbox-container) {{ opacity: var(--inactive-titlebar-opacity) !important; }}\n{FIREFOX_TILED} .titlebar-buttonbox-container {{ display: none !important; }}\n{}{}",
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
    fn only_one_opaque_layer_reaches_the_edge_of_a_gtk4_light() {
        let looks = resolve(&AppearanceConfig::default(), None, false).traffic_lights;
        for light in every_light(&looks) {
            let css = glyph_embedded(&light);
            let (images, clip) = css.split_once("background-clip: ").unwrap();
            let discs = images.matches("linear-gradient").count();
            assert_eq!(discs, clip.split(", ").count(), "{}", light.name);
            assert!(clip.ends_with("border-box;"));
        }
    }

    #[test]
    fn a_glow_laid_over_its_light_adds_to_it_and_a_darker_glyph_takes_from_it() {
        let below = Rgba {
            r: 0.2,
            g: 0.7,
            b: 0.0,
            a: 1.0,
        };
        let glow = Rgba {
            r: 0.3,
            g: 0.1,
            b: 0.3,
            a: 1.0,
        };
        let [layer, _] = added_over([glow, glow], below, 1.0);
        let shown = over(layer, below);
        for (shown, sum) in [(shown.r, 0.5), (shown.g, 0.8), (shown.b, 0.3)] {
            assert!((shown - sum).abs() < 1e-4);
        }
        let darker = Rgba {
            r: 0.5,
            g: 0.0,
            b: 0.1,
            a: 0.5,
        };
        let (inked, alpha) = plus_darker(darker, below);
        assert_eq!(alpha, 1.0);
        for (inked, left) in [(inked[0], 0.0), (inked[1], 0.2), (inked[2], 0.0)] {
            assert!((inked - left).abs() < 1e-4);
        }
    }

    #[test]
    fn gtk3_reads_its_lights_from_files_beside_the_theme_and_its_colours_as_rgba() {
        let looks = resolve(&AppearanceConfig::default(), None, false).traffic_lights;
        let css = gtk3_css(&looks);
        assert!(!css.contains("data:"));
        assert!(!css.contains("rgb("));
        for (name, _) in glyph_files(&looks) {
            assert_eq!(css.matches(&name).count(), 1, "{name}");
        }
    }
}
