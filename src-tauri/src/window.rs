//! Puts the window back where it was, when the person wants that and the place is still on a screen.

use crate::commands::App;
use nearfold_core::WindowPlace;
use std::sync::Mutex;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalRect, PhysicalSize, WebviewWindow, WindowEvent,
};

/// So much of the title bar must be on a screen, or the window could not be dragged back.
const GRIP_WIDTH: i64 = 160;
const GRIP_HEIGHT: i64 = 32;

type Screen = PhysicalRect<i32, u32>;

/// Keeps the place if its title bar can be reached on a screen, and shrinks it to that screen.
fn fit(place: WindowPlace, screens: &[Screen]) -> Option<WindowPlace> {
    if place.width == 0 || place.height == 0 {
        return None;
    }
    let (left, top) = (i64::from(place.x), i64::from(place.y));
    let right = left + i64::from(place.width);
    let screen = screens.iter().find(|screen| {
        let (x, y) = (i64::from(screen.position.x), i64::from(screen.position.y));
        let (width, height) = (i64::from(screen.size.width), i64::from(screen.size.height));
        let shown = right.min(x + width) - left.max(x);
        // The window's invisible border may lie a few pixels above the screen.
        shown >= GRIP_WIDTH && top >= y - GRIP_HEIGHT / 2 && top + GRIP_HEIGHT <= y + height
    })?;
    Some(WindowPlace {
        width: place.width.min(screen.size.width),
        height: place.height.min(screen.size.height),
        ..place
    })
}

/// Call while the window is still hidden.
pub fn restore(window: &WebviewWindow, app: &AppHandle) {
    let saved = app
        .state::<App>()
        .engine()
        .and_then(|engine| engine.with(|index| index.window_place()));
    let screens: Vec<Screen> = window
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| *monitor.work_area())
        .collect();
    let Some(place) = saved.ok().flatten().and_then(|place| fit(place, &screens)) else {
        return;
    };
    // The place first: on a screen with another scale, moving there changes the size.
    let _ = window.set_position(PhysicalPosition::new(place.x, place.y));
    let _ = window.set_size(PhysicalSize::new(place.width, place.height));
    if place.maximized {
        let _ = window.maximize();
    }
}

/// Follows the window and stores its place when it closes.
pub fn remember(window: &WebviewWindow, app: &AppHandle) {
    let (app, handle) = (app.clone(), window.clone());
    let last = Mutex::new(read(window));
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(place) = read(&handle) {
                *last.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(place);
            }
        }
        WindowEvent::CloseRequested { .. } => {
            let place = *last.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let (Some(mut place), Ok(engine)) = (place, app.state::<App>().engine()) {
                place.maximized = handle.is_maximized().unwrap_or(false);
                // Losing the place is no reason to keep the app open.
                let _ = engine.with(|index| index.set_window_place(&place));
            }
        }
        _ => {}
    });
}

/// `None` while maximized or minimized: only the place in between is worth keeping.
fn read(window: &WebviewWindow) -> Option<WindowPlace> {
    if window.is_maximized().ok()? || window.is_minimized().ok()? {
        return None;
    }
    let (position, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
    (size.width > 0 && size.height > 0).then_some(WindowPlace {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: i32, y: i32, width: u32, height: u32) -> Screen {
        PhysicalRect {
            position: PhysicalPosition::new(x, y),
            size: PhysicalSize::new(width, height),
        }
    }

    fn place(x: i32, y: i32, width: u32, height: u32) -> WindowPlace {
        WindowPlace {
            x,
            y,
            width,
            height,
            maximized: false,
        }
    }

    #[test]
    fn a_window_returns_only_to_a_screen_that_is_there() {
        let one = [screen(0, 0, 1920, 1040)];
        let two = [one[0], screen(-2560, -200, 2560, 1400)];
        let on_second = place(-2000, 0, 1100, 720);
        assert_eq!(fit(on_second, &two), Some(on_second));
        assert_eq!(fit(on_second, &one), None);
        assert_eq!(fit(on_second, &[]), None);
        // Partly off a screen is fine while the title bar can be grabbed.
        assert!(fit(place(1700, 900, 1100, 720), &one).is_some());
        assert!(fit(place(-8, -8, 1100, 720), &one).is_some());
        for lost in [(1900, 100), (100, 1039), (100, -300), (-1000, 100)] {
            assert_eq!(
                fit(place(lost.0, lost.1, 1100, 720), &one),
                None,
                "{lost:?}"
            );
        }
        assert_eq!(fit(place(i32::MIN, i32::MAX, u32::MAX, 1), &one), None);
        assert_eq!(fit(place(0, 0, 0, 0), &one), None);
    }

    #[test]
    fn a_window_from_a_larger_screen_is_made_to_fit() {
        let small = [screen(0, 0, 1280, 680)];
        let fitted = fit(place(0, 0, 3000, 2000), &small).unwrap();
        assert_eq!((fitted.width, fitted.height), (1280, 680));
    }
}
