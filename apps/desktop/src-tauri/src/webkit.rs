//! WebKitGTK settings the app makes for itself on Linux (ADR 0014). WebKitGTK's
//! DMABUF renderer crashes the window on some graphics setups: on the owner's
//! machine, where NVIDIA drives the display, the window maps, then the app
//! exits with Wayland Error 71. So the app turns that renderer off, unless
//! the person has set the variable themselves, whose value it keeps, even `0`.

use std::ffi::OsStr;

/// WebKitGTK's variable that turns its DMABUF renderer off.
pub const DMABUF_RENDERER: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

/// The value the app sets [`DMABUF_RENDERER`] to, given its value now: `1`
/// when it's unset, and nothing when the person set it, to any value.
pub fn dmabuf_default(current: Option<&OsStr>) -> Option<&'static str> {
    current.is_none().then_some("1")
}
