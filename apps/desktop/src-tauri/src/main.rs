// A release build on Windows opens no console window beside the app's.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    // WebKitGTK's DMABUF renderer crashes the window on some graphics setups,
    // so on Linux the app turns it off unless the person set the variable
    // (src/webkit.rs, ADR 0014). This comes first, before `run` starts any
    // thread, because setting a variable isn't thread-safe.
    #[cfg(target_os = "linux")]
    {
        use orcnotes_desktop::webkit::{DMABUF_RENDERER, dmabuf_default};
        if let Some(value) = dmabuf_default(std::env::var_os(DMABUF_RENDERER).as_deref()) {
            // SAFETY: no other thread exists yet, so nothing reads or writes
            // the environment while it changes.
            #[allow(unsafe_code)]
            unsafe {
                std::env::set_var(DMABUF_RENDERER, value)
            };
        }
        // GTK takes the window's Wayland app ID from the program name, so it
        // matches the desktop file (src/app_id.rs).
        glib::set_prgname(Some(orcnotes_desktop::app_id::APP_ID));
    }
    // The installer and the uninstaller run the app for one step on PATH,
    // which opens no window and reads no data (nsis/hooks.nsh, ADR 0032).
    #[cfg(windows)]
    if let Some(step) = orcnotes_desktop::user_path::Step::from_args(std::env::args_os()) {
        std::process::exit(orcnotes_desktop::user_path::take(step));
    }
    orcnotes_desktop::run();
}
