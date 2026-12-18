mod file_pick;
mod workspace;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;
use tracing_subscriber::EnvFilter;
use ui_shell::APP_NAME;

use crate::workspace::StudioApp;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("scidata_studio=info".parse().unwrap()),
        )
        .init();

    application()
        .with_assets(assets::Assets)
        .run(|cx| {
            init(cx);
            // Default: follow system light/dark appearance.
            Theme::sync_system_appearance(None, cx);

            // TitleBar owns dragging / double-click zoom. On Linux Wayland the
            // compositor often cannot offer a server titlebar, so without this
            // the window has no place to drag.
            let mut options = TitleBar::window_options();
            options.window_bounds = Some(WindowBounds::centered(
                None,
                size(px(1440.), px(900.)),
                cx,
            ));
            options.titlebar = Some(TitlebarOptions {
                title: Some(APP_NAME.into()),
                ..TitleBar::title_bar_options()
            });
            #[cfg(target_os = "linux")]
            {
                options.window_decorations = Some(WindowDecorations::Client);
            }

            open_window(options, cx, |window, cx| {
                // Prefer window appearance when available (more reliable on Linux).
                Theme::sync_system_appearance(Some(window), cx);
                let _ = ThemeMode::from(window.appearance());
                cx.new(|cx| StudioApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
