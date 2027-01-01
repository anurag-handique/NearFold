# Interface design

The look, the screens and the rules for building them. The images are rough designs made to agree on
direction; the working app follows them but can differ in detail. The file names, sizes and dates in them are examples.
The real app must never ship sample data.

## Brand

![Brand board](design/brand-board.png)

- **Character:** calm, exact, quiet. It should feel like a good Windows tool.
- **Mark:** a strip of paper folded into an N, in two flat colours. Use
  [nearfold-mark.svg](design/nearfold-mark.svg). Keep clear space of a quarter of its width. Do not
  outline, tilt, round or add effects. The mark has not been checked against existing logos.
- **Name:** "Nearfold", one capital, one word.

## Colour

Colours, sizes and type are defined once, in [tokens.css](design/tokens.css). Components use the token
names and never a colour code.

| Token | Light | Dark | Use |
|---|---|---|---|
| `accent` | `#2b5f8f` | `#8cbbe6` | Main button, selected item, links, focus, progress |
| `accent-soft` | `#e1ebf5` | `#263b50` | Selected row, filter or navigation item |
| `window` | `#f3f4f5` | `#1b1d20` | Window background |
| `rail` | `#e9ebed` | `#151719` | Navigation rail |
| `surface` | `#ffffff` | `#232629` | Panels and inputs |
| `border` | `#d8dce0` | `#383d42` | Dividers only |
| `control-border` | `#7f8892` | `#7e8790` | Edges of buttons, inputs, tick boxes and switches |
| `text`, `text-muted` | `#1b1f24`, `#545d67` | `#eceef0`, `#a9b1b9` | Main and secondary text |
| `success`, `warning`, `danger` | `#2c6a3d`, `#825200`, `#a8302a` | `#86c795`, `#e0b060`, `#f09a92` | Status, always with an icon or words |

People can pick one of four accents: Fold blue, Pine, Clay or Graphite. Only one is used at a time, and
status colours stay the same.

The text and status pairs used in these designs were calculated and reach at least 4.5:1, and control
edges reach at least 3:1, in both themes and with all four accents. Those are the WCAG AA levels. Check again when a token
changes. High-contrast mode in Windows still needs testing on a real PC.

## Type, space and shape

- System font: Segoe UI Variable on Windows, the system font on Linux. The images use Open Sans as a
  stand-in, so letter widths will differ a little.
- Four sizes: 22 title, 16 heading, 14 body, 12 caption. Two weights: regular and semibold.
- Numbers in columns are right-aligned and use equal-width figures.
- Spacing in steps of 4. Rows are 32 high, or 28 with compact spacing. Corners are 4
  on controls and 8 on panels.
- Shadows only on menus and dialogs. No gradients and no decorative animation.
- Icons: Lucide, 16 in rows and 20 in navigation, with a line width of 1.75.

## Layout

- Use the normal Windows title bar, so snapping and window controls behave as expected.
- A narrow navigation rail with icons and names, then the content, then a thin status bar. The rail lists
  only screens that work and can shrink to icons only.
- The search box sits at the top left of the content, above the results, on every screen.
- While a model is downloaded or copied, the right end of the status bar shows its file name, a bar and the percentage,
  on every screen. Pressing it lists all downloads, each with Pause or Cancel.
- The hand pointer is on everything that can be clicked, set once in `controls.css`.
- In a line of a panel, the text keeps room for a few words. A control that does not fit beside it goes below it.
- The smallest window is 960 by 600. Below 1,100 wide, the details pane becomes a panel that opens over
  the table.
- Long folder paths are shortened in the middle, never at the end, and shown in full in the details pane.

## Screens

Every screen, menu and dialog is listed with its stage and feature IDs in [SCREENS.md](SCREENS.md), and
`design/gallery.html` shows them all on one page. The main ones are shown below.

Every image also exists in the other theme, in `design/screens/`.

### Welcome and Get started (stage 1b)
Shown once, before the folder choice. Welcome says what the app does; Get started gives the three steps.
Where documents cannot be read, the welcome line says "by its name" only.
![Welcome](design/screens/88-welcome-light.png)
![Get started](design/screens/89-get-started-light.png)

### First run (stage 1b)
One task: choose folders and start. States plainly what the app does and does not do.
![First run](design/screens/01-first-run-light.png)

### Overview (stage 1b, graphs added on 1 January 2027)
Answers four questions: is it working, what is covered, what uses space, what changed. Every figure and graph leads to the
screen that explains it.

