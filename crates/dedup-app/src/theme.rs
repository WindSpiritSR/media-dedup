use gpui_kit::{Rgba, rgba};

use crate::state::ThemeMode;

pub const UI_FONT: &str = ".SystemUIFont";

#[cfg(target_os = "windows")]
pub const MONO_FONT: &str = "Cascadia Mono";
#[cfg(not(target_os = "windows"))]
pub const MONO_FONT: &str = "monospace";

/// Argus-inspired semantic color tokens with translucent layers for Windows Mica.
#[derive(Clone, Copy)]
pub struct ThemeColors {
    pub window_bg: Rgba,
    pub titlebar_bg: Rgba,
    pub surface: Rgba,
    pub surface_alt: Rgba,
    pub surface_hover: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub text_subtle: Rgba,
    pub accent: Rgba,
    pub accent_bg: Rgba,
    pub keep: Rgba,
    pub keep_bg: Rgba,
    pub danger: Rgba,
    pub danger_bg: Rgba,
    pub warning: Rgba,
    pub warning_bg: Rgba,
    pub info_cyan: Rgba,
    pub info_cyan_bg: Rgba,
    pub info_purple: Rgba,
    pub info_purple_bg: Rgba,
    pub terminal_bg: Rgba,
}

impl ThemeColors {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                window_bg: rgba(0x11141ae6),
                titlebar_bg: rgba(0x0c0e13cc),
                surface: rgba(0x191d26eb),
                surface_alt: rgba(0x222734e0),
                surface_hover: rgba(0x2a3040eb),
                border: rgba(0xffffff16),
                border_strong: rgba(0xffffff2c),
                text: rgba(0xf1f5f9ff),
                text_muted: rgba(0x94a3b8ff),
                text_subtle: rgba(0x64748bff),
                accent: rgba(0x3b82f6ff),
                accent_bg: rgba(0x3b82f628),
                keep: rgba(0x10b981ff),
                keep_bg: rgba(0x10b98126),
                danger: rgba(0xf43f5eff),
                danger_bg: rgba(0xf43f5e24),
                warning: rgba(0xf59e0bff),
                warning_bg: rgba(0xf59e0b24),
                info_cyan: rgba(0x06b6d4ff),
                info_cyan_bg: rgba(0x06b6d422),
                info_purple: rgba(0xd8b4feff),
                info_purple_bg: rgba(0xa855f72a),
                terminal_bg: rgba(0x0a0c10f2),
            },
            ThemeMode::Light => Self {
                window_bg: rgba(0xf3f5f9e8),
                titlebar_bg: rgba(0xe9edf4cc),
                surface: rgba(0xfffffff2),
                surface_alt: rgba(0xf1f4f9eb),
                surface_hover: rgba(0xe4e9f2f2),
                border: rgba(0x0f172a14),
                border_strong: rgba(0x0f172a28),
                text: rgba(0x0f172aff),
                text_muted: rgba(0x475569ff),
                text_subtle: rgba(0x94a3b8ff),
                accent: rgba(0x0078d4ff),
                accent_bg: rgba(0x0078d41c),
                keep: rgba(0x059669ff),
                keep_bg: rgba(0x0596691c),
                danger: rgba(0xe11d48ff),
                danger_bg: rgba(0xe11d481a),
                warning: rgba(0xd97706ff),
                warning_bg: rgba(0xd977061c),
                info_cyan: rgba(0x0891b2ff),
                info_cyan_bg: rgba(0x0891b21a),
                info_purple: rgba(0x9333eaff),
                info_purple_bg: rgba(0x9333ea1a),
                terminal_bg: rgba(0x0f172af5),
            },
        }
    }
}
