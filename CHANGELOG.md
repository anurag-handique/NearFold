# Release notes

## 0.1.0 (not released)

The first build, for Windows and Linux. No download is offered yet: to try it, build it as
[CONTRIBUTING.md](CONTRIBUTING.md) describes. What has been shown to work, and on which system, is recorded in
[docs/FEATURES.md](docs/FEATURES.md).

### In the app

- Choose folders and scan them. Pause, resume or cancel a scan; later scans look only at what changed.
- Find files by name or folder, with filters for type, size, date and folder.
- Search the text inside PDF, Word, Excel, PowerPoint, text and code files, with a text preview. The installer
  includes the programs that do this; a build from source needs `node scripts/readers.mjs`.
- If you switch it on, read scanned PDF pages and the text in JPG and PNG pictures, in English and Hindi. It can
  contain mistakes.
- Find music and videos by title, artist, length and format, and list what is in a ZIP file without unpacking it.
- Save searches. Give files tags, collections, bookmarks and notes, which stay with a file that is moved.
- Find similar documents and compare two side by side. See empty folders and old files.
- See earlier scans and problems in Activity, and set quiet hours for background work.
- Change the keyboard shortcuts.
- Open a file, or show it in its folder. Programs and scripts are only shown, never opened.
- See what uses space, the largest files and exact copies. Nothing is ever deleted.
- Settings for appearance, notifications and how hard background work may run, with export and import.
- The index stays on your computer, and can be deleted from the app.

### Not in the app yet

- Moving files into folders, with a preview, your approval and undo, is built but switched off in normal builds.
- There is no AI assistant or search by meaning. Some parts for them are in the source and are not connected.

### Known problems and limits

- **Blocks a Windows release:** Windows crash reports can hold text from a document. They are switched off for
  the programs that read documents, but this has not been shown on an ordinary PC, and the uninstaller has not
  been shown to remove those settings.
- The Windows installer is not signed. It has been installed, opened and removed on GitHub's test machine only,
  not on an ordinary PC.
- Linux has been tried only in a cloud container, on Ubuntu 24.04.
- The licence notices for the system libraries inside the AppImage are not complete, so it must not be given
  to others yet.
- The index is not encrypted, and the programs that read documents have no sandbox.