- One line under the title says whether all folders are up to date. While a job runs, its panel with Pause and Cancel takes
  the place of that line and of Scan now.
- Graphs have one colour, the accent, and never a second axis. Only the last or highest value is written in the graph. The
  others show with the pointer or the arrow keys, and a hidden table gives a screen reader all of them.
- Nothing is estimated. A graph without enough measurements is a short line of text that says when it starts.
- Each part loads by itself. One that fails says so and can be tried again; the rest stay.
- In a narrow window or with large text the rows fold: four figures become two by two, and graphs go below each other.

![Overview](design/screens/02-overview-light.png)

### Files (stage 1b, copies in 1c)
The main screen. Results update as the person types. The matched part of the name is bold.
![Files, light](design/screens/03-files-light.png)
![Files, dark](design/screens/03-files-dark.png)

### Storage and duplicates (stage 1c)
Shows where copies are. It has no delete button, by design.
![Duplicates](design/screens/04-storage-duplicates-light.png)

### Activity (stage 1b)
Every skipped item has a plain reason and something the person can do.
![Activity](design/screens/05-activity-light.png)

### Privacy (stage 1b)
States facts, including the awkward ones: the index is not encrypted, and the Windows web component is
outside our control. What was measured is in [NETWORK.md](NETWORK.md) (PRV-04).
![Privacy](design/screens/06-privacy-light.png)

### States and components
![States](design/screens/07-states-light.png)
![Components](design/screens/08-components-light.png)

### Settings (sections appear stage by stage)
Sections on the left, choices on the right, applied at once. Themes are shown as small pictures and modes
as cards. Every choice and default is in [SETTINGS.md](SETTINGS.md).
![General](design/screens/11-settings-general-light.png)
![Appearance, light](design/screens/12-settings-appearance-light.png)
![Appearance, dark](design/screens/12-settings-appearance-dark.png)
![Folders and scans](design/screens/13-settings-folders-light.png)
![Performance modes](design/screens/14-settings-performance-light.png)
![Shortcuts](design/screens/15-settings-shortcuts-light.png)

### Later: Ask (stage 3) and Organise (stage 4)
Direction only, except that Collections is built, and Organise is built but switched off. The rail can still gain
Knowledge and Ask, each only once it works. Menu items, tabs and settings for later features follow the same rule.
![Ask](design/screens/09-later-ask-light.png)
![Organise](design/screens/10-later-organise-light.png)
![Assistant settings](design/screens/16-later-settings-assistant-light.png)

## Keyboard

| Key | Action |
|---|---|
| Ctrl+K | Go to search from anywhere |
| Down, Up | Move through results; Down from the search box enters the table |
| Enter | Open the file. For programs and scripts, show it in its folder |
| Ctrl+Enter | Show in folder |
| Escape | Clear the search, or close the open panel |
| Ctrl+1 to Ctrl+5 | Overview, Files, Storage, Activity, Privacy |
| Ctrl+I | Show or hide the details pane |
| Ctrl+B | Show or hide the navigation names |
| Ctrl+Shift+K | Quick actions |
| Ctrl+Shift+P | Pause or resume scanning or finding copies |
| Ctrl+, | Settings |

Focus is always visible: a 2-pixel accent outline with a 2-pixel gap.

## Writing on screen

- Name a button after what it does: "Move 4 files", not "Confirm".
- An error says what happened, what it means for the person's files, and what to do next.
- Say what is known. Show "9,640 files checked", not a made-up percentage.
- Never write "100% secure", "safe to delete", or any speed or accuracy claim that was not measured.
- Sentence case everywhere. No exclamation marks.

## Building a screen

1. Read the feature's "done when" line in [FEATURES.md](FEATURES.md) and its calls in [CONTRACTS.md](CONTRACTS.md).
2. Use tokens and shared components. If a new colour or size seems necessary, change the tokens first.
3. Build all the states: loading, empty, error, permission denied, and drive not connected.
4. Show skeleton rows only after 300 ms. Keep old results visible while new ones load.
5. Draw only the visible rows of a long table.
6. Check it in light and dark, at 100% and 200% scaling, by keyboard alone, and with Narrator.
7. Compare it with the image here. If the build is better, update the image.

Do not add: a second accent colour, purple or glowing "AI" styling, large empty cards, decorative
pictures, or navigation items for features that do not exist yet.
