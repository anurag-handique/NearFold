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

; The AI model runs in an AppContainer, for which Windows keeps a profile until it is told otherwise.
; Nearfold's readers turn off Windows error reports for themselves, because a report can hold parts of a document.
; Windows keeps that by file name, so it is taken back here.
!macro NSIS_HOOK_POSTUNINSTALL
  !define NEARFOLD_NO_REPORTS "Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications"
  DeleteRegValue HKCU "${NEARFOLD_NO_REPORTS}" "nearfold-extract-worker.exe"
  DeleteRegValue HKCU "${NEARFOLD_NO_REPORTS}" "nearfold-extract-pdf.exe"
  DeleteRegValue HKCU "${NEARFOLD_NO_REPORTS}" "nearfold-tesseract.exe"
  DeleteRegValue HKCU "${NEARFOLD_NO_REPORTS}" "nearfold-model-host.exe"
  DeleteRegValue HKCU "${NEARFOLD_NO_REPORTS}" "llama-server.exe"
  System::Call 'userenv::DeleteAppContainerProfile(w "Nearfold.ModelRunner") i .r0'
!macroend
