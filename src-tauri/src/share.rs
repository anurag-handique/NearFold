//! The share panel of Windows. The person opens it with a button, for one text that they see, and chooses in it where
//! the text goes. Neofile sends nothing by itself. Other systems have no such panel that every desktop knows.

use neofile_core::{Error, ErrorCode, Result};
use tauri::WebviewWindow;

/// More than any answer has.
const LONGEST: usize = 100_000;

pub fn is_possible() -> bool {
    platform::is_possible()
}

/// Shows the panel. What the person does in it is not known here.
pub fn text(window: &WebviewWindow, text: String) -> Result<()> {
    if text.trim().is_empty() || text.len() > LONGEST {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            "This text cannot be shared.",
        ));
    }
    platform::text(window, text).ok_or_else(|| {
        Error::new(
            ErrorCode::Unavailable,
            "The share panel could not be shown.",
        )
    })
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use std::sync::{Mutex, PoisonError, mpsc};
    use std::time::Duration;
    use tauri::WebviewWindow;
    use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::IDataTransferManagerInterop;
    use windows::core::{HSTRING, Result, factory};

    /// The handler of the text before, which must not answer for the next one.
    static LAST: Mutex<Option<i64>> = Mutex::new(None);

    pub fn is_possible() -> bool {
        DataTransferManager::IsSupported().unwrap_or(false)
    }

    pub fn text(window: &WebviewWindow, text: String) -> Option<()> {
        let (tell, told) = mpsc::channel();
        let own = window.clone();
        // Windows wants this from the thread of the window.
        window
            .run_on_main_thread(move || {
                let shown = own.hwnd().is_ok_and(|own| show(HWND(own.0), text).is_ok());
                let _ = tell.send(shown);
            })
            .ok()?;
        told.recv_timeout(Duration::from_secs(10))
            .is_ok_and(|shown| shown)
            .then_some(())
    }

    fn show(window: HWND, text: String) -> Result<()> {
        let panels = factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        // SAFETY: the handle is of our own window, and this is its thread.
        let manager: DataTransferManager = unsafe { panels.GetForWindow(window)? };
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(before) = last.take() {
            manager.RemoveDataRequested(before)?;
        }
        let asked = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(
            move |_, asked| {
                let data = asked.ok()?.Request()?.Data()?;
                data.Properties()?.SetTitle(&HSTRING::from("Neofile"))?;
                data.SetText(&HSTRING::from(text.as_str()))
            },
        );
        *last = Some(manager.DataRequested(&asked)?);
        // SAFETY: as above.
        unsafe { panels.ShowShareUIForWindow(window) }
    }
}

#[cfg(not(windows))]
mod platform {
    use tauri::WebviewWindow;

    pub fn is_possible() -> bool {
        false
    }

    pub fn text(_: &WebviewWindow, _: String) -> Option<()> {
        None
    }
}
