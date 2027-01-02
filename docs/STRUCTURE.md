# Folder structure and setup

This is the target layout, planned before the code; what exists today is in section 5 of
[PLAN.md](PLAN.md). Built differently: inside `core`, copies, storage, the job queue and the organiser are single files
rather than folders, the readers for documents are crates of their own (`extract-office`, `extract-pdf`,
`media-info`), so are the parts for AI, search by meaning, tables, ZIP files, links, rules, watched folders, code, the vault, speech
and reports (all connected, see [HANDOVER.md](HANDOVER.md)), and there is no `CODEOWNERS` or `NOTICE` file. A folder is created when its first real file is written, so the repository
never contains empty placeholders.

```
filepilot/
  Cargo.toml                    Rust workspace
  package.json                  interface tooling and shared scripts
  deny.toml                     allowed licences and advisories          QA
  README.md  LICENSE-MIT  LICENSE-APACHE        decision D-02
  .github/
    workflows/                  checks on Windows and Linux              QA
    CODEOWNERS                  who reviews which folder                 QA
  crates/
    core/                       no Tauri or interface dependency
      migrations/               0001_init.sql, then forward only         CORE
      src/
        policy/                 roots, exclusions, link rules            SAFE
        scanner/                walk, writer, rescan, jobs               CORE
        db/                     connections, migrations, queries         CORE
        search/                 query building, filters                  CORE
        duplicates/             stage 1c                                 CORE
        storage/                stage 1c                                 CORE
        operations/             stage 4: plan, run, log, undo            SAFE
        platform/               windows.rs, linux.rs                     CORE
      tests/                    scan, rescan, search, permissions, links
      benches/                  stage 1c                                 QA
    protocol/                   stage 2: messages shared with workers    DOCS and CORE
    extract-worker/             stage 2: separate process                DOCS
    assistant/ answer-check/    stage 3: retrieval, citations, tools     AI, reviewed by SAFE
    name-match/                 spoken and misspelt names                CORE
    pieces/                     cleans text and cuts it into pieces      CORE
    model-runner/               stage 3: separate process                AI
    model-store/ vector-search/ stage 3: model files, vectors            AI
    speech/                     speech to text, in a process of its own  AI, reviewed by SAFE
    vault/                      the encrypted copies                     SAFE
    model-download/             the only code that uses the network  AI, reviewed by SAFE
    corpus/                     generates test folders; never shipped    QA
  src-tauri/
    src/commands/               thin, validated, one file per area       SAFE
    capabilities/               the smallest set of permissions          SAFE
    tauri.conf.json
  ui/
    src/
      app/                      frame, navigation, shortcuts             UI
      features/                 overview, files, storage, activity,
                                privacy, settings, ask, collections;
                                later knowledge                   UI
      shared/                   components, tokens, formatting           UI
      bridge/                   the only code that calls Tauri           UI and SAFE
    tests/                                                               UI
  docs/                         these documents
```

Naming: Rust files and folders use `snake_case`, React components use `PascalCase.tsx`, and other
interface files use `kebab-case`. User data never lives in the repository; the index sits in the
per-user application data folder.

## What building needs

Approved and installed on the Windows development PC on 30 December 2026. Versions were read from the package registries on 30 December 2026.

| Tool | Version | Why |
|---|---|---|
| Rust, MSVC toolchain | 1.95 or newer | `cargo-deny` 0.22.3 needs 1.95; the Tauri dialog plugin needs 1.94 |
| Microsoft C++ Build Tools | "Desktop development with C++" | Required by Tauri on Windows |
| WebView2 runtime | Normally present on Windows 10 (1803+) and 11 | Shows the interface |
| Node.js | A current long-term support release, 22.12 or newer | Vite 8 and Vitest 5 |
| Git | Any current version | The folder is already a Git repository |
| On Linux | `libwebkit2gtk-4.1-dev` and the other packages in the Tauri guide | Shows the interface |

Source: [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). AI models are not part of setup.
