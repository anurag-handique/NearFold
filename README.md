# Nearfold

A local-first desktop app that finds files in folders you choose. Free and open source, for
Windows and Linux.

**Status: early build, not released.** On Windows you can choose folders, scan them, and find files by name or folder
with filters for type, size, date and folder, open them with their usual app or show them in their
folder. Programs and scripts are never opened. It shows what uses space, lists the largest files and finds
exact copies, and it never deletes anything.

It also searches the text inside PDF, Word, Excel, PowerPoint, text and code files, lists what is in a ZIP file, and
finds music and videos by title, artist, length and format. If you switch it on, it reads scanned PDF pages and the
text in JPG and PNG pictures, which can contain mistakes. You can save searches, give files tags, notes and
bookmarks, and compare similar documents.

It can also show the tables in Word, Excel, CSV and PDF files, search inside ZIP files and extract them, group likely
versions of a document, list names and dates it finds, map your storage, scan at set times, and export reports. It watches
folders, suggests names and folders, searches code, keeps encrypted copies in a vault, listens to spoken requests and
transcribes recordings. These are new and have not been tried by hand on Windows: see [docs/untested](docs/untested/README.md).

Search by meaning and answers to questions about your documents are built, but tried on Linux only. They are off
until you switch them on and add a model file yourself; everything else works without them. Answers show their sources
and can be wrong. What is done is in
[docs/FEATURES.md](docs/FEATURES.md), and the plan is in [docs/PLAN.md](docs/PLAN.md).

The index stays on your PC in `%LOCALAPPDATA%\io.github.anurag-handique.nearfold`. It holds names,
sizes, dates, hashes of files checked for copies, your tags and notes, and, while "Search inside documents" is on, the
text of your documents. It is not encrypted; only the files you put in the vault are. "Delete index" in the app removes it.

## Text inside documents

The app offers this only when two more programs are next to it. After `npm run build`:
`node scripts/readers.mjs target/release`. The first build takes some minutes.

## Network

Nearfold uses the network for two things only, and only when you ask: **Download** beside an AI or speech model, and
**Check now** for a newer version, which you can also switch on for each start. Everything else, AI included, works offline. What was measured, and how to repeat it, is in
[docs/NETWORK.md](docs/NETWORK.md).

## Build it on Windows

You need [Rust](https://rustup.rs) with the MSVC toolchain, the Microsoft C++ Build Tools with
"Desktop development with C++", and Node.js 22.12 or newer.

```
npm ci
npm run build
```

The app is then `target/release/nearfold.exe`. `npm run bundle` makes an installer:
see [docs/RELEASE.md](docs/RELEASE.md).

On Linux the tests pass and the app opens and scans, tried on Ubuntu 24.04 in a cloud container only.

## Check it

```
cargo install cargo-deny --locked
npm run check
```

This runs every format, lint, type, test, licence and advisory check. It needs a network connection,
because it fetches the current security advisories.

`crates/corpus` makes repeatable test folders. It writes only to a new or empty folder:

```
cargo run --release -p nearfold-corpus -- --files 1000 --out C:\path\to\new-folder
```

## Contributing and security

How to set up, check and send a change: [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem in
private: [SECURITY.md](SECURITY.md). Release notes: [CHANGELOG.md](CHANGELOG.md).

## Licence

MIT or Apache-2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
