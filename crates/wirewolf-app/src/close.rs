//! What closing the window does: it hides, and monitoring continues.
//!
//! The first time, a sheet says so and offers to quit instead. It's a dialog rather than a
//! notification because notifications can be off or silenced, and the status item alone isn't
//! enough: macOS hides status items that don't fit beside the notch.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

const TITLE: &str = "Wirewolf is still monitoring";
const MESSAGE: &str = "Closing the window doesn't stop it. To open the window again, click Wirewolf in the Dock or the menu bar. To stop monitoring, quit with ⌘Q.";

/// Whether the user has seen the sheet: an empty file in the data directory once they have.
pub struct Notice {
    seen: PathBuf,
    /// The demo has nothing to keep monitoring, and shares the real app's data directory.
    demo: bool,
    showing: AtomicBool,
}

impl Notice {
    pub fn new(data: &std::path::Path, demo: bool) -> Self {
        Self { seen: data.join("close-notice-seen"), demo, showing: AtomicBool::new(false) }
    }

    fn due(&self) -> bool {
        !self.demo && !self.seen.exists()
    }

    fn mark_seen(&self) {
        if let Err(e) = std::fs::write(&self.seen, "") {
            tracing::warn!("couldn't record that the close notice was shown: {e}");
        }
    }
}

/// Hides the window, after the sheet if this is the first time.
pub fn requested(app: &AppHandle) {
    let Some(window) = app.get_webview_window(crate::WINDOW) else { return };
    let notice = app.state::<Notice>();
    if !notice.due() {
        let _ = window.hide();
        return;
    }
    // ⌘W still arrives while the sheet is up; one is enough.
    if notice.showing.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    app.dialog()
        .message(MESSAGE)
        .title(TITLE)
        .buttons(MessageDialogButtons::OkCancelCustom("Keep Monitoring".into(), "Quit Wirewolf".into()))
        .parent(&window)
        .show(move |keep| {
            let notice = app.state::<Notice>();
            notice.mark_seen();
            notice.showing.store(false, Ordering::SeqCst);
            if keep {
                let _ = window.hide();
            } else {
                app.exit(0);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_once_and_never_in_the_demo() {
        let dir = std::env::temp_dir().join(format!("wirewolf-app-close-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!Notice::new(&dir, true).due());
        let notice = Notice::new(&dir, false);
        assert!(notice.due());
        notice.mark_seen();
        assert!(!notice.due());
        // The next launch.
        assert!(!Notice::new(&dir, false).due());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
