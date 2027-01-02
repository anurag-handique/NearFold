//! What Neofile does outside its window, each only when the person switched it on: starting with Windows, staying by
//! the clock when the window closes, and one combination of keys that opens the search from any program.
//! On Linux none of these is offered yet.

#![cfg_attr(not(windows), allow(dead_code))]

use neofile_core::Result;
use std::collections::BTreeMap;
use tauri::{AppHandle, Manager, WebviewWindow};

pub const AUTOSTART: &str = "general.autostart";
pub const KEEP_RUNNING: &str = "general.keepRunning";
pub const OPEN_KEYS: &str = "general.openKeys";
/// How Windows starts Neofile, so that no window opens by itself when it stays by the clock.
const QUIETLY: &str = "--quietly";

type Settings = BTreeMap<&'static str, String>;

fn is_on(settings: &Settings, key: &str) -> bool {
    settings.get(key).is_some_and(|value| value == "on")
}

/// Shows the window and puts it in front, wherever it was.
pub fn bring_up(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

pub fn bring_up_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        bring_up(&window);
    }
}

/// Before a setting is stored: refuses what this PC cannot do now, such as keys that another program has taken.
pub fn prepare(app: &AppHandle, key: &str, value: &str) -> Result<()> {
    platform::prepare(app, key, value)
}

/// Makes the PC fit the settings. Nothing happens when it does already.
pub fn follow(app: &AppHandle, settings: &Settings) {
    platform::follow(app, settings);
}

/// Whether closing the window leaves Neofile by the clock. Only when its icon is there, or nobody could come back.
pub fn stays(app: &AppHandle) -> bool {
    platform::stays(app)
}

/// Whether Windows started Neofile, and not the person.
pub fn is_quiet_start() -> bool {
    std::env::args().skip(1).any(|argument| argument == QUIETLY)
}

/// What the registry holds for the start with Windows.
fn start_command(program: &std::path::Path) -> String {
    format!("\"{}\" {QUIETLY}", program.display())
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use super::*;
    use neofile_core::{Error, ErrorCode, PRODUCT_NAME};
    use std::sync::Mutex;
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::core::HSTRING;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const TRAY: &str = "neofile";
    /// The keys that are registered now.
    static KEYS: Mutex<Option<String>> = Mutex::new(None);

    fn unavailable(text: &str) -> Error {
        Error::new(ErrorCode::Unavailable, text)
    }

    pub fn prepare(app: &AppHandle, key: &str, value: &str) -> Result<()> {
        match key {
            OPEN_KEYS => use_keys(app, value),
            AUTOSTART => start_with_windows(value == "on"),
            KEEP_RUNNING if value == "on" => show_icon(app),
            _ => Ok(()),
        }
    }

    pub fn follow(app: &AppHandle, settings: &Settings) {
        // A failure at the start of the app is no reason to keep it closed. Changing the setting tells it.
        let _ = start_with_windows(is_on(settings, AUTOSTART));
        if is_on(settings, KEEP_RUNNING) {
            let _ = show_icon(app);
        } else {
            let _ = app.remove_tray_by_id(TRAY);
        }
        let keys = settings.get(OPEN_KEYS).map_or("off", String::as_str);
        let _ = use_keys(app, keys);
    }

    pub fn stays(app: &AppHandle) -> bool {
        app.tray_by_id(TRAY).is_some()
    }

    /// The value has the name that the uninstaller removes.
    fn start_with_windows(on: bool) -> Result<()> {
        let (run, name) = (HSTRING::from(RUN), HSTRING::from(PRODUCT_NAME));
        if !on {
            // SAFETY: both are strings that end with a zero and outlive the call. Nothing to remove is fine.
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &run, &name) };
            return Ok(());
        }
        let program = std::env::current_exe()
            .map_err(|_| unavailable("Neofile could not find its own program."))?;
        let command: Vec<u16> = start_command(&program)
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the size is that of the text with its closing zero, which outlives the call.
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &run,
                &name,
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                u32::try_from(command.len() * 2).unwrap_or(0),
            )
        };
        if result == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(unavailable("Windows did not allow it."))
        }
    }

    fn show_icon(app: &AppHandle) -> Result<()> {
        if app.tray_by_id(TRAY).is_some() {
            return Ok(());
        }
        let make = || -> tauri::Result<()> {
            let menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "open", "Open Neofile", true, None::<&str>)?,
                    &MenuItem::with_id(app, "search", "Search", true, None::<&str>)?,
                    &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
                ],
            )?;
            let mut icon = TrayIconBuilder::with_id(TRAY)
                .tooltip(PRODUCT_NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => bring_up_main(app),
                    "search" => open_search(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|icon, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        bring_up_main(icon.app_handle());
                    }
                });
            if let Some(image) = app.default_window_icon() {
                icon = icon.icon(image.clone());
            }
            icon.build(app).map(|_| ())
        };
        make().map_err(|_| unavailable("The icon by the clock could not be made."))
    }

    /// The interface listens for this. The page gets nothing but the word that the keys were pressed.
    fn open_search(app: &AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            bring_up(&window);
            let _ = window.eval("window.dispatchEvent(new Event('neofile-search'))");
        }
    }

    fn use_keys(app: &AppHandle, keys: &str) -> Result<()> {
        let mut now = KEYS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let wanted = (keys != "off").then(|| keys.to_owned());
        if *now == wanted {
            return Ok(());
        }
        let shortcuts = app.global_shortcut();
        if let Some(wanted) = &wanted {
            shortcuts
                .on_shortcut(wanted.as_str(), |app, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        open_search(app);
                    }
                })
                .map_err(|_| {
                    unavailable("Another program uses these keys already. Choose others.")
                })?;
        }
        // Only now, so that the old keys stay when the new ones are taken.
        if let Some(old) = now.take() {
            let _ = shortcuts.unregister(old.as_str());
        }
        *now = wanted;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use tauri_plugin_global_shortcut::Shortcut;

        #[test]
        fn every_choice_of_keys_is_understood() {
            for keys in [
                "ctrl+alt+space",
                "ctrl+shift+space",
                "ctrl+alt+n",
                "alt+shift+f",
            ] {
                assert!(keys.parse::<Shortcut>().is_ok(), "{keys}");
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn prepare(_: &AppHandle, _: &str, _: &str) -> Result<()> {
        Ok(())
    }

    pub fn follow(_: &AppHandle, _: &Settings) {}

    pub fn stays(_: &AppHandle) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_gets_the_whole_path_in_quotation_marks() {
        let command = start_command(std::path::Path::new("C:\\My Programs\\neofile.exe"));
        assert_eq!(command, "\"C:\\My Programs\\neofile.exe\" --quietly");
        assert!(!is_quiet_start());
    }

    #[test]
    fn a_setting_that_is_missing_counts_as_off() {
        assert!(!is_on(&BTreeMap::new(), AUTOSTART));
        assert!(is_on(
            &BTreeMap::from([(AUTOSTART, "on".to_owned())]),
            AUTOSTART
        ));
    }
}
