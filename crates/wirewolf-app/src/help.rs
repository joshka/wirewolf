//! The help window: the dashboard's documentation in a narrow window of its own, so it can be read
//! beside the page it explains. Help → Wirewolf Help and the dashboard's help links all open the
//! same one.

use tauri::{AppHandle, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

/// The label of the help window.
const WINDOW: &str = "help";

const WIDTH: f64 = 480.0;
const HEIGHT: f64 = 720.0;
/// The space between the two windows, when there's room for them side by side.
const GAP: f64 = 12.0;

/// Where the dashboard is served, for opening more windows on it.
pub struct Dashboard(pub Url);

/// Shows a part of the docs, given as `page#heading` (empty for the first page).
pub fn show(app: &AppHandle, to: &str) -> tauri::Result<()> {
    let base = &app.state::<Dashboard>().0;
    let Some(url) = address(base, to) else {
        tracing::warn!("no help at {to:?}");
        return Ok(());
    };
    // The help window goes wherever the dashboard goes, so a hidden dashboard would hide it too.
    crate::show(app);
    if let Some(window) = app.get_webview_window(WINDOW) {
        window.navigate(url)?;
        window.show()?;
        window.unminimize()?;
        return window.set_focus();
    }
    let origin = base.origin();
    let mut window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::External(url))
        .title("Wirewolf Help")
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(360.0, 400.0)
        // Leaves the dashboard's sidebar out (App.tsx).
        .initialization_script("window.__WIREWOLF_HELP__ = true")
        .on_navigation(move |url| {
            if url.origin() == origin || url.scheme() == "about" {
                return true;
            }
            crate::open_in_browser(url.as_str());
            false
        })
        .on_new_window(|url, _features| {
            crate::open_in_browser(url.as_str());
            tauri::webview::NewWindowResponse::Deny
        });
    // The first time, beside the dashboard. After that the window-state plugin remembers its place.
    if let Some(main) = app.get_webview_window(crate::WINDOW) {
        // A child window stays in front of its parent, so using the dashboard doesn't cover the help.
        window = window.parent(&main)?.theme(main.theme().ok());
        if let Some(monitor) = main.current_monitor()? {
            let scale = monitor.scale_factor();
            let (at, size) = (main.outer_position()?.to_logical::<f64>(scale), main.outer_size()?.to_logical::<f64>(scale));
            let (left, width) = (monitor.position().to_logical::<f64>(scale).x, monitor.size().to_logical::<f64>(scale).width);
            let LogicalPosition { x, y } = LogicalPosition::new(beside(at.x, size.width, left, width), at.y);
            window = window.position(x, y);
        }
    }
    window.build()?;
    Ok(())
}

/// The address of a part of the docs, or `None` if it would be anywhere else.
fn address(base: &Url, to: &str) -> Option<Url> {
    let url = base.join(&format!("/docs/{to}")).ok()?;
    (url.origin() == base.origin() && url.path().starts_with("/docs/")).then_some(url)
}

/// The left edge of the help window: right of the dashboard, else left of it, else over its right
/// side, at the edge of the screen.
fn beside(main: f64, main_width: f64, screen: f64, screen_width: f64) -> f64 {
    let right = main + main_width + GAP;
    let left = main - GAP - WIDTH;
    if right + WIDTH <= screen + screen_width {
        right
    } else if left >= screen {
        left
    } else {
        screen + screen_width - WIDTH
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_stay_in_the_docs() {
        let base = Url::parse("http://127.0.0.1:5000/").unwrap();
        let at = |to| address(&base, to).map(|u| u.to_string());
        assert_eq!(at("").as_deref(), Some("http://127.0.0.1:5000/docs/"));
        assert_eq!(at("verdicts#dns-is-failing").as_deref(), Some("http://127.0.0.1:5000/docs/verdicts#dns-is-failing"));
        assert_eq!(at("../settings"), None);
    }

    #[test]
    fn opens_beside_the_dashboard() {
        // Room on the right, then only on the left, then on neither side.
        assert_eq!(beside(0.0, 1180.0, 0.0, 1920.0), 1192.0);
        assert_eq!(beside(700.0, 1180.0, 0.0, 1920.0), 208.0);
        assert_eq!(beside(166.0, 1180.0, 0.0, 1512.0), 1032.0);
        // A second screen, left of the first.
        assert_eq!(beside(-1900.0, 1180.0, -1920.0, 1920.0), -708.0);
    }
}
