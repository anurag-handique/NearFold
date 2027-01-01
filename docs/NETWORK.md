# Does Nearfold use the network?

**Changed after the measurements below:** the version with AI can now download a model, only after the person
pressed **Download** and agreed (D-19). It asks Hugging Face for that one file. The measurements were made before
this existed and did not include it. The same holds for the two speech models and the two voices. It can also ask GitHub for the number of the newest version, when the
person presses **Check now** in Settings, About, or at each start if they switch that on (D-28). Without these, nothing in the app's code asks the network for anything.

Measured on 30 and 31 December 2026, for PRV-04.

**Nearfold's own program opened no connection, on Windows or on Linux.** On Windows, the web component that
shows its window (Microsoft WebView2) contacted Microsoft by itself in every version before this check. It is
now started with that switched off, and then made no request in 12 minutes.

## Windows

| | Before | Now |
|---|---|---|
| Sockets of `nearfold.exe` itself | None | None |
| Requests by WebView2 | 12 in 5 minutes: 2 at the start to `config.edge.skype.com`, 10 from one minute on to `edge.microsoft.com` | None |
| Name lookups by WebView2 | Those servers, and "wpad", which looks for a proxy | One, refused before it left the PC |
| Other | Tried its own page's address on this PC | One check whether IPv6 works, which sends nothing |

- Windows 11 Pro, WebView2 159.0.4402.78, release builds with a test identity and their own data folder.
- What was done in the window: opened, first scan of 3,000 generated files, a second scan, four searches,
  finding copies, every screen, import and export of settings through the system's dialogs, idle, closed.
  Idle time: 5 minutes for the old version and 12 for the new one. An earlier run of the old version, idle
  for 10 minutes, showed the same requests.

**What the old requests were.** `edge.microsoft.com/componentupdater` asks whether parts of WebView2 have a newer
version. `config.edge.skype.com` gives Microsoft's settings for experiments. In a further run
of the old version, WebView2's own record held everything that was sent: 54 pieces, 34,504 bytes. None contained
the search text, the folder's name or the name Nearfold. The check would not recognise text that was compressed, and
it covers these requests, not every request that WebView2 might make another day.

**What changed.** `src-tauri/src/web.rs` starts WebView2 without background requests, without updates of its
parts, without looking for a proxy, and with a rule that no name leads to any computer. The app's pages are
inside the program, so nothing is lost. It also tells Windows not to send crash reports of the web component to
Microsoft, because they could hold what is on the screen. That last part is documented by Microsoft; it was not
tested with a crash.

**These switches can stop working.** All but the crash setting belong to Chromium, and Microsoft says that they
may change at any time. WebView2 updates itself through Windows, separately from Nearfold. So the check has to
be repeated for each release.

### How it was measured, and what that cannot see

No administrator rights are used, so this is not a capture of the network card.

1. `watch.ps1` asks Windows about 60 times a second which TCP and UDP sockets belong to the program and the
   programs it started. Everything of other programs is dropped at once. It can miss a connection shorter than
   about 16 ms, or longer during a pause of its own (0.9 s at most in this run). It sees that a UDP socket
   exists, not where it sends to.
2. WebView2 writes its own record of every request, lookup and connection. This does not depend on timing, but
   it is the component's own word.
3. Name lookups that the program itself asks of Windows are made by a Windows service, so 1 would not show them.
   `nearfold.exe` did not load `mswsock.dll`, `winhttp.dll` or `dnsapi.dll`, which such code usually needs. It did load
   `wininet.dll`, probably for the system's file dialogs.

A control test with a small program that opened a 50 ms connection and a UDP socket on this PC was seen by 1.
Not covered: opening a file with another app, notifications, other Windows versions, and separate Windows
services such as SmartScreen or the virus scanner, which may look at any program.

### Repeat it

```
npx tauri build --no-bundle --config scripts/network/test-identity.json
cargo build --release -p nearfold-core --example seed
node scripts/network/check.mjs target/release/nearfold.exe target/release/examples/seed.exe "C:\made-up folder" 12
```

The folder must hold generated files only (see `crates/corpus`). A window opens, and two system dialogs are answered
by the script. The result is in `network-report.json`. Delete
`%LOCALAPPDATA%\io.github.anurag-handique.nearfold.networktest` afterwards, and build again without `--config`
before using the app.

## Linux

Ubuntu 24.04 in a cloud container, WebKitGTK 2.52.6, release build, on a virtual screen and without proxy settings.
`strace -f -yy -e trace=network` recorded every network call of Nearfold and all its child processes from start
to end: 3 minutes 12 seconds, 141 processes and threads, 29,454 lines.

- Done in the window: Welcome, Get started, adding a folder through the system's dialog, first scan of 3,000
  generated files, a search, Storage, finding copies, Activity, Privacy, Settings, about 60 seconds idle, closed.
- **No IPv4 or IPv6 socket was created**, so there was no connection, no UDP and no name lookup.
- Only local sockets were used: the screen, D-Bus and pipes between processes. WebKit's network process also opened
  two sockets that read this computer's own routing table, which sends nothing out.
- Control: the same command showed the socket of a `curl` request to this computer.
- Not covered: what a separate system service might request after a message over D-Bus, import and export of
  settings, notifications, opening a file, and other distributions. It was one run.
