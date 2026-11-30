//! The app menu (FR-020, FR-027, FR-036): About, Settings, Open reference,
//! Copy link, Refresh, and Quit, plus the standard Edit and Window items macOS expects. A menu
//! shortcut takes its key before the webview sees it, so the items the front
//! end acts on reach it as events: `refresh` for Refresh, and `menu` with
//! the item for the others.

use serde::Serialize;
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Runtime};

/// Whether the app builds its menu: on macOS, its app menu in the menu bar.
/// Linux shows a window's menu as a bar inside the window, so it builds none,
/// and the front end takes each item's shortcut (release-arch-linux FR-008).
pub const APP_MENU: bool = cfg!(target_os = "macos");

/// The menu items the front end acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Item {
    About,
    Settings,
    OpenReference,
    CopyLink,
    Refresh,
}

impl Item {
    pub const ALL: [Item; 5] = [
        Item::About,
        Item::Settings,
        Item::OpenReference,
        Item::CopyLink,
        Item::Refresh,
    ];

    /// The menu item's ID.
    pub fn id(self) -> &'static str {
        match self {
            Item::About => "about",
            Item::Settings => "settings",
            Item::OpenReference => "open-reference",
            Item::CopyLink => "copy-link",
            Item::Refresh => "refresh",
        }
    }

    /// The item a menu ID names, if it's one the front end acts on.
    pub fn from_id(id: &str) -> Option<Item> {
        Item::ALL.into_iter().find(|item| item.id() == id)
    }
}

/// `menu`'s payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MenuEvent {
    pub item: Item,
}

/// The event and payload a chosen item sends to the front end: Refresh
/// re-reads instead of reloading the webview (FR-027).
pub fn event_for(item: Item) -> (&'static str, Option<MenuEvent>) {
    match item {
        Item::Refresh => ("refresh", None),
        other => ("menu", Some(MenuEvent { item: other })),
    }
}

/// Sends a chosen item's event to the front end.
pub fn handle<R: Runtime>(app: &AppHandle<R>, id: &str) {
    let Some(item) = Item::from_id(id) else {
        return;
    };
    crate::deep_link::show_main(app);
    let _ = match event_for(item) {
        (name, Some(payload)) => app.emit(name, payload),
        (name, None) => app.emit(name, ()),
    };
}

/// Builds the app menu.
pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let about = MenuItemBuilder::with_id(Item::About.id(), "About Orc Notes").build(app)?;
    let settings = MenuItemBuilder::with_id(Item::Settings.id(), "Settings…")
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let open = MenuItemBuilder::with_id(Item::OpenReference.id(), "Open Reference…")
        .accelerator("CmdOrCtrl+L")
        .build(app)?;
    let copy_link = MenuItemBuilder::with_id(Item::CopyLink.id(), "Copy Link")
        .accelerator("CmdOrCtrl+Shift+C")
        .build(app)?;
    let refresh = MenuItemBuilder::with_id(Item::Refresh.id(), "Refresh")
        .accelerator("CmdOrCtrl+R")
        .build(app)?;
    let app_menu = SubmenuBuilder::new(app, orcnotes_core::names::PRODUCT)
        .item(&about)
        .separator()
        .item(&settings)
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let file = SubmenuBuilder::new(app, "File")
        .item(&open)
        .item(&copy_link)
        .separator()
        .close_window()
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View").item(&refresh).build()?;
    let window = SubmenuBuilder::new(app, "Window").minimize().build()?;
    MenuBuilder::new(app)
        .items(&[&app_menu, &file, &edit, &view, &window])
        .build()
}
