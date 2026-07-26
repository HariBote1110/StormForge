// Window-geometry persistence: save/restore position and size across launches.

use std::path::PathBuf;

use slint::ComponentHandle;

use crate::MainWindow;

/// Where the Rust app remembers its window geometry (deliberately outside the shared
/// Electron store.json — this is per-app UI state, not shared data).
pub fn window_state_path() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("StormForge").join("window_state.json"))
}

pub fn restore_window_state(window: &MainWindow) {
    let Some(path) = window_state_path() else { return };
    let Ok(contents) = std::fs::read_to_string(&path) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&contents) else { return };
    let (Some(w), Some(h)) = (v["width"].as_u64(), v["height"].as_u64()) else { return };
    window.window().set_size(slint::PhysicalSize::new(w as u32, h as u32));
    if let (Some(x), Some(y)) = (v["x"].as_i64(), v["y"].as_i64()) {
        window.window().set_position(slint::PhysicalPosition::new(x as i32, y as i32));
    }
}

pub fn save_window_state(window: &MainWindow) {
    let Some(path) = window_state_path() else { return };
    let position = window.window().position();
    let size = window.window().size();
    let v = serde_json::json!({
        "x": position.x, "y": position.y,
        "width": size.width, "height": size.height,
    });
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, v.to_string());
}
