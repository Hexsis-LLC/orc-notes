//! The tray icon on Linux and the menu bar item on macOS (release-arch-linux
//! FR-019, ADR 0014; close-to-menu-bar FR-006), where the window comes back
//! when closing it kept Orc Notes running (`close.rs`). Both have a menu with
//! Show and Quit.
//!
//! On Linux the app shows a tray icon through Tauri's tray support, which
//! Omarchy's bar shows over the StatusNotifierItem protocol, and the window
//! can be kept running only while a StatusNotifierItem host is registered on
//! the session bus. A click on the icon shows the window, and its menu, which
//! the bar opens on a right click, has Show and Quit. The tray speaks
//! StatusNotifierItem itself, through Tauri's `linux-ksni` feature, which
//! delivers clicks; libappindicator's tray, Tauri's default on Linux, sends
//! the app none.
//!
//! On macOS the menu bar item shows a template image of the mark, which
//! macOS draws in the menu bar's own colour, and a click opens its menu, as
//! macOS menu bar items do.

/// Whether a tray click shows the window: a left click, once released. The
/// bar's left click activates the StatusNotifierItem, which arrives as a
/// left click released; the bar's right click opens the menu itself.
#[cfg(target_os = "linux")]
pub fn click_shows_window(
    button: tauri::tray::MouseButton,
    state: tauri::tray::MouseButtonState,
) -> bool {
    button == tauri::tray::MouseButton::Left && state == tauri::tray::MouseButtonState::Up
}

/// The tray item's title (desktop-layout-linux FR-023). A StatusNotifierItem
/// host names the item by it, in its tooltip and its list of items; with no
/// title, bars fall back to the item's ID, `main`.
pub const TITLE: &str = orcnotes_core::names::PRODUCT;

/// The tray's icon: the app's 256 px image, decoded when the app builds
/// (desktop-layout-linux FR-024). `tray-icon`'s StatusNotifierItem backend
/// sends one image and names theme icons only from a fixed set, which has no
/// app icon, so a large image is how bars get a sharp one: they scale it down
/// to their size, where the 32 px window icon had to be scaled up.
pub const ICON: tauri::image::Image<'static> = tauri::include_image!("./icons/128x128@2x.png");

/// The menu bar item's image on macOS: the mark as a template, 36 px tall
/// for the menu bar's 18 pt at 2× (close-to-menu-bar FR-006), from
/// `docs/design/brand/menu-bar.svg`. macOS uses only its alpha.
pub const MENU_BAR_ICON: tauri::image::Image<'static> =
    tauri::include_image!("./icons/menu-bar-template.png");

/// The ID of the menu bar item or the tray icon, which the close handler
/// looks for before it keeps the app running.
pub const ID: &str = "main";

/// The tray menu's Show item's ID.
pub const SHOW: &str = "tray-show";
/// The tray menu's Quit item's ID.
pub const QUIT: &str = "tray-quit";
/// The tray's menu, in order: each item's ID and label.
pub const MENU: [(&str, &str); 2] = [(SHOW, "Show Orc Notes"), (QUIT, "Quit Orc Notes")];

/// How long closing the window waits for the session bus to say whether a
/// tray host is registered, before it counts as none. The window waits on
/// it, so a bar that never answers must not freeze it.
pub const HOST_CHECK_LIMIT: std::time::Duration = std::time::Duration::from_millis(500);

/// `ask`'s answer when it comes within `limit`, and false otherwise. `ask`
/// runs on a thread of its own, which a late answer is left to finish.
pub fn answer_within(
    limit: std::time::Duration,
    ask: impl FnOnce() -> bool + Send + 'static,
) -> bool {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(ask());
    });
    receiver.recv_timeout(limit).unwrap_or(false)
}

/// Whether a StatusNotifierItem host is registered on the session bus, as
/// the `org.kde.StatusNotifierWatcher` says: false without a session bus, a
/// watcher, or an answer within [`HOST_CHECK_LIMIT`]. It asks on a thread of
/// its own, because zbus's blocking calls start their own runtime, and the
/// call itself gives up at the same limit.
#[cfg(target_os = "linux")]
pub fn host_registered() -> bool {
    answer_within(HOST_CHECK_LIMIT, || {
        let Ok(builder) = zbus::blocking::connection::Builder::session() else {
            return false;
        };
        let Ok(connection) = builder.method_timeout(HOST_CHECK_LIMIT).build() else {
            return false;
        };
        let Ok(proxy) = zbus::blocking::Proxy::new(
            &connection,
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
        ) else {
            return false;
        };
        proxy
            .get_property::<bool>("IsStatusNotifierHostRegistered")
            .unwrap_or(false)
    })
}

/// No tray off Linux, so no host is looked for.
#[cfg(not(target_os = "linux"))]
pub fn host_registered() -> bool {
    false
}

/// Adds the tray icon on Linux, or the menu bar item on macOS, with the
/// Show and Quit menu.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn build<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};
    use tauri::tray::TrayIconBuilder;
    let mut menu = MenuBuilder::new(app);
    for (id, label) in MENU {
        menu = menu.item(&MenuItemBuilder::with_id(id, label).build(app)?);
    }
    let tray = TrayIconBuilder::with_id(ID)
        .menu(&menu.build()?)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => crate::deep_link::show_main(app),
            QUIT => app.exit(0),
            _ => {}
        });
    // A macOS menu bar item shows its title as text beside the image, so it
    // names itself by its tooltip there, and a click opens its menu.
    #[cfg(target_os = "macos")]
    let tray = tray
        .icon_templated(MENU_BAR_ICON)
        .tooltip(TITLE)
        .show_menu_on_left_click(true);
    // The StatusNotifierItem's tooltip takes the title as its heading and
    // the builder's tooltip as its text, so the title alone names it once.
    #[cfg(target_os = "linux")]
    let tray = tray
        .title(TITLE)
        .icon(ICON)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
                && click_shows_window(button, button_state)
            {
                crate::applog::line("tray icon clicked; showing the window");
                crate::deep_link::show_main(tray.app_handle());
            }
        });
    tray.build(app)?;
    Ok(())
}
