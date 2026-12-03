//! Unified BVN 3.5 visual design tokens, responsive UI scaling, and network quality tiers.

use bevy::prelude::*;
use bevy::ui::UiScale;

// ---------- Color Palette (Authentic BVN Dark Indigo + Shinobi Gold + Reiatsu Cyan) ----------

pub const BG_SCREEN: Color = Color::srgb(0.04, 0.05, 0.10);
pub const BG_FALLBACK_SCREEN: Color = Color::srgb(0.05, 0.04, 0.09);
pub const BG_PANEL: Color = Color::srgba(0.05, 0.07, 0.14, 0.94);
pub const BG_PANEL_DARK: Color = Color::srgba(0.04, 0.06, 0.12, 0.88);
pub const BG_OVERLAY_DIM: Color = Color::srgba(0.02, 0.03, 0.07, 0.78);

pub const ACCENT_GOLD: Color = Color::srgb(1.0, 0.85, 0.25);
pub const ACCENT_CYAN: Color = Color::srgb(0.28, 0.82, 1.0);
pub const ACCENT_CRIMSON: Color = Color::srgb(1.0, 0.36, 0.40);
pub const ACCENT_GREEN: Color = Color::srgb(0.38, 0.92, 0.54);
pub const ACCENT_WARN: Color = Color::srgb(0.98, 0.80, 0.35);
pub const ACCENT_BORDER_BLUE: Color = Color::srgb(0.30, 0.52, 0.86);

pub const BTN_NORMAL_BG: Color = Color::srgba(0.09, 0.15, 0.30, 0.92);
pub const BTN_NORMAL_BORDER: Color = Color::srgb(0.28, 0.50, 0.85);
pub const BTN_SELECTED_BG: Color = Color::srgba(0.76, 0.40, 0.08, 0.96);
pub const BTN_SELECTED_BORDER: Color = Color::srgb(1.0, 0.85, 0.25);
pub const BTN_HOVER_BG: Color = Color::srgba(0.18, 0.32, 0.60, 0.96);
pub const BTN_PRIMARY_BG: Color = Color::srgba(0.14, 0.48, 0.20, 0.95);
pub const BTN_PRIMARY_SELECTED_BG: Color = Color::srgba(0.22, 0.64, 0.28, 0.98);
pub const BTN_PRIMARY_BORDER: Color = Color::srgb(0.45, 0.98, 0.52);
pub const BTN_DANGER_BG: Color = Color::srgba(0.54, 0.14, 0.16, 0.95);
pub const BTN_DANGER_BORDER: Color = Color::srgb(1.0, 0.42, 0.42);
pub const BTN_DISABLED_BG: Color = Color::srgba(0.13, 0.14, 0.18, 0.72);
pub const BTN_DISABLED_BORDER: Color = Color::srgb(0.24, 0.25, 0.32);

pub const TEXT_PRIMARY: Color = Color::WHITE;
pub const TEXT_SECONDARY: Color = Color::srgb(0.84, 0.90, 0.98);
pub const TEXT_MUTED: Color = Color::srgb(0.62, 0.68, 0.78);
pub const TEXT_DISABLED: Color = Color::srgb(0.52, 0.54, 0.60);

// ---------- Typography & Layout Scale (Guaranteed 800x600 Fit + Responsive Scaling) ----------

pub const FONT_TITLE: f32 = 22.0;
pub const FONT_SUBTITLE: f32 = 18.0;
pub const FONT_HEADING: f32 = 15.0;
pub const FONT_BODY: f32 = 13.0;
pub const FONT_SMALL: f32 = 11.5;
pub const FONT_TINY: f32 = 10.5;

pub const PANEL_BORDER_PX: f32 = 2.0;
pub const BTN_BORDER_PX: f32 = 2.0;

// ---------- Network Quality Tiers ----------

