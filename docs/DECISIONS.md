# Decisions

The open list is section 8 of [PLAN.md](PLAN.md); this file holds the detail behind it. D-01 to D-08, D-10 and D-15 to D-20 are settled; the rest are open.
When one is settled, record the choice and date here and in the workbook. Licence notes are not legal advice.

## D-01 Product name

- **Options:** Keep FilePilot; Nearfold; Stillfile; Findfold.
- **Trade-offs:** File Pilot (filepilot.tech) is an existing Windows file manager, so keeping the name risks confusion, poor search results and a possible trademark complaint. Renaming is cheapest before any code, installer or website exists.
- **Licence, platform and speed:** No effect on licence, platform or speed. Web search, GitHub, npm and crates.io showed no Nearfold app. Web addresses and trademark registers have not been checked, and this is not legal advice.
- **Recommendation:** Nearfold. Keep the display name in one constant in the code.
- **Needed by:** Before stage 0.
- **Decided:** Nearfold, by Anurag on 30 December 2026.

## D-02 App licence

- **Options:** MIT/Apache-2.0 dual; GPL-3.0.
- **Trade-offs:** Dual lets anyone reuse the code, including in closed products. GPL keeps derivatives open and would allow GPL parts such as current Piper to be linked.
- **Licence, platform and speed:** Dual matches Tauri and most Rust packages. GPL parts would then have to stay out, or ship as separate optional programs after legal review.
- **Recommendation:** MIT/Apache-2.0 dual, as the existing plan suggests.
- **Needed by:** Before the repository is public.
- **Decided:** MIT/Apache-2.0 dual, 30 December 2026. The texts are `LICENSE-MIT` and `LICENSE-APACHE`.

## D-03 Minimum Windows version

- **Options:** Windows 11 only; Windows 10 and 11.
- **Trade-offs:** Windows 10 widens the audience but adds a second test target, and Microsoft ended its general support in October 2025.
- **Licence, platform and speed:** Tauri documents WebView2 as already installed on Windows 10 from version 1803. Not tested by us.
- **Recommendation:** Windows 11 as the supported target; Windows 10 as best effort until it has been tested.
- **Needed by:** Before stage 0 ends.
- **Decided:** As recommended, 30 December 2026.

## D-04 Linux targets and test route

- **Options:** GitHub Actions; WSL; a virtual machine or spare PC. DEB, AppImage, RPM.
- **Trade-offs:** CI gives repeatable tests but no real desktop. A VM gives a real desktop but is manual. Each package type adds test work.
- **Licence, platform and speed:** Tauri needs WebKitGTK 4.1 on Linux, which sets the oldest usable distribution.
- **Recommendation:** CI for tests plus one Ubuntu LTS virtual machine for hands-on checks. DEB and AppImage first, RPM later.
- **Needed by:** Before stage 0 ends.
- **Decided:** As recommended, 30 December 2026. The tests pass and the window opens on Ubuntu 24.04 in a cloud container (APP-04). A real desktop has not been tried.

## D-05 Vector search

- **Options:** FTS5 only; sqlite-vec; a separate vector index.
- **Trade-offs:** An extension adds a native component and index size. FTS5 alone cannot match by meaning.
- **Licence, platform and speed:** sqlite-vec 0.1.9 is MIT/Apache-2.0 but still pre-1.0. Speed at our sizes is unmeasured.
- **Recommendation:** FTS5 only through stage 2. Benchmark sqlite-vec at the start of stage 3.
- **Needed by:** Start of stage 3.
- **Decided:** sqlite-vec with exact search, next to FTS5, on 31 December 2026, after a benchmark.
- **Why:** For reworded English searches it put the right passage in the first three 21 times out of 21, against 7 to 10 for FTS5. It missed none of the closest matches.
- **Cost:** It was the slowest engine tested: 54 ms for 100,000 passages and 211 ms for 500,000, which is over the 50 ms target. Keep it behind one small interface, and refuse "not a number" values before they reach it.
- **Not known yet:** The benchmark ran on Linux only. On 31 December 2026 it was also built and measured on GitHub's Windows machine: 52 to 70 ms for 100,000 passages of 256 numbers (`crates/vector-search/README.md`). No ordinary PC was measured. The model that turns text into numbers is nomic-embed-text-v2-moe, chosen on 31 December 2026, with the first 256 of its numbers.
- **Evidence:** `research/local-ai/README.md`.

