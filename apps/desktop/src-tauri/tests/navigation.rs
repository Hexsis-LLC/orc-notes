//! The navigation guard (ADR 0007): the webview loads only the app's own
//! pages, and the dev server's in a debug build. A link to anywhere else,
//! such as one WebKit's context menu would open in place, is refused, and an
//! http, https, or mailto one goes to the default app instead.

use orcnotes_desktop::navigation::{Decision, app_url, decide};
use tauri::Url;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn dev() -> Url {
    url("http://localhost:5173")
}

/// The app's origin on macOS and Linux.
fn mac() -> Url {
    url("tauri://localhost")
}

/// The app's origin on Windows and Android.
fn windows() -> Url {
    url("http://tauri.localhost")
}

mod given_the_app_s_own_pages {
    use super::*;

    #[test]
    fn then_tauri_localhost_loads() {
        assert_eq!(
            decide(&url("tauri://localhost/w/orc-notes/list"), &mac(), None),
            Decision::Load
        );
    }

    #[test]
    fn then_http_tauri_localhost_loads_where_it_is_the_app_s_origin() {
        assert_eq!(
            decide(&url("http://tauri.localhost/waiting"), &windows(), None),
            Decision::Load
        );
    }
}

mod given_another_platform_s_origin {
    use super::*;

    #[test]
    fn then_http_tauri_localhost_does_not_load_on_macos() {
        assert_ne!(
            decide(&url("http://tauri.localhost/waiting"), &mac(), None),
            Decision::Load
        );
    }

    #[test]
    fn then_tauri_localhost_on_another_port_does_not_load() {
        assert_ne!(
            decide(&url("http://tauri.localhost:8080/"), &windows(), None),
            Decision::Load
        );
    }
}

mod given_this_build {
    use super::*;

    #[test]
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn then_the_app_s_origin_is_tauri_localhost() {
        assert_eq!(app_url(), mac());
    }

    #[test]
    #[cfg(windows)]
    fn then_the_app_s_origin_is_http_tauri_localhost() {
        assert_eq!(app_url(), windows());
    }
}

mod given_the_dev_server {
    use super::*;

    #[test]
    fn then_it_loads_when_it_is_the_dev_url() {
        assert_eq!(
            decide(&url("http://localhost:5173/w/x"), &mac(), Some(&dev())),
            Decision::Load
        );
    }

    #[test]
    fn then_another_port_on_localhost_does_not_load() {
        assert_eq!(
            decide(&url("http://localhost:8080/"), &mac(), Some(&dev())),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_it_does_not_load_without_a_dev_url() {
        assert_eq!(
            decide(&url("http://localhost:5173/"), &mac(), None),
            Decision::OpenElsewhere
        );
    }
}

mod given_a_link_off_the_app {
    use super::*;

    #[test]
    fn then_an_https_page_opens_in_the_browser_instead() {
        assert_eq!(
            decide(&url("https://example.com/docs"), &mac(), None),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_a_mailto_link_opens_in_the_mail_app_instead() {
        assert_eq!(
            decide(&url("mailto:someone@example.com"), &mac(), None),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_a_file_url_is_refused() {
        assert_eq!(
            decide(&url("file:///etc/passwd"), &mac(), None),
            Decision::Refuse
        );
    }

    #[test]
    fn then_a_data_url_is_refused() {
        assert_eq!(
            decide(&url("data:text/html,hi"), &mac(), None),
            Decision::Refuse
        );
    }
}
