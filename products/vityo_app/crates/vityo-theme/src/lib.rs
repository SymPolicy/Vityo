use gpui::{Global, Rgba, rgb};

pub const RADIUS_XS: f32 = 3.0;
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 5.0;
pub const RADIUS_LG: f32 = 6.0;

pub const FONT_MONO: &str = "IBM Plex Mono";
pub const FONT_SANS: &str = "IBM Plex Sans Condensed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThemePalette {
    pub canvas_bg: Rgba,
    pub surface_bar: Rgba,
    pub surface_card: Rgba,
    pub surface_elevated: Rgba,
    pub hover: Rgba,
    pub border: Rgba,
    pub border_soft: Rgba,
    pub border_strong: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hi: Rgba,
    pub accent_ink: Rgba,
    pub accent_soft: Rgba,
    pub cyan: Rgba,
    pub emerald: Rgba,
    pub warn: Rgba,
    pub room: Rgba,
    pub panel: Rgba,
    pub panel_hi: Rgba,
    pub recess: Rgba,
    pub well: Rgba,
    pub bed: Rgba,
    pub seam_hi: Rgba,
    pub seam_lo: Rgba,
    pub canvas_top: Rgba,
    pub canvas_bottom: Rgba,
    pub grid_dot: Rgba,
    pub cable_cold: Rgba,
    pub hot_wire: Rgba,
    pub card_shadow: Rgba,
    pub bone: Rgba,
    pub paper: Rgba,
    pub paper_low: Rgba,
    pub silk: Rgba,
    pub silk_hi: Rgba,
    pub silk_dim: Rgba,
    pub green: Rgba,
    pub red: Rgba,
    pub red_bright: Rgba,
    pub orange: Rgba,
    pub orange_bright: Rgba,
    pub yellow: Rgba,
    pub yellow_bright: Rgba,
    pub led_off: Rgba,
    pub ring: Rgba,
    pub gutter_rule: Rgba,
}

impl ThemePalette {
    pub fn dark() -> Self {
        let canvas_bg = rgb(0x060a0e);
        let surface_bar = rgb(0x090d12);
        let surface_card = rgb(0x10161e);
        let surface_elevated = rgb(0x161e28);
        let hover = rgb(0x1e2835);
        let border = rgb(0x223041);
        let border_soft = rgb(0x1a2430);
        let border_strong = rgb(0x33465c);
        let text_primary = rgb(0xe9f0f7);
        let text_secondary = rgb(0x9dafc2);
        let text_muted = rgb(0x62768a);
        let accent = rgb(0xef463b);
        let accent_hi = rgb(0xff6c60);
        let warn = rgb(0xf2b04a);
        Self {
            canvas_bg,
            surface_bar,
            surface_card,
            surface_elevated,
            hover,
            border,
            border_soft,
            border_strong,
            text_primary,
            text_secondary,
            text_muted,
            accent,
            accent_hi,
            accent_ink: rgb(0xffffff),
            accent_soft: rgb(0x241418),
            cyan: rgb(0x38bdf8),
            emerald: rgb(0x34d399),
            warn,
            room: surface_bar,
            panel: surface_bar,
            panel_hi: surface_elevated,
            recess: surface_card,
            well: canvas_bg,
            bed: surface_bar,
            seam_hi: border,
            seam_lo: border_soft,
            canvas_top: canvas_bg,
            canvas_bottom: rgb(0x090d12),
            grid_dot: rgb(0x1d2938),
            cable_cold: border_strong,
            hot_wire: accent,
            card_shadow: rgb(0x000000),
            bone: text_primary,
            paper: text_primary,
            paper_low: text_secondary,
            silk: text_secondary,
            silk_hi: text_primary,
            silk_dim: text_muted,
            green: rgb(0x46d98a),
            red: rgb(0xf25c7a),
            red_bright: accent_hi,
            orange: accent,
            orange_bright: accent_hi,
            yellow: warn,
            yellow_bright: warn,
            led_off: border_strong,
            ring: border_strong,
            gutter_rule: border,
        }
    }

