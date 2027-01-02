; Neofile shows its window with Microsoft Edge WebView2. The installer never downloads it, only says so.
!define NEOFILE_WEBVIEW2 "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"

!macro NSIS_HOOK_PREINSTALL
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${NEOFILE_WEBVIEW2}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "SOFTWARE\${NEOFILE_WEBVIEW2}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    MessageBox MB_OK|MB_ICONEXCLAMATION "Neofile needs Microsoft Edge WebView2, which is missing on this PC. Neofile will be installed, but it cannot open until you install the WebView2 Runtime from Microsoft's website." /SD IDOK
  ${EndIf}
!macroend

; The AI model runs in an AppContainer, for which Windows keeps a profile until it is told otherwise.
; Neofile's readers turn off Windows error reports for themselves, because a report can hold parts of a document.
; Windows keeps that by file name, so it is taken back here.
!macro NSIS_HOOK_POSTUNINSTALL
  !define NEOFILE_NO_REPORTS "Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications"
  DeleteRegValue HKCU "${NEOFILE_NO_REPORTS}" "neofile-extract-worker.exe"
  DeleteRegValue HKCU "${NEOFILE_NO_REPORTS}" "neofile-extract-pdf.exe"
  DeleteRegValue HKCU "${NEOFILE_NO_REPORTS}" "neofile-tesseract.exe"
  DeleteRegValue HKCU "${NEOFILE_NO_REPORTS}" "neofile-model-host.exe"
  DeleteRegValue HKCU "${NEOFILE_NO_REPORTS}" "llama-server.exe"
  System::Call 'userenv::DeleteAppContainerProfile(w "Neofile.ModelRunner") i .r0'
!macroend
