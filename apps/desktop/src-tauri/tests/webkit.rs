//! On Linux the app turns off WebKitGTK's DMABUF renderer for itself, which
//! crashes the window on some graphics setups (on the owner's machine, with
//! NVIDIA driving the display: Wayland Error 71). It sets
//! `WEBKIT_DISABLE_DMABUF_RENDERER=1` before GTK or WebKit start, unless the
//! person has set it, whose value, even `0`, it keeps (release-arch-linux,
//! ADR 0014). The decision is a pure function, so no test changes this
//! process's environment.

use orcnotes_desktop::webkit::{DMABUF_RENDERER, dmabuf_default};
use std::ffi::OsStr;

#[test]
fn given_the_variable_unset_when_the_app_starts_then_it_sets_it_to_1() {
    assert_eq!(dmabuf_default(None), Some("1"));
}

#[test]
fn given_the_person_set_it_to_0_when_the_app_starts_then_it_keeps_their_value() {
    assert_eq!(dmabuf_default(Some(OsStr::new("0"))), None);
}

#[test]
fn given_the_person_set_it_empty_when_the_app_starts_then_it_keeps_their_value() {
    assert_eq!(dmabuf_default(Some(OsStr::new(""))), None);
}

#[test]
fn given_the_variable_s_name_then_it_is_webkit_s() {
    assert_eq!(DMABUF_RENDERER, "WEBKIT_DISABLE_DMABUF_RENDERER");
}

// It is set first thing in main, before the app's run() starts any thread,
// because setting a variable isn't thread-safe.
#[test]
fn given_main_then_it_sets_the_variable_before_the_app_runs() {
    let main = include_str!("../src/main.rs");
    let set = main.find("std::env::set_var(DMABUF_RENDERER");
    let run = main.find("orcnotes_desktop::run()");
    assert!(
        matches!((set, run), (Some(set), Some(run)) if set < run),
        "{main}"
    );
}