    pub fn light() -> Self {
        let canvas_bg = rgb(0xe9edf2);
        let surface_bar = rgb(0xf3f5f8);
        let surface_card = rgb(0xffffff);
        let surface_elevated = rgb(0xf4f7fa);
        let hover = rgb(0xe9eef4);
        let border = rgb(0xdde4ec);
        let border_soft = rgb(0xe7edf3);
        let border_strong = rgb(0xc2cedd);
        let text_primary = rgb(0x0f171f);
        let text_secondary = rgb(0x4c5e70);
        let text_muted = rgb(0x8595a6);
        let accent = rgb(0xc93426);
        let accent_hi = rgb(0xa92318);
        let warn = rgb(0xa16207);
        Self {
            canvas_bg,
            surface_bar,
            surface_card,
            surface_elevated,
            hover,
            border,
            border_soft,
            border_strong,
            text_primary,
            text_secondary,
            text_muted,
            accent,
            accent_hi,
            accent_ink: rgb(0xffffff),
            accent_soft: rgb(0xfae9e7),
            cyan: rgb(0x0284c7),
            emerald: rgb(0x15803d),
            warn,
            room: surface_bar,
            panel: surface_bar,
            panel_hi: surface_elevated,
            recess: surface_elevated,
            well: canvas_bg,
            bed: surface_bar,
            seam_hi: border,
            seam_lo: border_soft,
            canvas_top: canvas_bg,
            canvas_bottom: rgb(0xf3f5f8),
            grid_dot: rgb(0xc5cfd9),
            cable_cold: border_strong,
            hot_wire: accent,
            card_shadow: rgb(0x8595a6),
            bone: text_primary,
            paper: text_primary,
            paper_low: text_secondary,
            silk: text_secondary,
            silk_hi: text_primary,
            silk_dim: text_muted,
            green: rgb(0x15803d),
            red: rgb(0xc42f5c),
            red_bright: rgb(0xc42f5c),
            orange: accent,
            orange_bright: accent_hi,
            yellow: warn,
            yellow_bright: warn,
            led_off: border_strong,
            ring: border_strong,
            gutter_rule: border,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VityoTheme {
    mode: ThemeMode,
    palette: ThemePalette,
}

impl VityoTheme {
    pub fn new(mode: ThemeMode) -> Self {
        let palette = match mode {
            ThemeMode::Dark => ThemePalette::dark(),
            ThemeMode::Light => ThemePalette::light(),
        };
        Self { mode, palette }
    }

    pub fn dark() -> Self {
        Self::new(ThemeMode::Dark)
    }

    pub fn mode(&self) -> ThemeMode {
        self.mode
    }

    pub fn palette(&self) -> &ThemePalette {
        &self.palette
    }

    pub fn set_mode(&mut self, mode: ThemeMode) {
        self.mode = mode;
        self.palette = match mode {
            ThemeMode::Dark => ThemePalette::dark(),
            ThemeMode::Light => ThemePalette::light(),
        };
    }

    pub fn toggle(&mut self) -> ThemeMode {
        self.mode = match self.mode {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        };
        self.palette = match self.mode {
            ThemeMode::Dark => ThemePalette::dark(),
            ThemeMode::Light => ThemePalette::light(),
        };
        self.mode
    }
}

impl Default for VityoTheme {
    fn default() -> Self {
        Self::dark()
    }
}

impl Global for VityoTheme {}

fn linear_channel(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(color: Rgba) -> f32 {
    0.2126 * linear_channel(color.r)
        + 0.7152 * linear_channel(color.g)
        + 0.0722 * linear_channel(color.b)
}

pub fn contrast_ratio(foreground: Rgba, background: Rgba) -> f32 {
    let fg = relative_luminance(foreground);
    let bg = relative_luminance(background);
    let (lighter, darker) = if fg > bg { (fg, bg) } else { (bg, fg) };
    (lighter + 0.05) / (darker + 0.05)
}

fn channel_hex(value: f32) -> u32 {
    (value * 255.0).round() as u32
}

pub fn rgb_hex(color: Rgba) -> u32 {
    (channel_hex(color.r) << 16) | (channel_hex(color.g) << 8) | channel_hex(color.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_palettes_match_spatial_canvas_tokens() {
        let dark = ThemePalette::dark();
        assert_eq!(rgb_hex(dark.canvas_bg), 0x060a0e);
        assert_eq!(rgb_hex(dark.surface_bar), 0x090d12);
        assert_eq!(rgb_hex(dark.surface_card), 0x10161e);
        assert_eq!(rgb_hex(dark.surface_elevated), 0x161e28);
        assert_eq!(rgb_hex(dark.hover), 0x1e2835);
        assert_eq!(rgb_hex(dark.border), 0x223041);
        assert_eq!(rgb_hex(dark.border_soft), 0x1a2430);
        assert_eq!(rgb_hex(dark.border_strong), 0x33465c);
        assert_eq!(rgb_hex(dark.text_primary), 0xe9f0f7);
        assert_eq!(rgb_hex(dark.text_secondary), 0x9dafc2);
        assert_eq!(rgb_hex(dark.text_muted), 0x62768a);
        assert_eq!(rgb_hex(dark.accent), 0xef463b);
        assert_eq!(rgb_hex(dark.accent_hi), 0xff6c60);
        assert_eq!(rgb_hex(dark.accent_ink), 0xffffff);
        assert_eq!(rgb_hex(dark.accent_soft), 0x241418);
        assert_eq!(rgb_hex(dark.green), 0x46d98a);
        assert_eq!(rgb_hex(dark.warn), 0xf2b04a);
        assert_eq!(rgb_hex(dark.red), 0xf25c7a);
        assert_eq!(rgb_hex(dark.cyan), 0x38bdf8);
        assert_eq!(rgb_hex(dark.emerald), 0x34d399);
        assert_eq!(rgb_hex(dark.grid_dot), 0x1d2938);

        let light = ThemePalette::light();
        assert_eq!(rgb_hex(light.canvas_bg), 0xe9edf2);
        assert_eq!(rgb_hex(light.surface_bar), 0xf3f5f8);
        assert_eq!(rgb_hex(light.surface_card), 0xffffff);
        assert_eq!(rgb_hex(light.surface_elevated), 0xf4f7fa);
        assert_eq!(rgb_hex(light.hover), 0xe9eef4);
        assert_eq!(rgb_hex(light.border), 0xdde4ec);
        assert_eq!(rgb_hex(light.border_soft), 0xe7edf3);
        assert_eq!(rgb_hex(light.border_strong), 0xc2cedd);
        assert_eq!(rgb_hex(light.text_primary), 0x0f171f);
        assert_eq!(rgb_hex(light.text_secondary), 0x4c5e70);
        assert_eq!(rgb_hex(light.text_muted), 0x8595a6);
        assert_eq!(rgb_hex(light.accent), 0xc93426);
        assert_eq!(rgb_hex(light.accent_hi), 0xa92318);
        assert_eq!(rgb_hex(light.accent_ink), 0xffffff);
        assert_eq!(rgb_hex(light.accent_soft), 0xfae9e7);
        assert_eq!(rgb_hex(light.green), 0x15803d);
        assert_eq!(rgb_hex(light.warn), 0xa16207);
        assert_eq!(rgb_hex(light.red), 0xc42f5c);
        assert_eq!(rgb_hex(light.cyan), 0x0284c7);
        assert_eq!(rgb_hex(light.emerald), 0x15803d);
        assert_eq!(rgb_hex(light.grid_dot), 0xc5cfd9);
    }

    #[test]
    fn text_meets_contrast_floor_in_both_modes() {
        for palette in [ThemePalette::dark(), ThemePalette::light()] {
            for (name, foreground) in [
                ("primary", palette.text_primary),
                ("secondary", palette.text_secondary),
            ] {
                for (surface_name, background) in [
                    ("bar", palette.surface_bar),
                    ("card", palette.surface_card),
                    ("canvas", palette.canvas_bg),
                ] {
                    let ratio = contrast_ratio(foreground, background);
                    assert!(
                        ratio >= 4.5,
                        "{name} on {surface_name} contrast was {ratio}"
                    );
                }
            }
        }
    }

    #[test]
    fn light_border_is_soft_neutral_and_distinctly_darker_than_cards() {
        let palette = ThemePalette::light();
        assert_eq!(rgb_hex(palette.border), 0xdde4ec);
        assert!(relative_luminance(palette.border) < relative_luminance(palette.surface_card));
        assert!(rgb_hex(palette.border) != 0xfffdef);
    }

    #[test]
    fn set_mode_updates_the_active_palette() {
        let mut theme = VityoTheme::dark();
        theme.set_mode(ThemeMode::Light);
        assert_eq!(theme.palette(), &ThemePalette::light());
        theme.set_mode(ThemeMode::Dark);
        assert_eq!(theme.palette(), &ThemePalette::dark());
    }

    #[test]
    fn legacy_tokens_remain_mapped_to_semantic_surfaces() {
        for palette in [ThemePalette::dark(), ThemePalette::light()] {
            assert_eq!(palette.room, palette.surface_bar);
            assert_eq!(palette.panel, palette.surface_bar);
            assert_eq!(palette.bone, palette.text_primary);
            assert_eq!(palette.silk, palette.text_secondary);
            assert_eq!(palette.seam_hi, palette.border);
        }
    }

    #[test]
    fn mode_toggling_switches_palettes() {
        let mut theme = VityoTheme::dark();
        assert_eq!(theme.mode(), ThemeMode::Dark);
        assert_eq!(theme.toggle(), ThemeMode::Light);
        assert_eq!(theme.palette().border, ThemePalette::light().border);
        assert_eq!(theme.toggle(), ThemeMode::Dark);
        assert_eq!(theme.palette().border, ThemePalette::dark().border);
    }
}
