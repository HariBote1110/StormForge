use std::path::Path;

use slint::winit_030::{winit, EventResult, WinitWindowAccessor};
use slint::ComponentHandle;

use crate::jobs::add_mod_file;
use crate::model::refresh;
use crate::platform::{launch_game, validate_game_files};
use crate::window_state::save_window_state;
use crate::MainWindow;

pub fn register(window: &MainWindow, store_path: &Path) {
    // Persist window geometry when the user closes the window.
    {
        let window_weak = window.as_weak();
        window.window().on_close_requested(move || {
            if let Some(window) = window_weak.upgrade() {
                save_window_state(&window);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    // OS file drag-and-drop: Slint has no stable API for this yet, so hook the raw
    // winit window events (unstable-winit-030 feature). Hovering shows an overlay;
    // dropped .slp/.zip files are added sequentially, one status line each.
    {
        let store_path = store_path.to_path_buf();
        let window_weak = window.as_weak();
        window.window().on_winit_window_event(move |_, event| {
            let Some(window) = window_weak.upgrade() else { return EventResult::Propagate };
            match event {
                winit::event::WindowEvent::HoveredFile(_) => window.set_drop_hint(true),
                winit::event::WindowEvent::HoveredFileCancelled => window.set_drop_hint(false),
                winit::event::WindowEvent::DroppedFile(path) => {
                    window.set_drop_hint(false);
                    match add_mod_file(&store_path, path) {
                        Ok(msg) => window.set_status_text(msg.into()),
                        Err(err) => window.set_status_text(format!("Drop failed: {err}").into()),
                    }
                    refresh(&window, &store_path);
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    {
        let window_weak = window.as_weak();
        window.on_launch_game(move || {
            let Some(window) = window_weak.upgrade() else { return };
            if let Err(err) = launch_game() {
                window.set_status_text(format!("Failed to launch game: {err}").into());
            }
        });
    }

    {
        let window_weak = window.as_weak();
        window.on_validate_game_files(move || {
            let Some(window) = window_weak.upgrade() else { return };
            match validate_game_files() {
                Ok(()) => window.set_status_text(
                    "Steam is verifying the game files. When it finishes, use \"Update Vanilla ROM Backup\" and Apply again."
                        .into(),
                ),
                Err(err) => window.set_status_text(format!("Failed to open Steam: {err}").into()),
            }
        });
    }
}
