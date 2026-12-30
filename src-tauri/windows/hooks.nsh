; Nearfold shows its window with Microsoft Edge WebView2. The installer never downloads it, only says so.
!define NEARFOLD_WEBVIEW2 "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${NEARFOLD_WEBVIEW2}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "SOFTWARE\${NEARFOLD_WEBVIEW2}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_OK|MB_ICONEXCLAMATION "Nearfold needs Microsoft Edge WebView2, which is missing on this PC. Nearfold will be installed, but it cannot open until you install the WebView2 Runtime from Microsoft's website." /SD IDOK
  ${EndIf}
!macroend