## D-06 PDF engine

- **Options:** PDFium through pdfium-render; pure Rust (pdf-extract, lopdf).
- **Trade-offs:** PDFium handles more real files and can render pages, but ships a native binary per platform. Pure Rust is simpler to ship.
- **Licence, platform and speed:** pdfium-render is MIT/Apache-2.0; the PDFium binary has its own notices to review.
- **Recommendation:** Benchmark both on the same PDFs, inside the worker.
- **Needed by:** Start of stage 2.
- **Decided:** pdf_oxide for text with hayro for page images, by Anurag on 30 December 2026, after a benchmark that added both to the options above.
- **Why:** pdf_oxide read Hindi correctly and coped best with hostile files. Both are Rust packages, so no PDFium binary is shipped.
- **Cost:** pdf_oxide is slower than PDFium and a younger project.
- **Not known yet:** The benchmark ran on Linux only. Windows packaging, speed and memory are unmeasured.

## D-07 OCR engine

- **Options:** Tesseract; ocrs; another ONNX-based engine.
- **Trade-offs:** Tesseract covers many languages but adds native files and language packs. ocrs is easy to embed but its own notes call it an early preview limited to the Latin alphabet.
- **Licence, platform and speed:** Tesseract is Apache-2.0. ocrs is MIT/Apache-2.0. Accuracy is unmeasured.
- **Recommendation:** Tesseract as the first candidate, especially if Hindi or other Indian languages matter. Confirm with a benchmark.
- **Needed by:** Start of stage 2.
- **Decided:** Tesseract, by Anurag on 30 December 2026, after a benchmark.
- **Why:** It was the best on Hindi and the lightest.
- **Cost:** Photos and tables need image clean-up first. One noisy page took 32 seconds, so every page needs a time limit.
- **On Windows:** Measured on 31 December 2026 with the release programs on an Intel Core i7-9850H (6 cores, 2.6 GHz), four times, with `scan.pdf` from the tests: four pages of 18 by 11 cm at 200 dpi with one short paragraph each, one of them with specks and one sideways.
  - English alone: 0.8 seconds for a page in English. The page in Hindi took 1.6 to 1.7 seconds, because a page with a doubtful result is also read in the three other directions, and gave wrong text with a confidence of 32 out of 100.
  - English and Hindi: 0.7 to 0.9 seconds for every page, in both languages.
  - Memory: at most 72 MiB for Tesseract with English, 77 MiB with English and Hindi, and 23 MiB for the program that takes the picture out of the PDF. One page is read at a time.
  - The program is 5.3 MB and needs no library but Windows' own `KERNEL32.dll`. The language data is another 15.8 MB.
- **Photos on Windows:** On the i7-9850H, a photo of 1200 × 1600 took 1.8 to 2.5 seconds and a small screenshot half a second, with at most 73 MiB in the picture reader and 93 MiB in Tesseract. One letter of the photographed text was wrong.
- **Not known yet:** Full A4 pages, large phone photos, Hindi in photos, tables and very noisy scans have not been measured on Windows, and neither has a slower PC.

## D-08 Model runtime and format

