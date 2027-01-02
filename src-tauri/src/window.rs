//! Puts the window back where it was, when the person wants that and the place is still on a screen, and
//! shows notifications while it is not in front.

use crate::commands::App;
use neofile_core::{Notice, WindowPlace};
use std::sync::Mutex;
use tauri::utils::config::WindowConfig;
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

/// The saved place, if the person wants it back and it is still on a screen.
pub fn saved_place(app: &AppHandle) -> Option<WindowPlace> {
    let saved = app
        .state::<App>()
        .engine()
        .and_then(|engine| engine.with(|index| index.window_place()));
    let screens: Vec<Screen> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| *monitor.work_area())
        .collect();
    saved.ok().flatten().and_then(|place| fit(place, &screens))
}

/// The window's settings with the place filled in. The window has to be made there: moves asked for
/// later are carried out later, and a window maximized in between forgets its normal size.
pub fn at_place(config: &WindowConfig, place: WindowPlace, scale: f64) -> WindowConfig {
    WindowConfig {
        center: false,
        x: Some(f64::from(place.x) / scale),
        y: Some(f64::from(place.y) / scale),
        width: f64::from(place.width) / scale,
        height: f64::from(place.height) / scale,
        ..config.clone()
    }
}

/// How much the screen that holds the place enlarges things.
pub fn scale_at(app: &AppHandle, place: WindowPlace) -> f64 {
    app.monitor_from_point(f64::from(place.x), f64::from(place.y))
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten())
        .map_or(1.0, |monitor| monitor.scale_factor())
}

/// Call while the window is still hidden.
pub fn restore(window: &WebviewWindow, place: WindowPlace) {
    // Corrects what rounding or screens with different scales changed. The place first: on a screen with another scale, moving there changes the size.
    let _ = window.set_position(PhysicalPosition::new(place.x, place.y));
    let _ = window.set_size(PhysicalSize::new(place.width, place.height));
    if place.maximized {
        let _ = window.maximize();
    }
}

/// The last two places of the window. Windows can report the size of a maximized window a moment
/// before it says that the window is maximized, so the newest place alone is not to be trusted.
#[derive(Default)]
struct Trail {
    last: Option<WindowPlace>,
    before: Option<WindowPlace>,
}

impl Trail {
    fn add(&mut self, place: WindowPlace) {
        if self.last != Some(place) {
            self.before = self.last.replace(place);
        }
    }

    /// `current` is where the window is now, whatever its state.
    fn normal(&self, current: Option<WindowPlace>, maximized: bool) -> Option<WindowPlace> {
        if maximized && self.last == current {
            self.before
        } else {
            self.last
        }
    }
}

/// Follows the window and stores its place when it closes.
pub fn remember(window: &WebviewWindow, app: &AppHandle, restored: Option<WindowPlace>) {
    let (app, handle) = (app.clone(), window.clone());
    let first = restored
        .or_else(|| place_now(window))
        .map(|place| WindowPlace {
            maximized: false,
            ..place
        });
    let trail = Mutex::new(Trail {
        last: first,
        before: None,
    });
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            // Only the place between maximized and minimized is worth keeping.
            let normal = matches!(
                (handle.is_maximized(), handle.is_minimized()),
                (Ok(false), Ok(false))
            );
            if let Some(place) = place_now(&handle).filter(|_| normal) {
                trail
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .add(place);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            let maximized = handle.is_maximized().unwrap_or(false);
            let place = trail
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .normal(place_now(&handle), maximized);
            if let (Some(mut place), Ok(engine)) = (place, app.state::<App>().engine()) {
                place.maximized = maximized;
                // Losing the place is no reason to keep the app open.
                let _ = engine.with(|index| index.set_window_place(&place));
            }
            if crate::system::stays(&app) {
                api.prevent_close();
                let _ = handle.hide();
            }
        }
        _ => {}
    });
}

fn place_now(window: &WebviewWindow) -> Option<WindowPlace> {
    let (position, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
    (size.width > 0 && size.height > 0).then_some(WindowPlace {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: false,
    })
}

/// Shows a notification, unless the person is looking at the window already.
pub fn notify(app: &AppHandle, notice: Notice) {
    let app = app.clone();
    // Asking about the window waits for its thread, and the job queue must not wait for that.
    std::thread::spawn(move || {
        let Some(window) = app.get_webview_window("main") else {
            return;
        };
        let locked = app
            .try_state::<std::sync::Arc<crate::vault::Vaults>>()
            .is_some_and(|vaults| vaults.is_locked());
        // A notification can name folders, which nobody should read on a locked Neofile.
        if locked || window.is_focused().unwrap_or(false) {
            return;
        }
        neofile_core::show_notice(notice, move || {
            crate::system::bring_up(&window);
        });
    });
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
    fn a_window_is_made_at_its_place() {
        let config = WindowConfig {
            center: true,
            min_width: Some(960.0),
            ..WindowConfig::default()
        };
        let made = at_place(&config, place(140, 90, 1182, 653), 1.25);
        assert!(!made.center);
        assert_eq!((made.x, made.y), (Some(112.0), Some(72.0)));
        let back = PhysicalSize::<u32>::from_logical::<_, f64>((made.width, made.height), 1.25);
        assert_eq!((back.width, back.height), (1182, 653));
        assert_eq!(made.min_width, Some(960.0));
    }

    #[test]
    fn a_maximized_window_remembers_its_normal_size() {
        let (normal, full) = (place(140, 90, 1200, 700), place(-9, -9, 1920, 1010));
        let mut trail = Trail::default();
        trail.add(normal);
        assert_eq!(trail.normal(Some(normal), false), Some(normal));
        // The size arrives first, twice, while the window still says that it is not maximized.
        trail.add(full);
        trail.add(full);
        assert_eq!(trail.normal(Some(full), true), Some(normal));
        // Told in the right order, there is nothing to undo.
        trail.add(normal);
        assert_eq!(trail.normal(Some(full), true), Some(normal));
    }

    #[test]
    fn a_window_from_a_larger_screen_is_made_to_fit() {
        let small = [screen(0, 0, 1280, 680)];
        let fitted = fit(place(0, 0, 3000, 2000), &small).unwrap();
        assert_eq!((fitted.width, fitted.height), (1280, 680));
    }
}
