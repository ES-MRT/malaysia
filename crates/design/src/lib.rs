pub mod pointers;

use ctappearance::{ColorScheme, Resolved};
use ctdesign::{
    ACCENTS, BoxShadow, Font, POPOVER, PopoverMetrics, Rgba, SYSTEM_COLORS, SYSTEM_COLORS_DARK,
};

include!(concat!(env!("OUT_DIR"), "/tokens.rs"));

const SYSTEM_BLUE: usize = 7;

pub const DOCK_MENU: PopoverMetrics = PopoverMetrics {
    radius: DOCK_MENU_RADIUS,
    arrow_tip_radius: DOCK_MENU_ARROW_TIP_RADIUS,
    arrow_fillet: DOCK_MENU_ARROW_FILLET,
    ..POPOVER
};

pub const DOCK_LABEL: PopoverMetrics = PopoverMetrics {
    radius: DOCK_LABEL_RADIUS,
    arrow_width: DOCK_LABEL_ARROW_WIDTH,
    arrow_height: DOCK_LABEL_ARROW_HEIGHT,
    arrow_tip_radius: DOCK_LABEL_ARROW_TIP_RADIUS,
    arrow_fillet: DOCK_LABEL_ARROW_FILLET,
    ..POPOVER
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShellPalette {
    pub bar: Rgba,
    pub full_screen_bar: Rgba,
    pub dock: Rgba,
    pub text: Rgba,
    pub full_screen_text: Rgba,
    pub tile: Rgba,
    pub tile_active: Rgba,
    pub tile_text_active: Rgba,
    pub separator: Rgba,
    pub indicator: Rgba,
}

impl ShellPalette {
    pub fn bar_fill(&self, resolved: &Resolved) -> Rgba {
        resolved
            .bar_tint
            .map_or(self.bar, |(tint, factor)| self.bar.mix(tint, factor))
    }
}

pub fn shell_palette(resolved: &Resolved) -> ShellPalette {
    let mut palette = match (resolved.scheme, resolved.reduce_transparency) {
        (ColorScheme::Light, false) => SHELL_LIGHT,
        (ColorScheme::Light, true) => SHELL_LIGHT_OPAQUE,
        (ColorScheme::Dark, false) => SHELL_DARK,
        (ColorScheme::Dark, true) => SHELL_DARK_OPAQUE,
        (ColorScheme::DarkTint, false) => SHELL_DARK_TINT,
        (ColorScheme::DarkTint, true) => SHELL_DARK_TINT_OPAQUE,
    };
    palette.tile_active = lit_circle(resolved);
    palette
}

fn lit_circle(resolved: &Resolved) -> Rgba {
    let dark = resolved.scheme.is_dark();
    let named = ACCENTS
        .iter()
        .any(|accent| accent.colors(dark, false).control == resolved.control_accent);
    match resolved.automatic_accent {
        _ if resolved.contrast => resolved.accent,
        true if dark => SYSTEM_COLORS_DARK[SYSTEM_BLUE],
        true => SYSTEM_COLORS[SYSTEM_BLUE],
        false if named => resolved.control_accent,
        false => resolved.accent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ctappearance::{AppearanceConfig, TintParts, WindowColorMode, resolve};

    #[test]
    fn the_shell_palette_follows_scheme_reduce_transparency_and_tint() {
        let light = resolve(&AppearanceConfig::default(), None, false);
        let palette = shell_palette(&light);
        assert_eq!(palette.bar, SHELL_LIGHT.bar);
        let reduced = resolve(
            &AppearanceConfig {
                reduce_transparency: true,
                ..AppearanceConfig::default()
            },
            None,
            false,
        );
        assert_eq!(shell_palette(&reduced).bar, SHELL_LIGHT_OPAQUE.bar);
        let dark = resolve(
            &AppearanceConfig {
                color_scheme: ColorScheme::Dark,
                ..AppearanceConfig::default()
            },
            None,
            false,
        );
        assert_eq!(shell_palette(&dark).dock, SHELL_DARK.dock);
        let tinted = resolve(
            &AppearanceConfig {
                color_scheme: ColorScheme::Dark,
                window_color: WindowColorMode::Accent,
                tint_parts: TintParts {
                    bars: true,
                    ..AppearanceConfig::default().tint_parts
                },
                ..AppearanceConfig::default()
            },
            None,
            false,
        );
        let palette = shell_palette(&tinted);
        assert!(tinted.bar_tint.is_some());
        assert_ne!(palette.bar_fill(&tinted), palette.bar);
    }

    #[test]
    fn a_lit_circle_is_system_blue_until_an_accent_is_chosen() {
        let lit = |color_scheme, accent_color, contrast| {
            let look = resolve(
                &AppearanceConfig {
                    color_scheme,
                    accent_color,
                    contrast,
                    ..AppearanceConfig::default()
                },
                None,
                false,
            );
            (shell_palette(&look).tile_active, look)
        };
        let (light, _) = lit(ColorScheme::Light, None, false);
        assert_eq!(light, Rgba::rgb8(0x00, 0x88, 0xff));
        let (dark, _) = lit(ColorScheme::Dark, None, false);
        assert_eq!(dark, Rgba::rgb8(0x00, 0x91, 0xff));
        for accent in ACCENTS {
            let control = accent.light.control;
            let chosen = Some([control.r, control.g, control.b]);
            assert_eq!(lit(ColorScheme::Light, chosen, false).0, control);
            assert_eq!(lit(ColorScheme::Dark, chosen, false).0, accent.dark.control);
        }
        let (pale, look) = lit(ColorScheme::Light, Some([0.95, 0.95, 0.9]), false);
        assert_eq!(pale, look.accent);
        let (contrasted, look) = lit(ColorScheme::Light, None, true);
        assert_eq!(contrasted, look.accent);
    }
}
