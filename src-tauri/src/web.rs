//! Starts WebView2, the Windows component that shows the window, so that it keeps off the network. By itself
//! it asks Microsoft for settings and for new parts of its own. What was measured is in docs/NETWORK.md.
#![allow(unsafe_code)]

use std::path::Path;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2Controller, ICoreWebView2Environment,
    ICoreWebView2EnvironmentOptions, ICoreWebView2Settings3, ICoreWebView2Settings4,
    ICoreWebView2Settings5, ICoreWebView2Settings6,
};
use webview2_com::{CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler};
use windows::Win32::Foundation::{E_POINTER, E_UNEXPECTED};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, Interface, PCWSTR};

/// The first line is what Tauri passes by itself. The others are Chromium's switches. Microsoft promises none
/// of them for ever, so `scripts/network/check.mjs` has to be run again for each release.
const ARGUMENTS: &[&str] = &[
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
    "--disable-background-networking",
    "--disable-component-update",
    // The sound of the start page plays before anybody has clicked.
    "--autoplay-policy=no-user-gesture-required",
    // Without this it looks for a proxy with a name lookup on the local network.
    "--no-proxy-server",
    // Whatever is left finds no computer to talk to. The app's own pages never come from the network.
    "--host-resolver-rules=\"MAP * ~NOTFOUND\"",
];

/// `data` is where Tauri would keep the component's files.
pub fn environment(data: &Path) -> webview2_com::Result<ICoreWebView2Environment> {
    // SAFETY: plain call. No window exists yet, which would have done this. A second time does no harm.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(webview2_com::Error::WindowsError)?;
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: nothing else has the options yet.
    unsafe {
        let mut arguments = ARGUMENTS.join(" ");
        // `npm run dev` serves the pages from this computer, under this one name. A built app never does.
        if tauri::is_dev() {
            arguments = arguments.replace("~NOTFOUND", "~NOTFOUND, EXCLUDE localhost");
        }
        options.set_additional_browser_arguments(arguments);
        // Microsoft's words: when set, Windows does not send crash data to Microsoft. It could hold file names.
        options.set_is_custom_crash_reporting_enabled(true);
    }
    let options = ICoreWebView2EnvironmentOptions::from(options);
    // The component lets only programs with the same switches share a folder, so `npm run dev` has its own
    // and starts even while an installed Neofile is open.
    let data = if tauri::is_dev() {
        HSTRING::from(data.join("dev-webview").as_path())
    } else {
        HSTRING::from(data)
    };
    let (send, receive) = std::sync::mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| {
            // SAFETY: the strings and the options live until the call has returned.
            unsafe {
                CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, &options, &handler)
            }
            .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |error, environment| {
            error?;
            send.send(environment.ok_or(E_POINTER)?)
                .map_err(|_| E_UNEXPECTED.into())
        }),
    )?;
    receive
        .try_recv()
        .map_err(|_| webview2_com::Error::WindowsError(E_UNEXPECTED.into()))
}

/// Switches off what a browser does by itself and a program should not: reload, print, find and zoom keys,
/// zoom by pinching, back and forward by swiping, and remembering what was typed into boxes. The app's own
/// keys and the editing keys still arrive. Each is tried by itself, because an old component lacks some.
pub fn settle(controller: &ICoreWebView2Controller) {
    // SAFETY: plain calls on the window's own component, on the thread that made it.
    unsafe {
        let Ok(settings) = controller.CoreWebView2().and_then(|view| view.Settings()) else {
            return;
        };
        let _ = settings.SetIsZoomControlEnabled(false);
        let _ = settings.SetIsStatusBarEnabled(false);
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
            let _ = settings.SetAreBrowserAcceleratorKeysEnabled(false);
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings4>() {
            let _ = settings.SetIsGeneralAutofillEnabled(false);
            let _ = settings.SetIsPasswordAutosaveEnabled(false);
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings5>() {
            let _ = settings.SetIsPinchZoomEnabled(false);
        }
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings6>() {
            let _ = settings.SetIsSwipeNavigationEnabled(false);
        }
    }
}

/// Without WebView2 there is no window that could explain it.
pub fn explain_missing() {
    let text = HSTRING::from(
        "Neofile needs Microsoft Edge WebView2, which is part of Windows 11 and of most Windows 10 PCs. It \
         is missing here or did not start.\n\nInstall \"WebView2 Runtime\" from Microsoft's website, then \
         open Neofile again.",
    );
    let title = HSTRING::from(neofile_core::PRODUCT_NAME);
    // SAFETY: both texts live until the person has closed the message.
    unsafe { MessageBoxW(None, &text, &title, MB_OK | MB_ICONERROR) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of these stopped something that was measured. See docs/NETWORK.md before changing one.
    #[test]
    fn the_web_component_is_kept_off_the_network() {
        for needed in [
            "--disable-background-networking",
            "--disable-component-update",
            "--no-proxy-server",
            "--host-resolver-rules=\"MAP * ~NOTFOUND\"",
        ] {
            assert!(ARGUMENTS.contains(&needed), "{needed}");
        }
        assert!(ARGUMENTS[0].contains("msSmartScreenProtection"));
        // The window is started by this file and nowhere else.
        assert!(include_str!("main.rs").contains("window.with_environment(environment)"));
    }
}