- **Options:** llama.cpp with GGUF; ONNX Runtime.
- **Trade-offs:** llama.cpp has wide small-model support on CPU. ONNX suits embeddings but has fewer ready chat models.
- **Licence, platform and speed:** llama.cpp is MIT. The ort binding was still a release candidate (2.0.0-rc.15). Model weights carry separate licences.
- **Recommendation:** llama.cpp with GGUF, run as a separate process.
- **Needed by:** Start of stage 3.
- **Decided:** llama.cpp with GGUF, run as a separate process, on 31 December 2026, after a benchmark.
- **Conditions:** Ship build b13368 (version 1.2.0) or later, never an older one, and update it regularly. Open only model files whose SHA-256 is on a list we ship. Give the process no network and no access to the user's folders, and set an access key on its local connection.
- **Why:** With the same two models it took about 10 seconds an answer, against 22 to 23 for ONNX Runtime, and used less memory.
- **Cost:** Nine security holes were published on 10 December 2026, mostly in how it opens model files, so it needs regular updates.
- **Not known yet:** The comparison with ONNX Runtime ran on Linux only. On Windows, llama.cpp has been tried on one PC.
- **Evidence:** `research/local-ai/README.md`.
- **First models, decided:** Gemma 4 E2B as the default, and Qwen3.5 4B as an optional "slower, more careful" choice, on 31 December 2026. This is a first choice, because the test on a real PC had only 18 questions.
- **Required before any answer is shown:** The app checks that a cited passage supports the answer. If not, it says that there is not enough evidence.
- **Why:** On an i7-9850H laptop with Windows 11, Gemma took about 8 seconds an answer and 2.7 GiB of memory, and Qwen about 31 seconds and 4.2 GiB. In the 52-question cloud test Gemma got 47 right and 5 wrong, Qwen 49 right and 2 wrong.
- **Cost:** Gemma answered 4 of 12 questions that the passages do not answer, Qwen 1 of 12. The check above has to catch this.
- **Licence:** Both are Apache-2.0 according to their makers. Details are in `research/local-ai/LICENCES.md`.
- **Limit:** No model is downloaded or bundled without asking first.
- **Measured on Linux, 31 December 2026:** With the check, Gemma's answers to 61 test questions were shown 35 times, 33 right and 2 wrong, and held back 26 times. Of the 45 questions that have an answer it held back 10 or more, among them all 6 asked in another language than the document.
- **Not known yet:** The same on Windows, and for Qwen with the check. The Hindi test questions have not been checked by a Hindi speaker.

## D-09 How models arrive

- **Options:** User supplies a file; in-app download with consent.
- **Trade-offs:** User-supplied means no network code. In-app is much easier for ordinary users.
- **Licence, platform and speed:** In-app download must be off by default, resumable and checksum-verified.
- **Recommendation:** User-supplied first, then in-app within the same stage.
- **Built so far:** Both. The person picks a file that is on the shipped list, or downloads it (D-19).
- **Needed by:** Stage 3.

## D-10 Archive formats

- **Options:** ZIP only; add 7z, RAR and TAR.
- **Trade-offs:** Every format adds a parser that reads hostile input.
- **Licence, platform and speed:** The zip crate is MIT. RAR has licence restrictions to review.
- **Recommendation:** ZIP only. RAR is listed as an optional feature for after the first release (ARC-04), once its licence has been checked.
- **Needed by:** Stage 2.
- **Decided:** ZIP only for the first release, on 31 December 2026. ZIP files are listed (ARC-01).

## D-11 Transcription in the first release

- **Options:** Include; leave for later.
- **Trade-offs:** Including it pulls the voice stack into an earlier stage.
- **Licence, platform and speed:** whisper.cpp is MIT; its models are extra downloads.
- **Recommendation:** Leave for stage 6.
- **Needed by:** Stage 5.
- **Decided:** Not part of the first release. The owner asked for it on 1 January 2027, and it is built (D-26).

## D-12 Database encryption

- **Options:** None; SQLCipher; rely on disk encryption.
- **Trade-offs:** Encryption adds key handling and recovery problems, and does not stop malware running as the user.
- **Licence, platform and speed:** SQLCipher uses a BSD-style licence and changes the SQLite build.
- **Recommendation:** None in the MVP, stated plainly in the Privacy Center. Revisit with the vault in stage 6.
- **Needed by:** Before stage 1a.

## D-13 Background monitoring default

- **Options:** On; off.
- **Trade-offs:** On keeps the index fresh but uses resources without being asked.
- **Licence, platform and speed:** notify is CC0-1.0, which grants no patent rights.
- **Recommendation:** Off.
- **Needed by:** Stage 6.
- **Built:** Off, and switched on for each folder. `notify` is not used.

## D-14 macOS

- **Options:** Later; never.
- **Trade-offs:** Needs Apple hardware, signing and a third set of adapters.
- **Licence, platform and speed:** Tauri supports it.
- **Recommendation:** Later. Keep platform code isolated so it stays possible.
- **Needed by:** After stage 7.

## D-15 Speech output engine

- **Options:** Piper (current); original Piper, frozen; another engine.
- **Trade-offs:** Current Piper is GPL-3.0. The original MIT repository only points to its successor.
- **Licence, platform and speed:** GPL-3.0 conflicts with shipping it inside a MIT/Apache-2.0 app without review. Each voice has its own licence.
- **Recommendation:** Decide at stage 5. Default to a permissive engine, or an optional separate download after legal review.
- **Needed by:** Start of stage 5.
- **Decided:** The voices already on the PC, by Anurag on 31 December 2026. See D-18.

