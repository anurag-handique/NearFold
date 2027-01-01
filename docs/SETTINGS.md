# Settings

Every setting, its choices, its default and the stage in which it first appears. A setting is added to
the app only when it works, so early versions show fewer sections than the design images.

## Rules

- A change applies at once, with no Save button. Only text boxes save when the person leaves them.
- Defaults are the private, quiet and safe choice. Anything that uses the network starts off.
- Settings are stored in the local database (`app_settings`) and are never sent anywhere.
- An unknown key or a value outside the listed choices is refused in Rust, and the default is used.
- Some protections are not settings, because turning them off would break a promise: previews before
  changes, no overwriting, not following links, not downloading cloud files, and saying when there is
  not enough evidence. The screen shows them as "Always".
- Changing a setting never changes a user's files.

## Modes at a glance

| Mode | Choices | Default |
|---|---|---|
| Theme | Match the system, Light, Dark | Match the system |
| Performance | Eco, Balanced, Performance | Balanced |
| Row spacing | Comfortable, Compact | Comfortable |
| Navigation | Icons and names, icons only | Icons and names |
| Answer style (stage 3) | Short, Normal, Detailed | Normal |
| Suggest file changes (stage 4) | Never, Ask first | Never |

When Windows high contrast is on, it replaces the theme and accent colour.

## General

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Open when Windows starts | On, off | Off | 2 | `general.autostart` |
| Open to | Overview, Files, last screen | Overview | 1b | `general.startScreen` |
| Remember window size and position | On, off | On | 1b | `general.rememberWindow` |
| Double-click a result | Open, show in folder | Open | 1b | `general.doubleClick` |
| Show file extensions | On, off | On | 1b | `general.showExtensions` |
| Dates and sizes | Same as the system, fixed formats | Same as the system | 1b | `general.formats` |
| App language | English, others when translated | English | When a second language exists | `general.language` |

## Appearance

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Theme | Match the system, Light, Dark | Match the system | 1b | `appearance.theme` |
| Accent colour | Fold blue, Pine, Clay, Graphite | Fold blue | 1b | `appearance.accent` |
| Row spacing | Comfortable, Compact | Comfortable | 1b | `appearance.density` |
| Text size | 100, 115, 130, 150% | 100% | 1b | `appearance.textSize` |
| Details pane | On, off | On | 1b | `appearance.detailsPane` |
| Navigation | Icons and names, icons only | Icons and names | 1b | `appearance.sidebar` |
| Reduce motion | Same as the system, on | Same as the system | 1b | `appearance.reduceMotion` |

## Search

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Sort results by | Best match, name, size, date | Best match | 1b | `search.sort` |
| Include files from offline drives | On, off | On | 1b | `search.includeOffline` |
| Search inside documents | On, off | On; off for an index made before this existed, until the person agrees | 2 | `search.contents` |
| Read scanned pages | Off, English, English and Hindi | Off | 2 | `scan.ocr` |
| Read text in photos | On or off; shown when scanned pages are read, and uses the same languages | Off | 2 | `scan.photos` |
| Remember recent searches | On, off; with a clear button | Off | 2 | `search.history` |
| Search by meaning | On, off; needs a search model and "Search inside documents" | Off | 3 | `search.meaning` |

## Folders and scans

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Folders | Add, remove, pause each one | None | 1b | stored in `scan_roots` |
| Check for changes when the app opens | On, off | On | 1b | `scan.onOpen` |
| Scan by itself | Off, every so many hours, every day or every week at a time | Off | 6 | `scan.schedule`: `off`, `hours:6`, `day:12:30`, `week:0:12:30` (0 is Monday) |
| Only when I am away for | Any time, 5, 15, 30 or 60 minutes. Windows only | Any time | 6 | `scan.scheduleIdle` |
| Also on battery | On, off | Off | 6 | `scan.scheduleBattery` |
| Skip system, program and cache folders | On, off with a warning | On | 1b | `scan.skipSystem` |
| Skip hidden files | On, off | On | 1b | `scan.skipHidden` |
| Skipped names and file types | Editable list | Common temporary types | 1b | stored in `exclusions` |
| Watch folders for changes | On, off for each folder | Off | 6 | stored in `scan_roots` |
| Links and cloud-only files | Always protected | Always | 1a | not a setting |

## Performance

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Mode | Eco, Balanced, Performance | Balanced | 2 | `performance.mode` |
| Use Eco on battery | On, off | On | 4 | `performance.ecoOnBattery` |
| Pause when a full-screen app is open (Windows only) | On, off | On | 4 | `performance.pauseFullScreen` |
| Quiet hours | Off, or a start and end time such as `22:00-07:00` | Off | 4 | `performance.quietHours` |
| Memory for reading documents | Automatic, 1 GB, 512 MB, 256 MB | Automatic | 4 | `performance.memoryLimit` |
| Read one drive at a time | On, off | On | 2 | `performance.oneDrive` |

