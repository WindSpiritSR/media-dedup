#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

rust_i18n::i18n!("../../locales", fallback = "en");

mod app;
mod constants;
mod platform;
mod runtime_check;
mod state;
mod theme;
mod ui;
mod updater;
mod views;

use app::MediaDedupApp;
use constants::{WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH};
use gpui_kit::*;

fn main() {
    tracing_subscriber::fmt::init();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let bounds = Bounds::centered(
                None,
                size(px(WINDOW_DEFAULT_WIDTH), px(WINDOW_DEFAULT_HEIGHT)),
                cx,
            );

            #[cfg(target_os = "windows")]
            let window_background = WindowBackgroundAppearance::MicaBackdrop;
            #[cfg(not(target_os = "windows"))]
            let window_background = WindowBackgroundAppearance::Opaque;

            drop(gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(960.0), px(640.0))),
                    window_background,
                    ..gpui_kit::component::TitleBar::window_options()
                },
                cx,
                |window, cx| {
                    window.set_window_title("MediaDedup");
                    let settings = state::load_settings();
                    let mode = match settings.theme {
                        state::ThemeMode::Dark => gpui_kit::component::ThemeMode::Dark,
                        state::ThemeMode::Light => gpui_kit::component::ThemeMode::Light,
                    };
                    gpui_kit::component::Theme::change(mode, Some(window), cx);
                    cx.new(|cx| MediaDedupApp::new(window, cx))
                },
            ));
        });
}
