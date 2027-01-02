# Interface design

The look, the screens and the rules for building them. The images are rough designs made to agree on
direction; the working app follows them but can differ in detail. The file names, sizes and dates in them are examples.
The real app must never ship sample data.

## Brand

![Brand board](design/brand-board.png)

- **Character:** calm, exact, quiet. It should feel like a good Windows tool.
- **Mark:** a strip of paper folded into an N, in two flat colours. Use
  [neofile-mark.svg](design/neofile-mark.svg). Keep clear space of a quarter of its width. Do not
  outline, tilt, round or add effects. The mark has not been checked against existing logos.
- **Name:** "Neofile", one capital, one word.

## Colour

Colours, sizes and type are defined once, in [tokens.css](design/tokens.css). Components use the token
names and never a colour code.

| Token | Light | Dark | Use |
|---|---|---|---|
| `accent` | `#2b5f8f` | `#8cbbe6` | Selected item, links, focus, progress |
| `accent-fill` | `#2b5f8f` | `#377ab8` | Main buttons, switches and other things with white on them |
| `accent-soft` | `#e1ebf5` | `#263b50` | Selected row, filter or navigation item |
| `window` | `#f3f4f5` | `#1b1d20` | Window background |
| `rail` | `#e9ebed` | `#151719` | Navigation rail |
| `surface` | `#ffffff` | `#232629` | Panels and inputs |
| `border` | `#d8dce0` | `#383d42` | Dividers only |
| `control-border` | `#7f8892` | `#7e8790` | Edges of buttons, inputs, tick boxes and switches |
| `text`, `text-muted` | `#1b1f24`, `#545d67` | `#eceef0`, `#a9b1b9` | Main and secondary text |
| `success`, `warning`, `danger` | `#2c6a3d`, `#825200`, `#a8302a` | `#86c795`, `#e0b060`, `#f09a92` | Status, always with an icon or words |

### Chart colours

Seven colours, and a grey for the rest, are for the parts of charts and their bars only. Text, icons,
buttons, links and selection never use them. They do not change with the accent.

| Token | Light | Dark | File type that has it |
|---|---|---|---|
| `chart-1` | `#2a78d6` | `#3987e5` | Archives |
| `chart-2` | `#1baf7a` | `#199e70` | Images |
| `chart-3` | `#eda100` | `#c98500` | PDF documents |
| `chart-4` | `#4a3aa7` | `#9085e9` | Video |
| `chart-5` | `#e87ba4` | `#d55181` | Other |
| `chart-6` | `#008300` | `#008300` | Code and configuration |
| `chart-7` | `#e34948` | `#e66767` | Audio |
| `chart-rest` | `#b9c0c8` | `#5d656d` | Everything else |

A type without a colour of its own takes one that is free in that chart. Every coloured part is named in
words beside the chart, because some of these colours are below 3:1 on a white panel and colour alone
would not be enough.

People can pick one of ten accents or any other colour. Only one is used at a time, and status colours stay the same.
A colour that could not be read is made lighter or darker until it can.

### Themes

Neofile Light and Neofile Dark are the tables above and stay the default. Ten more themes change only the
surfaces, borders and text (`ui/src/shared/themes.css`): Paper, Sand, Snow, Midnight, Slate, Forest, Plum, Ember and two
with high contrast. A person's own theme is five colours, and the rest is worked out from them. No theme has gradients,
pictures or movement. `ui/tests/themes.test.ts` checks the contrast of every ready theme with every accent.

The text and status pairs used in these designs were calculated and reach at least 4.5:1, and control
edges reach at least 3:1, in every ready theme and with every accent. Those are the WCAG AA levels. Check again when a token
changes. High-contrast mode in Windows still needs testing on a real PC.

## Type, space and shape

- System font: Segoe UI Variable on Windows, the system font on Linux. The images use Open Sans as a
  stand-in, so letter widths will differ a little.
- Four sizes: 22 title, 16 heading, 14 body, 12 caption. Two weights: regular and semibold.
- Numbers in columns are right-aligned and use equal-width figures.
- Spacing in steps of 4. On a page: 8 inside a group, such as a title and its line, 16 between groups of one part, and 24
  between parts. Rows are 32 high, or 28 with compact spacing. Corners are 4
  on controls and 8 on panels.
- Shadows only on menus and dialogs. No gradients and no decorative animation. The first-run pages are one
  exception, see Welcome below. The other is the Overview while no folder is added: the mark as a smooth folded strip above waves of dots
  that roll towards the person, a little blurred and rising under the pointer, drawn with WebGL 2. It stands still with reduced motion, in Eco, and while another window
  is in use. Without WebGL 2 the plain mark is there.
- Icons: Lucide, 16 in rows and 20 in navigation, with a line width of 1.75.

## Layout

