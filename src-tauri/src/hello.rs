//! Windows Hello: a face, a fingerprint or the PIN of Windows. Windows asks and answers yes or no. Nearfold sees
//! nothing of the face or finger, and stores nothing about it. Other systems have none.

use nearfold_core::Result;
use serde::Serialize;
use tauri::WebviewWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Hello {
    Ready,
    /// Windows could do it, but the person has not set it up in the settings of Windows.
    NotSetUp,
    /// Not on this PC.
    None,
}

pub fn state() -> Hello {
    platform::state()
}

/// Returns once Windows is sure of the person.
pub fn verify(window: &WebviewWindow, message: &str) -> Result<()> {
    platform::verify(window, message)
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod platform {
    use super::Hello;
    use nearfold_core::{Error, ErrorCode, Result};
    use tauri::WebviewWindow;
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult as Answer, UserConsentVerifier,
        UserConsentVerifierAvailability as Availability,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::{HSTRING, factory};
    use windows_future::IAsyncOperation;

    pub fn state() -> Hello {
        let found = UserConsentVerifier::CheckAvailabilityAsync().and_then(|asked| asked.join());
        match found {
            Ok(Availability::Available | Availability::DeviceBusy) => Hello::Ready,
            Ok(Availability::NotConfiguredForUser) => Hello::NotSetUp,
            _ => Hello::None,
        }
    }

    pub fn verify(window: &WebviewWindow, message: &str) -> Result<()> {
        let unavailable = |text: &str| Error::new(ErrorCode::Unavailable, text);
        let window = window
            .hwnd()
            .map_err(|_| unavailable("The window could not be found."))?;
        let asked =
            factory::<UserConsentVerifier, IUserConsentVerifierInterop>().and_then(|verifier| {
                // SAFETY: the handle is of our own window, which outlives this command.
                unsafe {
                    verifier.RequestVerificationForWindowAsync::<IAsyncOperation<Answer>>(
                        HWND(window.0),
                        &HSTRING::from(message),
                    )
                }
            });
        match asked.and_then(|asked| asked.join()) {
            Ok(Answer::Verified) => Ok(()),
            Ok(Answer::Canceled) => Err(Error::new(
                ErrorCode::NotAllowed,
                "Windows Hello was cancelled.",
            )),
            Ok(Answer::RetriesExhausted) => Err(Error::new(
                ErrorCode::NotAllowed,
                "Windows Hello did not recognise you. Use your password.",
            )),
            Ok(Answer::DeviceBusy) => Err(unavailable("Windows Hello is busy. Try again.")),
            _ => Err(unavailable(
                "Windows Hello is not available now. Use your password.",
            )),
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Hello;
    use nearfold_core::{Error, ErrorCode, Result};
    use tauri::WebviewWindow;

    pub fn state() -> Hello {
        Hello::None
    }

    pub fn verify(_: &WebviewWindow, _: &str) -> Result<()> {
        Err(Error::new(
            ErrorCode::Unavailable,
            "Windows Hello is only on Windows. Use your password.",
        ))
    }
}