What each mode does is in [CONTRACTS.md](CONTRACTS.md), and its measured load is in
[PLAN.md](PLAN.md). Files the person has just approved for moving are moved even in quiet hours. The limit
on memory is for each of the programs that read documents, and up to three of them work on one scanned PDF. It
can only lower what they may use without it: 1.5 GB for PDF pages and 1 GB for the others. It does not count the
app itself. "Read one drive at a time" is not built and not shown: one job runs at a time already, but a check
for copies can still read files on two drives together.

## Notifications

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| A long scan has finished | On, off | Off | 2 | `notify.scanDone` |
| Something needs attention | On, off | On | 2 | `notify.problems` |
| Show folder names in notifications | On, off | Off | 2 | `notify.showNames` |
| Reminders from documents | On, off | Off | 6 | `notify.reminders` |

Notifications name a folder only when the person allows it, because they can appear on a locked screen.
They never hold a file name. There is at most one for each run of the queue, and none while Nearfold's
window is in front. "Long" means the jobs took a minute or more together. "Needs attention" means items that
could not be read and are more than at the last scan of that folder, a job that failed, or a damaged index.

## Privacy and data

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Hide folder names in logs | On, off | On | 1b | `privacy.redactLogs` |
| Remember files I open | On, off, with a clear button. Off also clears the list | On, decided in D-16 | 4 | `privacy.rememberOpened` |
| Remember where files were | On, off. Off also clears what is remembered | On, like D-16 | 6 | `privacy.rememberMoved` |
| Private folders | Add, remove. Recent files leaves them out; search does not | None | 4 | stored in `private_folders` |
| Delete the index | Button with confirmation | | 1b | action |
| Move the index to another drive | Button | | 6 | action |
| Export settings, import settings | Buttons | | 2 | action |
| Look for a newer version at each start | On, off. In About, beside the button Check now | Off, D-28 | 7 | `privacy.updateCheck` |

Downloading an AI model is not a setting: each download is asked for, with its size, licence and site (D-19).

Deleting the index also deletes the folder list, the skip rules and these settings.

An exported file holds the choices on this page. It never holds approved folders, and skip rules only when
the person switches that on, with a warning, because they can hold folder names. Importing shows every change
first. Settings that would hide or skip less than now need a separate yes.

The Privacy screen shows the facts. This section holds the controls, and each links to the other.

## Shortcuts

| Setting | Choices | Default | Stage | Key |
|---|---|---|---|---|
| Shortcuts | Other keys for each action, with "Reset all" | The usual keys | 4 | `shortcuts.keys` |

Every shortcut is listed. Enter and Esc cannot be changed. New keys need Ctrl, and keys that another action
or text editing uses are refused with the reason. The value names only what was changed, such as
`search:ctrl+j`. Shortcuts work only while Nearfold is in front.

## Voice (stage 5)

| Setting | Choices | Default | Key |
|---|---|---|---|
| Talk to Nearfold | On, off; needs a speech model | Off | `voice.on` |
| Language you speak | English, Hindi; one at a time | English | `voice.language` |
| Read answers aloud | On, off; uses a downloaded voice, or else one of this PC | Off | `voice.read` |

The microphone and speaker are the ones the system uses by default. Talking starts with the Talk button or Ctrl+Space,
only while Nearfold is in front, and that shortcut cannot be changed. Downloading a speech model is not a setting: each
download is asked for, like other models.

## Assistant (stage 3)

| Setting | Choices | Default | Key |
|---|---|---|---|
| Answer questions about your files | On, off; needs a model | Off | `assistant.on` |
| Model | Fast (Gemma 4 E2B), Careful (Qwen3.5 4B) | Fast | `assistant.model` |
| Answer style | Short, Normal, Detailed | Normal | `assistant.style` |
| How answers should sound | Text, up to 2,000 characters | Empty | `assistant.preferences` |
| Suggest names and folders | Never, ask first | Never | `assistant.suggestChanges` |

Not built yet:

| Setting | Choices | Default | Key |
|---|---|---|---|
| Unload when idle for (now always 5 minutes) | 5, 10, 30 minutes, never | 5 minutes | `assistant.unload` |
| Keep question history (now never kept) | Off, 7, 30, 90 days, with a clear button | Off | `assistant.history` |

"How answers should sound" shapes tone and format only. It cannot grant permissions or switch off approval.

## Voice (stage 5)

| Setting | Choices | Default | Key |
|---|---|---|---|
| Use voice | On, off | Off | `voice.enabled` |
| Microphone and speaker | Installed devices | Windows default | `voice.devices` |
| Hold to talk | A key combination | None | `voice.pushToTalk` |
| Read answers aloud | On, off | Off | `voice.speak` |

## About

The version, the licences of every included part, and the check for a newer version (D-28). The button to reset all
settings is in Privacy and data. Resetting keeps the
folders, the skip rules and the index.
