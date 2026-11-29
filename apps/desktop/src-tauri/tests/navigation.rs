//! The navigation guard (ADR 0007): the webview loads only the app's own
//! pages, and the dev server's in a debug build. A link to anywhere else,
//! such as one WebKit's context menu would open in place, is refused, and an
//! http, https, or mailto one goes to the default app instead.

use ornotes_desktop::navigation::{Decision, decide};
use tauri::Url;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

fn dev() -> Url {
    url("http://localhost:5173")
}

mod given_the_app_s_own_pages {
    use super::*;

    #[test]
    fn then_tauri_localhost_loads() {
        assert_eq!(
            decide(&url("tauri://localhost/w/or-notes/list"), None),
            Decision::Load
        );
    }

    #[test]
    fn then_http_tauri_localhost_loads() {
        assert_eq!(
            decide(&url("http://tauri.localhost/waiting"), None),
            Decision::Load
        );
    }
}

mod given_the_dev_server {
    use super::*;

    #[test]
    fn then_it_loads_when_it_is_the_dev_url() {
        assert_eq!(
            decide(&url("http://localhost:5173/w/x"), Some(&dev())),
            Decision::Load
        );
    }

    #[test]
    fn then_another_port_on_localhost_does_not_load() {
        assert_eq!(
            decide(&url("http://localhost:8080/"), Some(&dev())),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_it_does_not_load_without_a_dev_url() {
        assert_eq!(
            decide(&url("http://localhost:5173/"), None),
            Decision::OpenElsewhere
        );
    }
}

mod given_a_link_off_the_app {
    use super::*;

    #[test]
    fn then_an_https_page_opens_in_the_browser_instead() {
        assert_eq!(
            decide(&url("https://example.com/docs"), None),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_a_mailto_link_opens_in_the_mail_app_instead() {
        assert_eq!(
            decide(&url("mailto:someone@example.com"), None),
            Decision::OpenElsewhere
        );
    }

    #[test]
    fn then_a_file_url_is_refused() {
        assert_eq!(decide(&url("file:///etc/passwd"), None), Decision::Refuse);
    }

    #[test]
    fn then_a_data_url_is_refused() {
        assert_eq!(decide(&url("data:text/html,hi"), None), Decision::Refuse);
    }
}
