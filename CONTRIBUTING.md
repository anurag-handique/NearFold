# Contributing to Nearfold

Thank you for helping. Nearfold is an early build: [docs/FEATURES.md](docs/FEATURES.md) lists what is done and
what is open, and [docs/PLAN.md](docs/PLAN.md) says where it is going.

For a security problem, do not open an issue. Follow [SECURITY.md](SECURITY.md).

## Before you write code

For anything larger than a small fix, open an [issue](https://github.com/anurag-handique/NearFold/issues) first
and say what you want to change. Much of the plan has a settled design, and some choices are still open
(section 8 of the plan).

## Set up

You need:

- [Rust](https://rustup.rs), stable, 1.95 or newer
- Node.js 22.12 or newer
- **Windows:** the Microsoft C++ Build Tools with "Desktop development with C++", and the MSVC Rust toolchain
- **Ubuntu 24.04** (the Linux that has been tried):

  ```
  sudo apt-get install build-essential libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```

Then:

```
git clone https://github.com/anurag-handique/NearFold.git
cd NearFold
npm ci
npm run build
```

The first build takes some minutes. The program is `target/release/nearfold`, with `.exe` on Windows.

## While you work

| To | Run |
|---|---|
| Run the app and reload on changes | `npm run dev` |
| Work on the interface in a browser, with made-up files | `npm run dev:ui`, then open `http://localhost:5173/dev/` |
| Let the app read text inside documents | `node scripts/readers.mjs target/debug` for `npm run dev`, or `target/release` after `npm run build` |
| Test one Rust package | `cargo test --locked -p nearfold-core` |
| Test the interface | `npm run test:ui` |
| Make test folders | `cargo run --release -p nearfold-corpus -- --files 1000 --out <new or empty folder>` |

The app's own Rust package, `nearfold`, includes the built interface, so run `npm run build:ui` before you test
or lint it by itself.

Use generated or openly licensed files in tests. Never commit anyone's real documents, file names or paths.

## Before you open a pull request

```
cargo install cargo-deny --locked --version 0.22.3
npm run check
```

This runs the format, lint, type, test, licence and advisory checks, and needs a network connection for the
current security advisories. GitHub runs the same checks on Windows and Linux, and makes the
release build on `main`.

## Where things are

| Folder | Holds |
|---|---|
| `crates/core` | Scanning, search and the database. No interface code. Code for one operating system is in `platform/` |
| `crates/` (others) | One part each. Some are not connected to the app yet; [docs/FEATURES.md](docs/FEATURES.md) and the pull requests say which |
| `src-tauri` | The thin layer between the interface and the core |
| `ui` | The interface: React and TypeScript |
| `docs` | Plan, design, threat model and records. [docs/README.md](docs/README.md) says which to read |

## Rules that a change must keep

- Nothing about a person's files leaves their computer: not names, paths, contents or metadata. No telemetry,
  accounts, paid services or cloud.
- No file of a person is deleted, moved, renamed or overwritten without a preview and their approval.
- Indexed files are never run, and text inside them is never treated as instructions.
- The interface never touches the file system. Commands to it are narrow, check every argument and take IDs.
- Symlinks and junctions are not followed, and cloud-only files are not read.
- Long work never blocks the window and can be cancelled. One bad file never stops a scan.
- A released database migration is never changed. Add a new one.
- A new package needs its version and licence in [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md), in the same
  change. `deny.toml` and `scripts/check-npm-licenses.mjs` say which licences are accepted. Do not download
  models or other large files without the person's consent.
- No mock data, placeholder screens or features that do not work from end to end in the app.
- Say in the pull request what you tested, on which system, and what you did not test.

## Licence of your work

Nearfold is under the MIT or the Apache-2.0 licence, at the user's choice. Unless you state otherwise,
any contribution you intentionally submit for inclusion, as defined in the Apache-2.0 licence, is licensed
under both, without additional terms or conditions.
