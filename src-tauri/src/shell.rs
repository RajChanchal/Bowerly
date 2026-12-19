//! Native shell around the window: the macOS app menu and the tray icon.
//!
//! Labels come from the UI's own translation files. At start-up the English
//! strings are read from the bundled `en.json`; once the UI has loaded it sends
//! the labels for the chosen language through [`set_shell_labels`] (and again
//! whenever the language changes), so a new language needs no Rust change.

use serde::Deserialize;
use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Emitter, Manager, Runtime};

const TRAY_ID: &str = "main";
/// Event the UI listens to; the payload is a route path.
pub const NAVIGATE_EVENT: &str = "shell://navigate";

const ID_ABOUT: &str = "about";
const ID_SETTINGS: &str = "settings";
const ID_SHOW: &str = "tray-show";
const ID_QUIT: &str = "tray-quit";

/// The `shell` section of `src/locales/<code>.json`, already interpolated.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellLabels {
    pub about: String,
    pub settings: String,
    pub services: String,
    pub hide: String,
    pub hide_others: String,
    pub show_all: String,
    pub quit: String,
    pub edit_menu: String,
    pub undo: String,
    pub redo: String,
    pub cut: String,
    pub copy: String,
    pub paste: String,
    pub select_all: String,
    pub window_menu: String,
    pub minimize: String,
    pub zoom: String,
    pub close_window: String,
    pub show: String,
}

impl ShellLabels {
    /// English labels from the UI's source locale, with `{{appName}}` filled in.
    pub fn english(app_name: &str) -> Self {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../src/locales/en.json"))
            .expect("src/locales/en.json is valid JSON");
        let mut shell = en["shell"].clone();
        if let Some(map) = shell.as_object_mut() {
            for v in map.values_mut() {
                if let Some(s) = v.as_str() {
                    *v = s.replace("{{appName}}", app_name).into();
                }
            }
        }
        serde_json::from_value(shell).expect("en.json has every shell.* label")
    }
}

/// Creates the menu bar (macOS) and the tray icon. Called once from `setup`.
pub fn init<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let labels = ShellLabels::english(&app.package_info().name);
    app.on_menu_event(on_menu_event);
    apply_app_menu(app, &labels)?;
    build_tray(app, &labels)?;
    Ok(())
}

/// Called by the UI with labels in the current language.
#[tauri::command]
pub fn set_shell_labels(app: AppHandle, labels: ShellLabels) -> Result<(), String> {
    apply_app_menu(&app, &labels).map_err(|e| e.to_string())?;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(tray_menu(&app, &labels).map_err(|e| e.to_string())?))
            .map_err(|e| e.to_string())?;
        tray.set_tooltip(Some(&app.package_info().name))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// macOS only: Windows keeps a plain window without a menu bar.
#[cfg(target_os = "macos")]
fn apply_app_menu<R: Runtime>(app: &AppHandle<R>, l: &ShellLabels) -> tauri::Result<()> {
    use tauri::menu::Submenu;
    let sep = || PredefinedMenuItem::separator(app);
    let app_menu = Submenu::with_items(
        app,
        &app.package_info().name,
        true,
        &[
            &MenuItem::with_id(app, ID_ABOUT, &l.about, true, None::<&str>)?,
            &sep()?,
            &MenuItem::with_id(app, ID_SETTINGS, &l.settings, true, Some("CmdOrCtrl+,"))?,
            &sep()?,
            &PredefinedMenuItem::services(app, Some(&l.services))?,
            &sep()?,
            &PredefinedMenuItem::hide(app, Some(&l.hide))?,
            &PredefinedMenuItem::hide_others(app, Some(&l.hide_others))?,
            &PredefinedMenuItem::show_all(app, Some(&l.show_all))?,
            &sep()?,
            &PredefinedMenuItem::quit(app, Some(&l.quit))?,
        ],
    )?;
    // Without an Edit menu, Cmd+C/V/X/A stop working in text fields on macOS.
    let edit = Submenu::with_items(
        app,
        &l.edit_menu,
        true,
        &[
            &PredefinedMenuItem::undo(app, Some(&l.undo))?,
            &PredefinedMenuItem::redo(app, Some(&l.redo))?,
            &sep()?,
            &PredefinedMenuItem::cut(app, Some(&l.cut))?,
            &PredefinedMenuItem::copy(app, Some(&l.copy))?,
            &PredefinedMenuItem::paste(app, Some(&l.paste))?,
            &PredefinedMenuItem::select_all(app, Some(&l.select_all))?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        &l.window_menu,
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some(&l.minimize))?,
            &PredefinedMenuItem::maximize(app, Some(&l.zoom))?,
            &sep()?,
            &PredefinedMenuItem::close_window(app, Some(&l.close_window))?,
        ],
    )?;
    app.set_menu(Menu::with_items(app, &[&app_menu, &edit, &window])?)?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn apply_app_menu<R: Runtime>(_app: &AppHandle<R>, _l: &ShellLabels) -> tauri::Result<()> {
    Ok(())
}

fn tray_menu<R: Runtime>(app: &AppHandle<R>, l: &ShellLabels) -> tauri::Result<Menu<R>> {
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, ID_SHOW, &l.show, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, ID_QUIT, &l.quit, true, None::<&str>)?,
        ],
    )
}

fn build_tray<R: Runtime>(app: &AppHandle<R>, l: &ShellLabels) -> tauri::Result<TrayIcon<R>> {
    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(&app.package_info().name)
        .menu(&tray_menu(app, l)?);

    // macOS: a monochrome template glyph (branding/tray-icon.svg) that the system
    // tints for light and dark menu bars. The menu opens on click, as usual there.
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tauri::image::Image::from_bytes(include_bytes!(
        "../icons/tray/36x36.png"
    ))?);

    // Windows/Linux: the app icon; left click brings the window back, right click
    // opens the menu.
    #[cfg(not(target_os = "macos"))]
    let builder = {
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
        let builder = builder
            .show_menu_on_left_click(false)
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main(tray.app_handle());
                }
            });
        match app.default_window_icon() {
            Some(icon) => builder.icon(icon.clone()),
            None => builder,
        }
    };

    builder.build(app)
}

fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    match event.id().as_ref() {
        ID_ABOUT => navigate(app, "/about"),
        ID_SETTINGS => navigate(app, "/settings"),
        ID_SHOW => show_main(app),
        // Same path as the menu's Quit: RunEvent::Exit unloads the model first.
        ID_QUIT => app.exit(0),
        _ => {}
    }
}

fn navigate<R: Runtime>(app: &AppHandle<R>, path: &str) {
    show_main(app);
    if let Err(e) = app.emit_to("main", NAVIGATE_EVENT, path) {
        log::warn!("menu navigation failed: {e}");
    }
}

fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_labels_come_from_en_json() {
        let l = ShellLabels::english("Bowerly");
        assert_eq!(l.about, "About Bowerly");
        assert_eq!(l.quit, "Quit Bowerly");
        assert!(!l.settings.is_empty());
        assert!(!l.show.contains("{{"));
    }
}
