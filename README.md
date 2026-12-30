# Nearfold

A local-first desktop app that will find files in folders you choose. Free and open source, for
Windows first and Linux later.

**Status: early build.** On Windows you can choose folders, scan them, and find files by name or folder
with filters for type, size, date and folder, open them with their usual app or show them in their
folder. Programs and scripts are never opened. It shows what uses space, lists the largest files and finds
exact copies, and it never deletes anything. It cannot search inside files yet. The plan is in [docs/PLAN.md](docs/PLAN.md).

The index stays on your PC in `%LOCALAPPDATA%\io.github.anurag-handique.nearfold`. It holds names,
sizes, dates, and hashes of files checked for copies, not contents, and is not encrypted. "Delete index" in the app removes it.

## Build it on Windows

You need [Rust](https://rustup.rs) with the MSVC toolchain, the Microsoft C++ Build Tools with
"Desktop development with C++", and Node.js 22.12 or newer.

```
npm ci
npm run build
```

The app is then `target/release/nearfold.exe`. Linux has not been built or tested yet.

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

## Licence

MIT or Apache-2.0, at your choice. See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
