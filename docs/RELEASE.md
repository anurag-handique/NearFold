# Installers and packages

Status, 31 December 2026: the owner installed a test build without AI on their PC, ran it and uninstalled it.
The index and an update over an older version were not checked, so REL-01 is open. The settings for the Linux packages are in place;
what was tested there is in [FEATURES.md](FEATURES.md).

## Build

```
npm ci
npm run bundle
```

On Windows this makes `target/release/bundle/nsis/Nearfold_<version>_x64-setup.exe`. On Linux it makes a
DEB package and an AppImage. The first build downloads the packaging tools into `target/.tauri` and checks
them against known hashes. The settings are in `src-tauri/bundle.conf.json`.

On Windows the bundle also gets the programs for AI: `nearfold-model-host` and the official `llama-server`
([DEPENDENCIES.md](DEPENDENCIES.md)). `scripts/llama.mjs` downloads the latter while building. No model is included.

`npm run build` makes only the program, as before.

## Windows

| Question | Answer |
|---|---|
| Who can install it | Everyone. It installs for one person, in `%LOCALAPPDATA%\Nearfold`, and asks for no administrator rights |
| What it downloads | Nothing |
| What it contains | `nearfold.exe`, the programs that read documents, `nearfold-model-host.exe`, the folder `llama`, the uninstaller, and the folder `licences` with both licences of Nearfold and those of every part inside it |
| What it changes | A Start menu entry, a desktop shortcut if wanted, and the entry in Windows' list of installed apps |

**WebView2.** Nearfold needs Microsoft Edge WebView2 to show its window. Windows 11 has it, and so do most
Windows 10 PCs. The installer does not bring it, because the small version of Microsoft's installer
downloads the rest and the full one adds about 127 MB. When it is missing, the installer says so and
Nearfold shows a message instead of its window. The person then has to get it from Microsoft. A PC without
WebView2 has not been tried.

**Not signed.** Windows marks a file that came through a browser. For an unsigned one, SmartScreen is
expected to show "Windows protected your PC" with "Unknown publisher", and the installer starts only after
"More info" and "Run anyway". Some company PCs do not offer that. Only a certificate changes this (REL-03).
This has not been seen with our installer yet.

**Removing it.** The uninstaller deletes only what the installer put there. Its page has a box "Delete the
application data", which is off. Switched on, it deletes `%LOCALAPPDATA%\io.github.anurag-handique.nearfold`,
which is the index, the settings, the log and copies of AI models. The uninstaller also
removes two things Windows keeps for the user: the entries that switch off crash reports, and the AppContainer profile
`Nearfold.ModelRunner`. The person's own files are never touched. An update keeps the
index.

### To do on a test PC before ticking REL-01

1. Install without administrator rights, with the network off. Open the app, scan and search.
2. Install over an older version with the app open. The index must still be there.
3. Uninstall with the box off, then install again: the index is still there.
4. Uninstall with the box on: the data folder is gone and the scanned files are not.
5. Try it on a PC without WebView2.
6. With AI: add a model, search by meaning, ask a question. Uninstall, and check that the profile is gone.

**Blocks the Windows release:** Windows crash reports can hold parts of a document or question. On the owner's PC a crash of
the text worker, the PDF reader and a stand-in for Tesseract left none (31 December 2026, made-up text). Not tested: full
memory dumps, the real Tesseract, and the AI programs.

## Linux

The DEB package asks for `libwebkit2gtk-4.1-0` and `libgtk-3-0`, and recommends `libnotify-bin` for
notifications. The licence texts are in `/usr/share/doc/nearfold/copyright`.
Tried on Ubuntu 24.04 in a cloud container, 30 December 2026: the DEB (3.9 MiB) installed with apt, its menu
entry is valid, the window opened without any network, and `apt remove` took out the program only. The
AppImage (78.8 MiB) opened in extract-and-run mode, because the container has no FUSE.

The packages also hold `nearfold-extract-worker` and `nearfold-extract-pdf`, which read documents. The tests above
were made before they were added.

Tried again on 31 December 2026, in the same kind of container, with the reading programs inside: see
[untested/13-linux.md](untested/13-linux.md).

**Open before anyone gets the AppImage (REL-04).** It carries WebKitGTK, GTK and other system libraries, several
under the LGPL. `THIRD-PARTY-NOTICES.txt` lists only our own packages, so the notices for those libraries and the
offer of their source are missing. The DEB does not carry them.

Removing the package leaves the index in `~/.local/share/io.github.anurag-handique.nearfold`.

## Licence texts

`node scripts/notices.mjs` collects the licence of every package inside the app, from the packages
themselves. It stops when one has none, so a new package cannot slip through. The few packages that come
without a file are listed in the script, with their texts in `scripts/licences`. The five parts under the
Mozilla Public License are named at the top, with the place of their source code.
