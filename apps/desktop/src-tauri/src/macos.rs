//! The macOS window chrome (desktop-app decision "Hide the desktop app's title
//! bar and put the traffic lights in the app"): a unified title bar and
//! toolbar, as Finder, Notes, and Mail have, so macOS itself places and
//! vertically centres the window controls in the standard 52 pt band. The
//! toolbar is empty; the app draws its own toolbar in that band, beneath it.
//!
//! It also turns on the trackpad's two-finger swipe back and forward in the
//! webview (FR-038), which Tauri doesn't expose.
//!
//! AppKit is reached through the window's raw `NSWindow` handle, which needs
//! `unsafe`. This is the only module of the crate that allows it.
#![allow(unsafe_code)]

use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSToolbar, NSToolbarDisplayMode, NSWindow, NSWindowStyleMask, NSWindowTitleVisibility,
    NSWindowToolbarStyle,
};
use objc2_foundation::NSString;
use tauri::{Runtime, WebviewWindow};

/// The height of the unified title bar and toolbar band, in points: the
/// system's, which the app's own toolbar and the sidebar's top band match.
pub const BAND: f64 = 52.0;

/// The window's `NSWindow`, borrowed for the duration of `f`, on the main
/// thread.
fn with_ns_window<R: Runtime, T>(
    window: &WebviewWindow<R>,
    f: impl FnOnce(&NSWindow, MainThreadMarker) -> T,
) -> tauri::Result<Option<T>> {
    let Some(mtm) = MainThreadMarker::new() else {
        return Ok(None);
    };
    let pointer = window.ns_window()?.cast::<NSWindow>();
    // SAFETY: Tauri returns the live `NSWindow` behind this window, which it
    // keeps alive while the window exists, and we're on the main thread, where
    // AppKit requires every use of it. The reference doesn't outlive `f`.
    let Some(ns_window) = (unsafe { pointer.as_ref() }) else {
        return Ok(None);
    };
    Ok(Some(f(ns_window, mtm)))
}

/// Lets a two-finger swipe on the trackpad go back and forward through the
/// webview's history, as in Safari: WebKit's own gesture, which pops the
/// app's history like ⌘[ and ⌘]. A page that takes the wheel itself, such
/// as the map's canvas, keeps it for panning.
pub fn allow_swipe_navigation<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    window.with_webview(|webview| {
        let pointer = webview.inner().cast::<AnyObject>();
        // SAFETY: on macOS `inner` is the live `WKWebView` behind this window,
        // and `with_webview` runs this on the main thread, where WebKit
        // requires it. `setAllowsBackForwardNavigationGestures:` takes a BOOL
        // and returns nothing.
        if let Some(wk_webview) = unsafe { pointer.as_ref() } {
            let _: () =
                unsafe { msg_send![wk_webview, setAllowsBackForwardNavigationGestures: true] };
        }
    })
}

/// Gives the window a unified title bar and toolbar with the title hidden
/// and the content under it, so macOS places the traffic lights.
pub fn unify_toolbar<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<()> {
    with_ns_window(window, |ns_window, mtm| {
        let toolbar = NSToolbar::initWithIdentifier(
            NSToolbar::alloc(mtm),
            &NSString::from_str("orcnotes-main"),
        );
        // Icon-only, as Finder's: the unified band is then the standard 52 pt;
        // with labels it grows taller.
        toolbar.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        toolbar.setAllowsUserCustomization(false);
        ns_window.setToolbar(Some(&toolbar));
        ns_window.setToolbarStyle(NSWindowToolbarStyle::Unified);
        ns_window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        ns_window.setTitlebarAppearsTransparent(true);
        ns_window.setStyleMask(ns_window.styleMask() | NSWindowStyleMask::FullSizeContentView);
    })?;
    Ok(())
}

/// What the debug check measures of the chrome, in points from the window's
/// top-left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Chrome {
    /// The band's height: the title bar and toolbar above the content.
    pub band: f64,
    /// Each standard button's left edge and vertical centre: close,
    /// minimise, zoom.
    pub buttons: Vec<(f64, f64)>,
    /// The class of the view a click lands on in the band, right of the
    /// lights, where the app's own toolbar buttons are.
    pub band_click_lands_on: String,
}

impl Chrome {
    /// Whether every standard button's vertical centre is the band's centre,
    /// within 1 pt, as macOS centres them in a unified toolbar.
    pub fn centred(&self) -> bool {
        !self.buttons.is_empty()
            && self
                .buttons
                .iter()
                .all(|(_, centre)| (centre - self.band / 2.0).abs() <= 1.0)
    }
}

/// Measures the chrome as AppKit laid it out (debug builds only).
#[cfg(debug_assertions)]
pub fn measure<R: Runtime>(window: &WebviewWindow<R>) -> tauri::Result<Option<Chrome>> {
    use objc2::runtime::AnyObject;
    use objc2_app_kit::NSWindowButton;
    use objc2_foundation::NSPoint;

    with_ns_window(window, |ns_window, _| {
        let frame = ns_window.frame();
        let height = frame.size.height;
        let content = ns_window.contentLayoutRect();
        let band = height - (content.origin.y + content.size.height);
        let buttons = [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ]
        .into_iter()
        .filter_map(|kind| ns_window.standardWindowButton(kind))
        .map(|button| {
            // SAFETY: a standard window button always sits in a superview
            // while the window exists; AppKit returns it retained.
            let rect = match unsafe { button.superview() } {
                Some(parent) => parent.convertRect_toView(button.frame(), None),
                None => button.frame(),
            };
            let centre_from_top = height - (rect.origin.y + rect.size.height / 2.0);
            (rect.origin.x, centre_from_top)
        })
        .collect();
        let band_click_lands_on = ns_window
            .contentView()
            // SAFETY: the content view's superview is the window's frame view.
            .and_then(|view| unsafe { view.superview() })
            .and_then(|frame_view| {
                frame_view.hitTest(NSPoint::new(frame.size.width - 80.0, height - band / 2.0))
            })
            .map(|view| {
                let object: &AnyObject = &view;
                object.class().name().to_string_lossy().into_owned()
            })
            .unwrap_or_default();
        Chrome {
            band,
            buttons,
            band_click_lands_on,
        }
    })
}
