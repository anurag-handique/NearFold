# Release notes

## 0.1.0 (not released)

The first build, for Windows and Linux. No download is offered yet: to try it, build it as
[CONTRIBUTING.md](CONTRIBUTING.md) describes. What has been shown to work, and on which system, is recorded in
[docs/FEATURES.md](docs/FEATURES.md).

### In the app

- Choose folders and scan them. Pause, resume or cancel a scan; later scans look only at what changed.
- Find files by name or folder, with filters for type, size, date and folder.
- Search the text inside PDF, Word, Excel, PowerPoint, text and code files, with a text preview. The installer
  includes the two programs that do this; a build from source needs `node scripts/readers.mjs`.
- Open a file, or show it in its folder. Programs and scripts are only shown, never opened.
- See what uses space, the largest files and exact copies. Nothing is ever deleted.
- Settings for appearance, notifications and how hard background work may run, with export and import.
- The index stays on your computer, and can be deleted from the app.

### Not in the app yet

- Scanned pages and pictures are not read (OCR).
- There is no AI assistant or search by meaning. Some parts for them are in the source and are not connected.

### Known problems and limits

- **Blocks a Windows release:** Windows crash reports can hold text from a document. They are switched off for
  the programs that read documents, but this has not been shown on an ordinary PC, and the uninstaller has not
  been shown to remove those settings.
- The Windows installer is not signed and has not been run on any PC.
- Linux has been tried only in a cloud container, on Ubuntu 24.04.
- The licence notices for the system libraries inside the AppImage are not complete, so it must not be given
  to others yet.
- The index is not encrypted, and the programs that read documents have no sandbox.
