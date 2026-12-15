mod file_pick;
mod workspace;

use gpui_kit::component::{Theme, ThemeMode};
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

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(1440.), px(900.)),
                    cx,
                )),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_NAME.into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            };

            open_window(options, cx, |window, cx| {
                // Prefer window appearance when available (more reliable on Linux).
                Theme::sync_system_appearance(Some(window), cx);
                let _ = ThemeMode::from(window.appearance());
                cx.new(|cx| StudioApp::new(window, cx))
            })
            .detach_and_log_err(cx);
        });
}
