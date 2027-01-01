# Nearfold planning documents

The app was called FilePilot until 30 December 2026, and the project folder keeps that name
for now. What is built and proven is in [FEATURES.md](FEATURES.md).

## Where to start

| You are | Read first | Then |
|---|---|---|
| Anyone new | [PLAN.md](PLAN.md) | [ARCHITECTURE.md](ARCHITECTURE.md) |
| Using the app | [manual/](manual/README.md) | |
| Going on with the work | [HANDOVER.md](HANDOVER.md) | [PLAN.md](PLAN.md) |
| Choosing what to work on | [NearFold-Tracker.xlsx](NearFold-Tracker.xlsx) | [FEATURES.md](FEATURES.md) |
| On a team | [TEAMS.md](TEAMS.md) | [CONTRACTS.md](CONTRACTS.md) |
| Writing code | [STRUCTURE.md](STRUCTURE.md) | [schema.sql](schema.sql) |
| Designing or building a screen | [DESIGN.md](DESIGN.md) | [SCREENS.md](SCREENS.md), [design/tokens.css](design/tokens.css) |
| Adding a setting | [SETTINGS.md](SETTINGS.md) | [CONTRACTS.md](CONTRACTS.md) |
| Settling a choice | [DECISIONS.md](DECISIONS.md) | PLAN.md section 8 |
| Reviewing safety or privacy | [THREAT-MODEL.md](THREAT-MODEL.md) | [ARCHITECTURE.md](ARCHITECTURE.md) |
| Testing by hand | [untested/](untested/README.md) | [FEATURES.md](FEATURES.md) |
| Making an installer | [RELEASE.md](RELEASE.md) | [NETWORK.md](NETWORK.md) |
| Adding a package | [DEPENDENCIES.md](DEPENDENCIES.md) | |

## Which file is the authority

- What the product must do, and in which stage: `FEATURES.md`.
- Progress, owners and dates: the workbook. Status is kept there only.
- Settings, defaults and keys: `SETTINGS.md`.
- Colours, sizes and type: `design/tokens.css`.
- Tables and columns: `schema.sql`.
- Calls between the interface and the core: `CONTRACTS.md`.
- Versions and licences: `DEPENDENCIES.md`.

If a feature changes, change `FEATURES.md` and the workbook together.

## Where this plan differs from the handover document

| Handover | This plan | Why |
|---|---|---|
| Product name "not selected" | Nearfold | Chosen on 30 December 2026, because FilePilot clashed with an existing app: see D-01 |
| The acceptance checklist (section 22) covers names and metadata only | Adds document text search, storage views, privacy settings and content-free logs | Section 14 lists these as required in the MVP |
| OCR "possibly optional" in the MVP | Optional, in stage 2 | It must not hold up the MVP |
| Duplicates and storage split between phases 1 and 4 | Exact duplicates and basic storage in stage 1c; the rest in stage 4 | Section 14 puts the basic versions in the MVP |
| Installers in phase 7 | Basic installers in stage 1c; signing and updates in stage 7 | The MVP must launch on both systems |
| Linux support as a phase 0 check | Linux tests from stage 0, and no support claim until tested | Project instructions |
| Tailwind CSS as a candidate | Plain CSS with shared tokens | Already decided in `DEPENDENCIES.md` |

To try the design, open [demo/nearfold-demo.html](demo/nearfold-demo.html) in a browser. It uses made-up files and reads nothing on the PC.
