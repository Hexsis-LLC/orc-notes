//! The navigation guard (ADR 0007): the webview loads only the app's own
//! pages, from this platform's own origin and no other port, and the dev
//! server's in a debug build. The CSP doesn't restrict
//! top-level navigation, and WebKit's context menu on a link ("Open Link")
//! would load it in place, so every navigation passes through here: an
//! http, https, or mailto address opens in the default app instead, as the
//! app's own link handler does, and anything else is refused.

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime, Url};
use tauri_plugin_opener::OpenerExt;

/// What to do with a navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// One of the app's own pages: load it.
    Load,
    /// A web or mail address: refuse it here and open it in the default app.
    OpenElsewhere,
    /// Anything else: refuse it.
    Refuse,
}

/// The origin the app's own pages are served from on this platform:
/// `tauri://localhost` on macOS, iOS, and Linux, and `http://tauri.localhost`
/// on Windows and Android, where the app doesn't turn on `useHttpsScheme`.
pub fn app_url() -> Url {
    let text = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    Url::parse(text).expect("the app's origin is a valid URL")
}

/// Whether `a` and `b` have the same scheme, host, and port. `Url::origin`
/// can't compare `tauri:` URLs, whose origins are opaque.
fn same_origin(a: &Url, b: &Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

/// Decides a navigation to `url`, given the app's origin on this platform
/// ([`app_url`]) and the dev server's address in a debug build.
pub fn decide(url: &Url, app: &Url, dev_url: Option<&Url>) -> Decision {
    let own = same_origin(url, app);
    let dev = dev_url.is_some_and(|dev| same_origin(url, dev));
    if own || dev {
        Decision::Load
    } else if matches!(url.scheme(), "http" | "https" | "mailto") {
        Decision::OpenElsewhere
    } else {
        Decision::Refuse
    }
}

/// The plugin that applies [`decide`] to every navigation of the webview.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("navigation-guard")
        .on_navigation(|webview, url| {
            let dev_url = if cfg!(debug_assertions) {
                webview.config().build.dev_url.clone()
            } else {
                None
            };
            match decide(url, &app_url(), dev_url.as_ref()) {
                Decision::Load => true,
                Decision::OpenElsewhere => {
                    let _ = webview
                        .app_handle()
                        .opener()
                        .open_url(url.as_str(), None::<&str>);
                    false
                }
                Decision::Refuse => false,
            }
        })
        .build()
}
