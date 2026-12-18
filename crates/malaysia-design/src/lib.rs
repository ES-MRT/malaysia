//! The desktop's own design tokens, apart from the app values of `ctdesign` as libadwaita is apart from GTK.
//!
//! Malaysia's own surfaces (menu bar, Dock, Spotlight, notifications, Spaces, Control Center, Force Quit, About,
//! widgets, the cursor and the window manager's motion) read these. What Malaysia draws for an app (its materials,
//! glass, shadows and title bar) keeps reading `ctdesign`.

use ctappearance::{ColorScheme, Resolved};
use ctdesign::{BoxShadow, Font, Rgba};

include!(concat!(env!("OUT_DIR"), "/tokens.rs"));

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
    palette.tile_active = resolved.accent;
    palette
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
        assert_eq!(palette.tile_active, light.accent);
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
}
