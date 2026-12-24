//! Tells the window manager that the extension is about to open its window.
//!
//! Browser windows get their title only after they have opened, which is too late
//! for rules that decide how a window opens. So the helper first writes the time, in
//! milliseconds, to a file. `contrib/hyprland.lua` reads it.
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn announce() {
    let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        // Without it the window still works, so a failure does not matter.
        let _ = std::fs::write(
            Path::new(&folder).join("passkey-qr-window"),
            now.as_millis().to_string(),
        );
    }
}
