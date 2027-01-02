# Release notes

## 0.1.0 (not released)

The first build, for Windows and Linux. No download is offered yet: to try it, build it as
[CONTRIBUTING.md](CONTRIBUTING.md) describes. What has been shown to work, and on which system, is recorded in
[docs/FEATURES.md](docs/FEATURES.md).

### In the app

- Set up a profile with your name and a picture, and a password or Windows Hello that opens Neofile. All of it stays on
  your computer. The lock keeps people out of the window; it does not encrypt the index.
- Choose folders and scan them. Pause, resume or cancel a scan; later scans look only at what changed.
- Find files by name or folder, with filters for type, size, date and folder.
- Search the text inside PDF, Word, Excel, PowerPoint, text and code files, with a text preview. The installer
  includes the programs that do this; a build from source needs `node scripts/readers.mjs`.
- If you switch it on, read scanned PDF pages and the text in JPG and PNG pictures, in English and Hindi. It can
  contain mistakes.
- Find music and videos by title, artist, length and format, and list what is in a ZIP file without unpacking it.
- Save searches. Give files tags, collections, bookmarks and notes, which stay with a file that is moved.
- Find similar documents and compare two side by side. See empty folders and old files.
- See earlier scans and problems in Activity, and set quiet hours for background work.
- Ask about your files only. The newest file of a kind and the dates that come up are answered at once, without a model.
- Find words that were split at the end of a line, and words that stand in neighbouring lines or rows. Answers are made
  from cleaned text: headers that repeat are read once, and a cell of a table keeps the name of its column.
- Find a file by a name that was spoken, misspelt or only nearly right, such as "06 tables dot md".
- Say or write “can you move the .env to a new folder named ENV?”. Neofile asks which file you mean if several fit, and
  shows what would change before you approve it. A request that it cannot do gets a plain answer that says so.
- Find a file in the chat and choose it. Neofile asks what to do with it: open it, show it in its folder, summarise it,
  ask about it, move it or rename it. Or say both at once: “find the .env and move it into a folder named env”.
- Ask for lists and counts, answered at once without a model: “PDFs larger than 10 MB in Downloads”, “how many photos do
  I have?”, “files containing boiler repair”, “find duplicate files”. If a file is not there, Neofile says so.
- Say hello, thanks or “great, you have done it” and get a friendly reply. Ask for the date, the time or a sum, such as
  “what is 15% of 200?”.
- See “Possibly related” only when something really is. Files that merely share a word are left out, and the best name
  comes first. Paste a path, or type “app/main.rs”, to find that file.
- The chat moves to the newest answer by itself, unless you scroll away from it.
- Copy or share a message and its answer, change a question, ask it again, or have the answer read aloud.
- Speak inside the question box: a microphone beside the model, with your words and the sound as you talk.
- Ask what Neofile can do, who built it or whether your files stay private, by typing or by voice.
- Change the keyboard shortcuts.
- Open a file, or show it in its folder. Programs and scripts are only shown, never opened.
- See what uses space, the largest files and exact copies. Nothing is ever deleted.
- See on the Overview how the space used changes, which days files changed on, how old they are and what each drive holds.
- See your files as a map of boxes or a table, how the space used changes from scan to scan, and lists of files worth a
  look, such as old downloads.
- See the files you opened from Neofile and those that changed or arrived. Switch that record off, clear it, or keep
  private folders out of it.
- Let Neofile scan by itself every few hours, days or weeks while it is open. This is off until you switch it on.
- Watch a folder and scan it soon after something in it changes. This is off until you switch it on for a folder.
- Look up where a file was, when a scan found it moved, renamed or gone. This cannot recover deleted files.
- Make rules that suggest a folder or a name for new files. You see what a rule matches before you turn it on, and
  nothing moves until you approve it.
- Export the data Neofile keeps to a ZIP file, and a list of the files and notes of a tag or collection to Word,
  PDF or Markdown.
- Sort the files of one folder into folders, by type or month. You see every move first and approve it, and you can
  undo it. Files never move to another drive.
- If you switch it on and add a model file yourself, search documents by meaning, and ask questions about them. The
  model runs on your computer without internet access. Each answer shows its sources and is held back when they do not
  support it, but it can still be wrong. A model is downloaded only when you press Download and agree, and everything else works without a model.
  Several can be downloaded at once, and the bottom right of the window shows how far they are on every screen.
- With a model, summarise a file or a folder, ask in one folder only, and say in your own words what to find, rename or
  move. Get suggested names, tags, folders and rules. Nothing changes until you approve it. This has not been tried with
  a real model yet.
- See how documents, names, dates, tags and collections are connected, each connection with the line it comes from.
- Keep encrypted copies of files in a vault that opens with a password or a recovery key, and lock Neofile's window. The
  encryption has had no outside review yet. The lock screen encrypts nothing.
- See what is inside a RAR file. It is only listed: nothing in it can be searched or taken out.
- Talk to Neofile in English or Hindi, by holding Ctrl+Space. The words become text on your computer, the sound is not
  kept, and speech models are downloaded only when you agree. Not tried with a real microphone yet.
- Have the speech in a recording or video written down, in English or Hindi, and search it. Each hit shows its time. This
  runs on your computer, only for files you choose, and makes mistakes.
- Find projects among your code, with their settings files, and search functions, types and comments in Rust, TypeScript,
  JavaScript and Python. With a model, have a project explained. Code is never run.
- Show the tables of Word, Excel, CSV and PDF files and save one as CSV. Search the text of documents, PDFs too,
  inside ZIP files, and extract a ZIP file into a new folder after seeing the plan.
- See likely versions of a document, with the reason for each, and the names, dates and amounts in your documents,
  always with the line they come from. A timeline, reminders you make yourself, and checks of your documents
  against your own list. These use fixed rules, can miss or mistake things, and are not legal or financial advice.
- See the version and the licences of all parts, and check for a newer version. Neofile asks GitHub only when you press
  the button, or at each start if you switch that on, and never downloads or installs one by itself.
- Settings for appearance, notifications and how hard background work may run, with export and import.
- The index stays on your computer, and can be deleted from the app.

### Not in the app yet

- AI and voice in the Linux packages.

### Known problems and limits

- **Blocks a Windows release:** Windows crash reports can hold text from a document. They are switched off for
  the programs that read documents and for the AI programs, and on one PC
  the document readers left none when they were crashed. This has not been shown for full memory dumps, the real
  Tesseract and the AI programs, and the uninstaller has not
  been shown to remove those settings.
- The Windows installer is not signed. It has been installed, opened and removed on GitHub's test machine
  and on one PC.
- Linux has been tried only in a cloud container, on Ubuntu 24.04.
- The Windows installer brings three Microsoft C++ runtime files for the AI program. They may be passed on, but
  are not open source.
- The index is not encrypted, and the programs that read documents have no sandbox.