## D-16 Recent files

- **Decided:** by Anurag on 31 December 2026. Remember the files opened from Nearfold, with an off switch and a clear button. Show new and changed files too. Add a list of private folders, which recent files leaves out.
- **Built:** 31 December 2026, in `crates/core/src/recent.rs`. Search still finds what is in a private folder; Settings says so.

## D-17 Encrypted vault (ADV-05)

- **Decided:** by Anurag on 31 December 2026. Build it after the public release, with the RustCrypto packages. Show the recovery key once. Offer to remove the originals only after the encrypted copies are checked, and only with approval. Start with text preview only, without taking files out to open them. Get an outside review before release. No separate app lock before the vault exists.
- **No outside review:** by Anurag on 1 January 2027. This replaces the outside review above: a release does not wait for one. Nobody outside the project has reviewed the vault's code.
- **Getting files out:** Save a copy to a folder the person picks, for any file type, by Darsana on 31 December 2026. The copy is not encrypted. No opening in other programs.
- **Evidence:** `research/vault/README.md`.

## D-18 Voice (VOI-01 to VOI-06, DOC-11)

- **Decided:** by Anurag on 31 December 2026. sherpa-onnx as the engine and the voices already on the PC for replies. Hindi is in the first voice version only if it tests well. No wake word, and no model that bans commercial use.
- **Limit:** The test needs about 1 GB of downloads. It comes after AI answers work in the app, and Anurag is asked again just before downloading.
- **Evidence:** `research/voice/README.md`.

## D-29 Voices that sound human (VOI-04)

- **Decided:** by Anurag on 1 January 2027. Kokoro reads English and Supertonic 3 reads Hindi, both with sherpa-onnx. This changes the part of D-18 about replies. The voices of the PC stay for whoever downloads none.
- **Only when asked:** Each voice is a download of its own in Settings. None is included.
- **Kokoro in full size (360 MB), not the small versions.** The one with 8-bit numbers took as long as the speech itself, and the one with 16-bit numbers gave no sound for 1 of 13 sentences.
- **Words and numbers:** The voices leave out or misread numbers, and Kokoro leaves out every word that is not in its list, such as most names. So `crates/speech/src/words` writes numbers as words, in Hindi too, and sounds out unknown words by rules. Names can be a little wrong.
- **Which voice:** One Hindi word in the text is enough for the Hindi voice, which also reads English words.
- **Where:** In `nearfold-speech-host`, which is locked down. Only the sound comes back. The app plays it and keeps nothing.
- **Licence of Supertonic 3:** OpenRAIL-M allows commercial use and forbids some uses. The dialog says so before the download.
- **Evidence:** `research/voice/README.md`. Nobody has listened to it in the app yet.

## D-31 Profile, password and Windows Hello (ADV-05, APP-05)

Asked for by Anurag on 1 January 2027; the details were chosen while building.

- **When:** After Choose folders, while the index is built, come a name, an optional date of birth and a picture, then a password and its recovery key. Somebody who used an earlier version is asked once at the next start. "Not now" skips the profile as well as the password.
- **Look:** Words, steps, buttons and index progress on the left, fields on a blue side, like Welcome. Anurag picked "Three steps" from `design/profile-options/` on 1 January 2027.
- **Password:** At least 8 letters, and "Not now" is possible. It has nothing to do with the vault any more, which keeps its own of 12 letters. This changes the part of D-20 about the lock screen.
- **Recovery key:** Every new password comes with a new one, shown once. Nobody else can reset the lock.
- **Still no encryption:** The lock keeps people out of the window, and every place that offers it says so. Encrypting the index is D-12.
- **Windows Hello:** Through `UserConsentVerifier`, for a face, a fingerprint or the PIN of Windows. It is off until the person switches it on and Windows has checked them. The password always works too. Linux has none for now.
- **Pictures:** A photo from the PC, 16 ready-made ones drawn with the icons the app has already, or the first letter of the name.
- **Date of birth:** Only used to wish a happy birthday, so it is optional.

## Sources