- On Windows the app draws the title bar, with the menus, the search box and the profile in it. Dragging, double click and
  the three window buttons work as in any app. On Linux the title bar is the one of the system.
- The menus of the title bar are Actions, View, Go and Help. Pointing at one opens it and leaves the keyboard where it was. A
  press keeps it open. Actions has everything that can be started, so the Overview has no buttons for it where the app draws the bar.
- Beside the profile are icon buttons: Scan now, which is Pause or Resume while something runs, and those for the size of the navigation (each press gives the next of three: icons only; small, names below; full, names beside), the details pane (only on Files, which has one; marked while it is open, dashed while it is hidden), quick actions, the theme, alerts, and Settings.
  The app lock, when there is one, is at the left end of the status bar. A dot on the bell says that there are alerts. In a narrow window quick actions and the theme are only in the menus.
- Quick actions are one list under a box to type in, in three groups: Do, Go to, and the app itself. One line is marked, by the
  mouse or the keys. Escape or a press outside closes it. Dialogs with something to fill in do not close by a press outside.
- A narrow navigation rail with icons and names, then the content, then a thin status bar. The rail lists
  only screens that work and can shrink to icons only.
- The right edge of the navigation and the left edge of the details pane in Files can be dragged, moved with the arrow keys, or
  double-clicked for the usual width. The widths are remembered, and "Reset panel widths", beside the last scan in the status bar and in View once a width was changed, puts both back. A navigation made
  wide has its names beside the icons; made narrow, only the icons. Once the person made the pane wide, its buttons are in one row and as wide as their words, and a
  narrow list leaves out the folder, so that the file names keep their room.
- The text of a code file is shown as an editor shows it: its language as the heading, a narrow column of line numbers, its own
  spaces, and a few colours. The language comes from the file name, or from how the text begins (`<?xml`, `<!doctype html>`, `#!`).
  Nothing is run or reformatted. Lines can be wrapped with a button, and are from the start when one is very long.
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
Shown once, before the folder choice. Redesigned on 1 January 2027; the preview is
`design/welcome-options/welcome-windows.html`, and the images in `design/screens/` still show the older pages.

- Welcome is a tour of about 25 seconds. The words are on the left, and a drawing of the app's window moves on the right.
  A thin bar fills under short messages; then Get started takes its place and the tour goes on at half the speed.
- The first run is silent. The start page, which shows while no folder is added, opens with a short sound, once each time the app
  is opened. A felt piano plays two warm chords, and its four notes go up, down and up, as the strokes of the N do. The app works
  it out from plain waves (`overview/welcome-sound.ts`), so there is no audio file. It follows the volume of the system. No other
  page makes a sound by itself.
- With the sound, the mark unfolds: a closed strip opens into the N and lies flat with the second chord, and then the name
  appears. With reduced motion or in Eco it is simply there. It happens once each time the app is opened.
- There is no Skip or Pause, and the feature names are labels, by the owner's choice.
- AI is named on every page from Welcome to the start page: what it does. That it runs on the PC is said once, on the first
  page, and that it needs a model is said where it is set up, before anything is downloaded. A build without the AI
  programs says nothing about it in Welcome and the steps. The line on the start page is always there, by the owner's
  choice.
- The lock page shows the person's picture and name and one field for the password or the recovery key, over the waves of
  the start page, without the mark and blurred. Windows Hello is a link under the field. Without a profile the mark of the
  app takes the place of the picture. From Enter until the first screen is ready, a spinner is in the place of the field.
- Only features of this build are shown. The files in the pictures are examples.
- The messages over the bar are a greeting. Nothing is prepared while it fills.
- Get started shows the three steps on the window colour, with no card. They play once, and wait as soon as the person
  presses Continue or Back. The steps themselves are not buttons. Each gets a tick when it is over, the last one too. The pictures use the chart colours for file types.
- The folder choice and the first scan are hidden for now (`firstRun` in `Onboarding.tsx`). After the three steps come the
  profile and password pages, then the Overview, where the first folder is added. The points about them say how they were.
- The development app has "Test: Welcome" in the Actions menu that shows all of this again. Builds do not have it.
- After the folders, and while the index is built, come the profile, password and recovery key pages (D-31). They are split like
  Welcome: on the left the words, the three numbered steps, the buttons and the index progress; on the right the fields on
  the soft accent colour, with no cards. The preview is `design/profile-options/profile-options.html`, option 3.
- The folder choice and the first scan are two centred pages with no panels: large folders with one dashed tile to add more, then the mark, a bar and
  the number of files checked. With more than seven folders they become one compact list that scrolls. The bar has no percentage, because the total is not known. Chosen from `design/folder-options/`.
