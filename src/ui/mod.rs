//! GPUI front end.
//!
//! One window: a sidebar switches between pages (Theatre, Charts, Live,
//! Library, Rankings, Settings) that all read one [`state::AppState`].

mod anim;
mod axis;
mod capture;
mod chart;
mod dialogs;
mod icons;
mod pages;
mod shell;
mod state;
mod text_input;
mod theme;
mod widgets;

use std::path::PathBuf;

use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

/// Starts the GUI and blocks until it closes. `initial_files` are preloaded
/// as Data File 1 / 2.
pub fn run(initial_files: Vec<PathBuf>) -> Result<(), String> {
    Application::new()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            text_input::bind_keys(cx);
            let state = cx.new(|cx| state::AppState::new(initial_files, cx));
            let bounds = Bounds::centered(None, size(px(1320.), px(880.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("HOI4 IC Graphs".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                window_min_size: Some(size(px(1060.), px(680.))),
                app_id: Some("hoi4-ic-graphs".into()),
                ..Default::default()
            };
            if let Err(err) = cx.open_window(options, |window, cx| {
                cx.new(|cx| shell::Shell::new(state, window, cx))
            }) {
                log::error!("Could not open the main window: {err}");
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}