- [File Pilot, the existing app](https://filepilot.tech/)
- [Windows 10 support ended on 14 October 2025](https://support.microsoft.com/en-us/windows/deployment/updates-lifecycle/windows-10-support-has-ended-on-october-14-2025)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- [Current Piper repository](https://github.com/OHF-Voice/piper1-gpl)
- [openWakeWord licence section](https://github.com/dscripka/openWakeWord#license)
- [ocrs](https://github.com/robertknight/ocrs)

## D-19 Downloading models inside the app

- **Chosen:** By the owner, 31 December 2026: each model on the list has a Download button. Adding a file by hand stays.
- **Cost:** This is the first time the app's own code uses the network.
- **How it stays private:** Nothing is fetched until the person presses Download and agrees to the dialog, which shows the size, licence and site. There is no setting that allows downloads in advance, and no automatic download or update.
- **Where from:** Fixed addresses in the program: the publisher's repository on Hugging Face at one fixed version (Unsloth for Gemma 4 E2B and Qwen3.5 4B, Nomic AI for the search model). The sizes and SHA-256 of all four files were compared with the shipped list on 31 December 2026 and match.
- **Not tried:** The 8-bit search model has never been run by us, and the 0.3 threshold of search by meaning was set with the 16-bit file.
- **Built with:** `ureq` with the system's TLS, in `crates/model-download`.

## D-20 How the vault is built (ADV-05)

Chosen while building, 1 January 2027, within what D-17 says. Anurag asked for the vault now, before the public release.

- **Place:** The person picks a folder and the vault gets a new one inside it. In the app's own data folder the uninstaller or "Delete index" could have taken it along.
- **Lock screen** (changed by D-31): It uses the vault's password and exists only with a vault, as D-17 says. It is called a lock screen everywhere, and says that it encrypts nothing. The program refuses every command while it is on, not only the window.
- **Locking by itself:** After 10 minutes without a key or mouse movement in Nearfold; 5, 30, 60 and never can be chosen. Work that is running is finished first.
- **Deleting an original:** For good, not to the Recycle Bin, because the point is that it is gone. The dialog says so and names places where other copies can be. Its text, tags, notes and names leave the index too, also from the unused parts of the database.
- **What stays:** The record of moved files (`changes.db`) can still hold the old name of a file that the organiser moved. "Delete index" removes it.
- **Unlock again:** A new password or recovery key needs the old secret, although the vault is open, so that somebody at an unlocked PC cannot take it over.
- **Only files from the index** can go in for now, because the program knows and checks them already.
- **Format:** Written down in `crates/vault/README.md`, so that others can read it and check it.

## D-21 How voice is built (VOI-01 to VOI-06)

Chosen while building, 1 January 2027, within D-18. Anurag said not to wait for him, also for the test downloads. The measurements are in `research/voice/README.md`.

- **Engine:** The official sherpa-onnx 2.0.4 without its speech synthesis, loaded only by our own small program, which is locked down like the program that reads documents.
- **English:** Whisper base.en: 7.6 % of words wrong in our test, 498 MB of memory. small.en made 6.1 % but took almost three times as long and 1167 MB.
- **Hindi is in:** AI4Bharat's IndicConformer had 11.9 % of words wrong and was fast. That is good enough to search and ask with, and what was heard is always shown. It is not good enough to act on without a look.
- **One language at a time,** chosen in Settings. Mixed Hindi and English was not measured.
- **Talk:** The button, or Ctrl+Space held down, only while Nearfold is in front. A shortcut for the whole PC would listen while the person works in something else.
- **What words do:** With an answer model they go to Ask as a request. Without one they are a file search.
- **Microphone and speaker:** The system's default ones. A choice of devices can come later.
- **Replies:** The voices of Windows; on Linux eSpeak NG when it is installed. None is shipped. Changed by D-29.
- **No wake word** (VOI-06), as D-18 says.
- **Licence:** ISC is now allowed in `deny.toml`. It is as permissive as MIT.
- **Not on Linux packages yet:** They come without AI and voice.

## D-22 RAR files are listed, not unpacked (ARC-04)

Chosen while building, 1 January 2027. Anurag said not to wait for him.

- **Licence:** The source of UnRAR may be used in other programs, but not to recreate RAR's compression. That extra rule makes it not open source, and every ready package for Rust that wraps it carries the rule along. Nearfold is free and open source, so it is not used.
- **Chosen:** A small reader of our own for the headers only, in `crates/extract-office/src/rar.rs`. RARLAB publishes how they are built. It covers RAR 1.5 to 7 and holds no unpacking at all, so there is nothing to attack in it either.
- **What that means:** Names, sizes and dates can be seen. Files in a RAR cannot be searched or taken out; the person's own program does that. If the names are encrypted, Nearfold says so.
- **Checked against:** The list that another open source program (rarfile 4.5) gives for its own 60 test files. All names, sizes, folders, links and passwords agreed; dates in old files can be one second off, because they are stored in steps of two.
- **Cost:** `crc32fast` for the checksums, which the ZIP package used already.

## D-23 Tables in PDFs (DOC-08)

Chosen while building, 1 January 2027.

- **How:** The PDF engine that reads the text already (`pdf_oxide`) finds the tables, page by page, in the same locked-down program. Nothing was added.
- **Saying when it is not sure:** A PDF holds letters at places, not tables. A table counts as exact only when lines or boxes stand between its columns, every row has the same columns and all of the text there found a cell. Any other is shown with a note, and the CSV file has the note too.
- **The author's marks are not used:** Tagged PDFs say where their tables are, but the engine then dropped blank cells, which moved the next ones to the left. Measured on a page printed by Chromium.
- **A table over several pages** is one table for each page, so that the page in the source is right.
- **Measured:** 15 made-up pages, each with and without marks. All with lines were exact. All without lines had the right cells except a table of contents, and were marked. Prose, lists, columns and letters gave no table. About 20 to 60 ms a page.

## D-24 PDFs inside ZIP files (ARC-02)

Chosen while building, 1 January 2027.

- **How:** The worker unpacks one PDF at a time into memory and reads it there, in the same locked-down process. Nothing is written to disk.
- **Limits:** 64 MB for each PDF, one level deep (a ZIP inside a ZIP is not opened), and the same limits on time, unpacked size and text as for the rest of a ZIP.
- **No scanned pages:** Tesseract is given files, and a file from inside a ZIP must not be left on the disk unprotected. Extract the PDF to have it read.
- **Read again once:** ZIP files that were read before are read once more, because their PDFs were passed over then.
- **Measured:** 100 PDFs of 5 pages in one ZIP took 9.3 seconds in a test build. They are read in the background, after names can be found.

## D-25 Reports as PDF (KNW-08)

Chosen while building, 1 January 2027.

- **Chosen:** The app writes the PDF itself: `krilla` for the pages, `harfrust` to put the signs of Hindi together, and two fonts inside the app, Noto Sans and Noto Sans Devanagari (0.9 MB, OFL-1.1). The result is the same on Windows and Linux, needs no printer and can be tested.
- **Not chosen:** Printing through the web view. It opens a window, differs between systems and puts the page through the interface.
- **Not chosen:** `rustybuzz`, which `krilla` brings by default. It is no longer maintained; `harfrust` follows it and was three times as fast here.
- **Letters that are missing:** Chinese, Arabic, other Indian scripts and emoji are not in the two fonts. They are drawn as boxes, and Nearfold says how many there are. Fonts for everything would add tens of megabytes. Word and Markdown keep every letter.
- **Measured:** 5,000 files took 2.6 seconds in a test build and gave a file of 331 KB.

## D-26 Writing down recordings and videos (DOC-11)

Chosen while building, 1 January 2027. It follows D-18.

- **Only when asked:** The person presses Transcribe for a file and says which language is spoken. An hour of speech takes minutes of full work, so Nearfold never starts this by itself.
- **How:** The app opens the file and hands its bytes to `nearfold-speech-host`, which cannot open it. That program reads the sound and turns it into text, with the same two models as for voice. Nothing is written to disk but the text, in the index.
- **Reading the sound:** `symphonia` for the usual formats and `ropus` for Opus. MPL-2.0 asks us to pass on changes to symphonia's own files; there are none.
- **Not chosen:** `opus-decoder`. It got quiet, narrow recordings wrong and crashed on some. `ropus` gave the same sound as ffmpeg in all 56 variants tried. ffmpeg itself was not chosen because of its size and licence.
- **Quiet speech is made louder** before the model hears it. Without that, whole sentences were missed: 47 to 70 % of the English words in the test below were wrong, with it 9 to 10 %.
- **Limits:** The first 10 hours of a file. WMA, AMR and Opus with more than two channels are not read. If a file is damaged, the text up to there is kept and marked as not complete.
- **A hit shows its time**, such as "At 3:15". Opening the file starts the person's own player at the beginning, because there is no common way to tell players a time.
- **Kept in the index only:** After the index is deleted or built again, a recording has to be transcribed again.
- **Measured** on Linux, 4 cores, with 18 read sentences from FLEURS in each language, joined into 3 minutes: English 9 to 10 % of the words wrong, Hindi 17 to 18 %, at 9 to 20 times the speed of the speech. Real meetings, music and people who talk over each other will be worse; none was tried.

## D-27 Licences of the libraries in the AppImage (REL-04)

Chosen while building, 1 January 2027.

- **How:** `scripts/appimage.mjs` looks at every program and library in the finished AppImage, asks the system it was built on which package each came from, and puts the licence texts, versions and source packages of all of them inside, as `LINUX-LIBRARIES.txt`. It stops when a file belongs to no known package, so none can be left out unseen.
- **Source code:** The text says where the makers of the system keep the source of exactly these versions, and that a library may be exchanged, as the LGPL asks. This is our reading of the licences, not advice from a lawyer.
- **Tried:** Built on Ubuntu 24.04, the AppImage names 114 packages for 181 programs and libraries, and opens after it was packed again. The text is 1.7 MB.
- **In the app:** Settings, About shows the whole text. Models are listed too, although they are not inside.

## D-28 Updates and signing (REL-03)

Chosen while building, 1 January 2027. Nothing was bought.

- **An update check, off by default.** Nearfold asks one GitHub address for the number of the newest version: when the person presses Check now, or at each start if they switch that on. GitHub sees the internet address, as any website does. The request does not say which version runs here.
- **No download by itself.** Nearfold only opens the page with the versions. The person installs the new one over the old one, and the index stays. An updater that installs by itself needs a secret key that must never be lost or stolen, and is not worth that yet.
- **Signing is prepared.** With `NEARFOLD_SIGN_COMMAND` set, `npm run bundle` signs on Windows and stops when a signature is not valid. No certificate was at hand, so signing itself was never run. Each build also gets a list of SHA-256 sums.
- **Certificates,** prices looked up on 1 January 2027:

| Choice | Cost | For an individual in India |
|---|---|---|
| SignPath Foundation | Free for open source | Has to be applied for. Asks for a public release first, builds on GitHub, a signing policy on the project's page and two-step sign-in. Windows then shows "SignPath Foundation" as the publisher |
| Certum, Open Source Code Signing in the cloud | 49 euros in its shop | Shows "Open Source Developer" and the person's real name. Papers are checked. Whether it is open to India has to be asked |
| Usual OV certificate | About 150 to 300 dollars a year | Yes, from several makers, with a hardware key |
| EV certificate | From about 400 dollars a year | No longer avoids the warning, so not worth it |
| Microsoft Artifact Signing | About 10 dollars a month | No: individuals only in the USA and Canada |

- **Decided:** by Anurag on 1 January 2027: no certificate for now, paid or free, and nothing is applied for. Builds stay unsigned, so Windows is expected to warn before the installer runs. The table stays for later.
- **What signing does not do:** Windows shows its warning for new files until enough people have installed them, with every one of these. Only the Microsoft Store avoids it.
- Sources: [Microsoft on signing](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), [SignPath's terms](https://signpath.org/terms), [Certum's shop](https://shop.certum.eu/open-source-code-signing-on-simplysign.html).

## D-30 Questions about Nearfold itself (AI-03)

- **Question:** Who answers "what can you do?" and "who built you?", when answers come only from the person's documents?
- **Options:** Let the model answer from what it knows; give the model a page about Nearfold; fixed texts in the app.
- **Chosen:** Fixed texts, on 1 January 2027, after Anurag asked for such answers by typing and by voice. A small model makes things up about itself. A fixed text is true, is there at once, and works without a model. It has to be kept true by hand.
- **General knowledge** was left out at first. See D-32.

## D-32 General knowledge in Ask (AI-03)

- **Question:** What does Ask say when the documents do not answer?
- **Chosen:** By Anurag on 1 January 2027: basic general knowledge too, marked "Not from your files" and as possibly wrong, and otherwise a message that fits the case.
- **How:** The documents come first. The model is then asked without any document, and only shows what it says it is sure of. It is not asked about the person's own things (my, our, mera), about device codes such as E4, about what a found passage speaks of, or about things that change (news, weather, prices, office holders, today).
- **Risk:** Nothing checks such an answer. The rules are word lists. Where the document is in another language than the question, only the model's "not sure" stands in the way.