- These pages may use movement, shadows and the chart colours in pictures. The rest of the app may not, except the Overview without folders.
- With reduced motion, in Settings or in the system, nothing moves, Get started is there at once, and the scenes only change.

### First run (stage 1b)
One task: choose folders and start. States plainly what the app does and does not do.
![First run](design/screens/01-first-run-light.png)

### Overview (stage 1b, made minimal on 1 January 2027)
A summary, not a report: is it working, what is covered, what uses space, what to look at next. The history,
the drives and old files are on the Storage screen.

- Under the storage bar, beside the Ask bar, are up to three rings in the chart colours, for what the bar does not say: when the
  files were last changed, the size of each folder (with two folders or more), and how much of the documents a search can read.
  Each has its title and a list with every part named and its share beside it. The Ask bar takes the room they leave
  and is level with their middle. "Search inside" counts every file, so those found by name only are shown too.
- Under the Ask bar are three ready questions, each asked with one click.
- One line under the title says whether all folders are up to date. While a job runs, the same line says what is done and
  offers Cancel, and a thin bar fills the space under the header. Nothing below moves.
- The bar covers all folders of a scan. It does not start again for each one.
- Under that, a place to ask. Until AI is set up, one short note says what it can do. "Not now" closes it for good.
  Without a title bar of the app's own, beside it are three buttons for what can be done without words: Summarise a folder, Organise files and Find
  copies. Each opens its screen and starts nothing by itself.
- An open page without boxes. One number, the space used, then one bar of what uses it in the chart colours. The list
  under the bar gives each part its percentage, then its size and files. The percentages add up to 100. "3 folders" leads to the folders in Settings.
- Three lists: dates coming up, what is worth a look, and recent files. Each line is one button: a date or a suggestion opens
  its screen, a file opens.
- Coming up shows what a document says is due, ends or renews, soonest first, and only when documents are read. It names the
  file and never guesses more, such as that it is a payment. A date within 7 days stands out, in words as well as colour.
- Each part loads by itself. One that fails says so and can be tried again; the rest stay.
- In a narrow window or with large text the rows fold.

![Overview](design/screens/02-overview-light.png)

### Files (stage 1b, copies in 1c)
The main screen. Results update as the person types. The matched part of the name is bold.
![Files, light](design/screens/03-files-light.png)
![Files, dark](design/screens/03-files-dark.png)

### Storage and duplicates (stage 1c)
Shows where copies are. It has no delete button, by design.
![Duplicates](design/screens/04-storage-duplicates-light.png)

### Activity (stage 1b)
Every skipped item has a plain reason and something the person can do. A job that runs is a row of the same list, with a thin
bar on its lower edge, and keeps the row when it ends, so that the page does not move.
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

### Ask page (2 January 2027)
Laid out as chat apps are. Before a question: a heading, one box in the middle and ready questions under it. After: each
question with its answer and sources, and the box at the bottom. Inside the box are icons for the folder and for what to do,
and the send button, which becomes Stop. Stop ends the model's work and says so. It is laid out like Claude on the web: a column on the right lists the
conversations, kept until Neofile closes. It is closed to begin with; each entry can be deleted, and icons open it and
start a new conversation. While an answer is made, the mark above it draws itself stroke by stroke. Before a question the middle greets by
the time of day and the first name in the profile. The conversation stays in the middle of the page whether the column on
the right is open or not, and shows no scroll bar: the wheel, the keys and touch still scroll it. An answer follows a moment of thought (1.5 s) and then types itself, and is read aloud as it appears;
with reduced motion it is there at once. While someone speaks, the box
itself shows it: the words as they are written down, bars that follow the microphone, for how long, a cross to cancel and the
send button. It stands at the bottom meanwhile, and what was typed before comes back after Cancel. Words that may still change
are paler. Screens without this box show the same in a bar along the whole bottom, with Cancel and Done, and the page makes
room for it. The microphone beside the model in the box starts it too; before voice is set up, it leads to its settings. No box opens over the page.
What was asked goes on while other screens are open; the status bar says so, and pressing it goes back to it. A new question is not connected to the earlier ones. Under the box: "Neofile AI can make mistakes. Please verify
important details against the source."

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
| Ctrl+1 to Ctrl+8 | Overview, Files, Storage, Activity, Privacy, Collections, Knowledge, Ask |
| Ctrl+Shift+E, Ctrl+R | Recent files, scan all folders |
| Ctrl+Shift+L | Light or dark |
| Ctrl and +, -, 0 | Text size |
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

## Views of the files

The list with names is how Files opens. A dense list has rows of 24 pixels. Pictures stand in a grid without borders,
each with its name and size below; a file without a picture shows its icon. Group names are small and bold, in the muted
text colour, above their files. Tabs are a plain row above the filters, with a line in the accent colour under the one in
use. With two lists, the same line stands above the list that the search box is about.
