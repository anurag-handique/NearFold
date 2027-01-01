# How to change this manual

- One chapter per file. Edit only the chapter that changed. A new chapter also needs a line in
  [README.md](README.md).
- **Bold** words are copied from the screen. When a label changes in the app, search for it here.
- Write what the app does now. Say plainly what is off by default or not tried.
- **Renaming the app:** the name is written as `Nearfold`. Replace it in one go:
  `sed -i 's/Nearfold/NewName/g' docs/manual/*.md`
  The data folder path in chapter 10 is lower case and changes only if the app identifier changes.

## Where to check each chapter

| Chapter | Code |
|---|---|
| 01 | `ui/src/features/onboarding`, `ui/src/features/profile`, `docs/RELEASE.md` |
| 02, 04 | `ui/src/features/files`, `recent`, `collections` |
| 03 | `ui/src/features/files`, `documents`, `crates/extract-office/src/kind.rs` |
| 05 | `ui/src/features/storage` |
| 06 | `ui/src/features/organise` |
| 07 | `ui/src/features/collections`, `knowledge`, `dialogs/Export.tsx` |
| 08 | `ui/src/features/ask`, `settings/AiSection.tsx` |
| 09 | `ui/src/features/voice`, `settings/VoiceSection.tsx` |
| 10 | `ui/src/features/privacy`, `recent/RecentPrivacy.tsx` |
| 11 | `ui/src/shared/settings.ts`, `ui/src/app/shortcuts.ts` |
| 12 | `ui/src/features/scan-text.ts`, `activity` |
| 13 | `docs/untested` |