/// Connection quality classification derived from measured live RTT.
/// Note: RTT measures network round-trip latency and is distinct from fixed Input Delay (frames).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkQualityTier {
    Measuring,
    Excellent,
    Good,
    Fair,
    Poor,
}

impl NetworkQualityTier {
    pub fn from_rtt_ms(rtt_ms: Option<u64>) -> Self {
        match rtt_ms {
            None => Self::Measuring,
            Some(ms) if ms <= 35 => Self::Excellent,
            Some(ms) if ms <= 75 => Self::Good,
            Some(ms) if ms <= 140 => Self::Fair,
            Some(_) => Self::Poor,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Measuring => "MEASURING",
            Self::Excellent => "EXCELLENT",
            Self::Good => "GOOD",
            Self::Fair => "FAIR",
            Self::Poor => "POOR",
        }
    }

    pub fn bars_glyph(self) -> &'static str {
        match self {
            Self::Measuring => "[....]",
            Self::Excellent => "[||||]",
            Self::Good => "[|||.]",
            Self::Fair => "[||..]",
            Self::Poor => "[|...]",
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Measuring => TEXT_SECONDARY,
            Self::Excellent => ACCENT_GREEN,
            Self::Good => ACCENT_CYAN,
            Self::Fair => ACCENT_WARN,
            Self::Poor => ACCENT_CRIMSON,
        }
    }
}

/// Format compact network quality badge string from real measured metrics (no fabricated numbers).
pub fn format_network_quality_summary(
    rtt_ms: Option<u64>,
    path_label: &str,
    status_label: &str,
    input_delay_frames: usize,
) -> (NetworkQualityTier, String) {
    let tier = NetworkQualityTier::from_rtt_ms(rtt_ms);
    let rtt_text = rtt_ms
        .map(|ms| format!("{ms}ms"))
        .unwrap_or_else(|| "Measuring".to_string());
    let summary = format!(
        "{} {} | RTT: {rtt_text} | {path_label} | Delay: {input_delay_frames}f | {status_label}",
        tier.bars_glyph(),
        tier.label(),
    );
    (tier, summary)
}

/// Responsive `UiScale` anchored on 800x600 reference baseline so 800x600 renders 1:1
/// and high-DPI / 1080p / 1440p windows scale proportionally without clipped text or tiny UI.
pub fn compute_responsive_ui_scale(width: f32, height: f32) -> f32 {
    if width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    (width / 800.0).min(height / 600.0).clamp(0.85, 2.2)
}

/// Bevy Update system maintaining `UiScale` cleanly on window resize/display mode changes.
pub fn update_responsive_ui_scale(window: Query<&Window>, mut ui_scale: ResMut<UiScale>) {
    let Ok(win) = window.single() else {
        return;
    };
    let desired = compute_responsive_ui_scale(win.width(), win.height());
    if (ui_scale.0 - desired).abs() > 0.01 {
        ui_scale.0 = desired;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn network_quality_tiers_and_ui_scale_bounds() {
        assert_eq!(
            NetworkQualityTier::from_rtt_ms(None),
            NetworkQualityTier::Measuring
        );
        assert_eq!(
            NetworkQualityTier::from_rtt_ms(Some(18)),
            NetworkQualityTier::Excellent
        );
        assert_eq!(
            NetworkQualityTier::from_rtt_ms(Some(55)),
            NetworkQualityTier::Good
        );
        assert_eq!(
            NetworkQualityTier::from_rtt_ms(Some(110)),
            NetworkQualityTier::Fair
        );
        assert_eq!(
            NetworkQualityTier::from_rtt_ms(Some(185)),
            NetworkQualityTier::Poor
        );
        assert!((compute_responsive_ui_scale(800.0, 600.0) - 1.0).abs() < 0.001);
        assert!((compute_responsive_ui_scale(1920.0, 1080.0) - 1.8).abs() < 0.001);
        assert!((compute_responsive_ui_scale(2560.0, 1440.0) - 2.2).abs() < 0.001);
    }
}
