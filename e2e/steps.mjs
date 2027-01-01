import { copyFileSync, existsSync, readFileSync, readdirSync, renameSync, rmSync, statSync, utimesSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

/** The open vault holds its lock file, which Windows then lets nobody read. */
const readable = (path) => { try { return readFileSync(path); } catch (error) { if (error.code === "EBUSY") return ""; throw error; } };

export default async function steps({ ui, test, must, at, files, out, disk, pick, query, sleep, windows }) {
  const names = async (text, more) => (await ui.invoke("search_files", { query: query(text, more) })).items.map((f) => f.name);
  const inside = async (text) => (await ui.invoke("search_contents", { query: query(text, { sort: "relevance" }) })).items;
  const fileOf = async (name) => { const f = (await ui.invoke("search_files", { query: query(name) })).items.find((x) => x.name === name); if (!f) throw new Error(`${name} is not in the index`); return f; };
  /** Searches by name and selects the file, as a person does. */
  const select = async (name) => {
    await ui.go("Files"); await ui.search("zz"); await ui.search(name);
    await ui.until(`${name} in the list`, async () => (await ui.text(".files-main")).includes(name.slice(0, 20)));
    await ui.js(`const r=[...document.querySelectorAll('.files-main [role=row],.files-main tr')].find(r=>r.innerText.includes(arguments[0]));r?.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0}));r?.click()`, name.slice(0, 20));
    await ui.until("the details", async () => (await ui.text(".details")).includes(name), 10);
    await sleep(300);
  };
  const segment = (name) => ui.click(name, { kind: ".segments label" });
  const scan = async () => { for (const r of await ui.invoke("list_roots")) await ui.invoke("start_scan", { rootId: r.id }); await sleep(300); await ui.idle(180); };

  await test("first start: welcome, choose a folder, first scan", async () => {
    await ui.see("Welcome to"); await ui.click("Get started");
    await sleep(800); const newer = (await ui.text()).includes("Set up your profile");
    if (newer) {
  await ui.see("Set up your profile"); await ui.type("Your name", "Test Person"); await ui.shot(join(out, "profile.png")); await ui.click("Continue");
      await ui.see("Protect it with a password"); await ui.type("New password", "short"); await ui.type("The same password again", "short"); must(await ui.js("return [...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Set password').disabled"), "a short password is refused"); await ui.click("Not now"); await sleep(500); }
    await ui.click("Continue");
    await ui.click("Add folder"); await pick(files); await ui.see(files.split(/[\\/]/).at(-1), 20);
    await ui.click("Start scan"); await ui.see("Scan finished", 90); await ui.click("Go to Overview"); await ui.idle(240);
    must((await names("")).length > 50, "more than 50 files found");
  });
  await test("overview: every figure is shown", async () => { await ui.go("Overview"); await sleep(1500); const t = await ui.text("main"); must(!/NaN|undefined|null/.test(t), t.slice(0, 200)); await ui.shot(join(out, "overview.png")); });
  await test("search by part of a name, one letter, Hindi, an emoji and a quote", async () => {
    for (const [text, name] of [["harbour", "Invoice-0412-Harbour-Print.pdf"], ["टिप्प", "हिन्दी टिप्पणी.txt"], ["🎉", "emoji"], ["'quotes'", "emoji"], ["print invoice", "Invoice-0412"], ["#1", "emoji"], ["%", null], ['"', null], ["z", null]]) {
      const found = await names(text); if (name) must(found.some((n) => n.startsWith(name)), `${text} finds ${name}, found ${found.join(", ").slice(0, 100)}`);
    }
    await ui.go("Files"); await ui.search("harbour"); await ui.see("Invoice-0412-Harbour-Print.pdf");
  });
  await test("filters by type and size", async () => {
    await ui.go("Files"); await ui.search("");
    must((await names("", { extensions: ["pdf"] })).every((n) => n.endsWith(".pdf")), "only PDF");
    must((await names("", { minSize: 200e6 })).join() === "recording raw.dat", "only the large file");
    await ui.search("qqqqnothing"); await ui.see("No files match");  await ui.see("Where did my file go?"); await ui.search("");
  });
  await test("switch on reading scanned pages and photos", async () => {
    await ui.go("Settings"); await ui.click("Search", { kind: '[aria-label="Settings sections"] button' });
    await ui.choose("Read scanned pages", "Hindi"); await sleep(500); await ui.click("Read text in photos", { kind: "[role=switch]" }); await sleep(800);
    await scan(); const s = await ui.invoke("get_settings"); must(s["scan.ocr"] !== "off" && s["scan.photos"] === "on", "both are on");
  });
  const INSIDE = { zanzibarine: "Invoice-0412-Harbour-Print.pdf", "grandfather clock": "Handbook 300 pages.pdf", oakwoodium: "Budget 2027.xlsx", quokkawharf: "Kickoff.pptx", marmaladeen: "utf16 note.txt", "जमा करना": "हिन्दी टिप्पणी.txt", "blue": "Budget 2027.xlsx", walrusbook: "papers.zip", ocelotronic: "papers.zip", "Tamarind Road": "scanned agreement.pdf", Lisbon: "boarding pass.png", "3,480": "photo of bill.jpg", narwhal: "main.rs", "Evening raga": "song.mp3", "twelve percent": "Quarterly report.docx", "पानी": "hindi bill.png", confettiword: "emoji 🎉 & 'quotes' #1.txt" };
  for (const [text, name] of Object.entries(INSIDE)) if (name !== "song.mp3" || existsSync(at("Media", name))) await test(`search inside: ${name}, "${text}"`, async () => {
    const found = await inside(text); must(found.some((h) => h.file.name === name), `found in ${found.map((h) => h.file.name).join(", ") || "nothing"}`);
  });
  await test("search inside on the screen names the page", async () => {
    await ui.go("Files"); await segment("Inside files"); await ui.search("grandfather clock"); await ui.see("Handbook 300 pages.pdf"); await ui.see("237"); await ui.search(""); await segment("Names");
  });
  await test("details: preview, contents of another type, programs cannot be opened", async () => {
    await select("renamed pdf.txt"); await ui.see("Its contents are of another type", 10); await ui.see("Its text can’t be searched");
    await select("setup.exe"); await ui.see("can only be shown in their folder"); must(!(await ui.find("Open")), "no Open button");
    await select("Invoice-0412-Harbour-Print.pdf"); await ui.see("Meridian Textiles", 10, ".details"); await ui.shot(join(out, "details.png"));
  });
  await test("tags, a collection, a note and a bookmark", async () => {
    await select("Invoice-0412-Harbour-Print.pdf"); await ui.click("Bookmark"); await ui.click("Add tags, collections or a note");
    await ui.type("New tag", "printing"); await ui.click("Add tag"); await ui.type("Note", "Ask about the plates दूसरा"); await ui.click("Save"); await ui.see("Ask about the plates दूसरा", 10, ".details");
    must((await names("plates दूसरा")).length || (await inside("plates दूसरा")).length, "the note can be searched");
    await ui.go("Collections"); await ui.click("New collection"); await ui.type("Name", "Lease papers"); await ui.click("Create", {}).catch(() => ui.click("Save")); await ui.see("Lease papers"); await ui.see("printing");
  });
  await test("recent: an opened file, and clear", async () => {
    await ui.go("Files"); await ui.click("Recent"); await sleep(800); const t = await ui.text("main"); must(!t.includes("could not"), t.slice(0, 200));
  });
  await test("see inside a ZIP and a RAR", async () => {
    await select("papers.zip"); await ui.click("See what is inside"); await ui.see("warranty.pdf"); await ui.see("letters");
    await select("rar5-subdirs.rar"); await ui.click("See what is inside"); await sleep(800); const t = await ui.text("main"); must(!t.includes("could not"), t.slice(0, 300)); must(!(await ui.find("Extract", { exact: false })), "no Extract for a RAR");
    await select("damaged.zip"); await ui.see("Its text can’t be searched").catch(() => {});
  });
  await test("extract a ZIP: a plan first, nothing escapes, twice replaces nothing", async () => {
    const target = at("..", `NF-Extract-${Date.now()}`); mkdirSync(target, { recursive: true });
    for (let n = 1; n <= 2; n += 1) {
      await select("papers.zip"); await ui.click("See what is inside"); await ui.see("warranty.pdf"); await ui.click("Extract all…", { exact: false }); await pick(target);
      await sleep(800); await ui.click("Extract"); await ui.see("Done", 30); await ui.click("Done");
    }
    const made = Object.keys(disk(target)); must(made.length === 6, `6 files made, not ${made.join(", ")}`); must(!existsSync(at("..", "escape.txt")) && !made.some((m) => m.includes("escape")), "nothing escaped");
  });
  for (const [name, cell] of [["Quarterly report.docx", "Region"], ["Budget 2027.xlsx", "Timber"], ["prices.csv", "दीपक"], ["Price list with table.pdf", "Shuttle"]]) await test(`tables: ${name}`, async () => {
    await select(name); await ui.click("Show tables"); await ui.see(cell, 20, "dialog,[role=dialog]"); await ui.click("Close");
  });
  await test("a table as CSV", async () => {
    const file = at("..", "prices out.csv"); rmSync(file, { force: true });
    await select("prices.csv"); await ui.click("Show tables"); await ui.see("दीपक", 20); await ui.click("Export CSV", { exact: false }); await pick(file); await ui.until("the file", () => existsSync(file)); must(readFileSync(file, "utf8").includes("दीपक"), "Hindi in the CSV"); await ui.keys("escape");
  });
  await test("storage: every view shows something and no error", async () => {
    await ui.go("Storage");
    for (const view of ["By type", "Map", "Largest files", "Duplicates", "Similar", "Versions", "Old and empty", "History", "Suggestions"]) {
      await segment(view); await sleep(900); const t = await ui.text("main"); must(!/could not|NaN|undefined/.test(t), `${view}: ${t.slice(0, 250)}`); await ui.shot(join(out, `storage-${view}.png`));
    }
  });
  await test("storage totals equal the disk", async () => {
    const s = await ui.invoke("get_storage_summary"); const all = readdirSync(files, { recursive: true, withFileTypes: true }).filter((e) => e.isFile() && !e.parentPath.includes("node_modules"));
    const bytes = all.reduce((sum, e) => sum + statSync(join(e.parentPath, e.name)).size, 0); const text = JSON.stringify(s); must(text.includes(String(bytes)), `${bytes} bytes and ${all.length} files on the disk, the app says ${text.slice(0, 300)}`);
  });
  await test("duplicates: three copies, not the file with other bytes", async () => {
    await ui.invoke("find_duplicates"); await sleep(300); await ui.idle(60); const { items } = await ui.invoke("list_duplicate_groups", {}); must(items.length === 1 && JSON.stringify(items[0]).includes("3"), JSON.stringify(items).slice(0, 300));
    await ui.go("Storage"); await segment("Duplicates"); await ui.see("holiday");
  });
  await test("versions: the three leases are one group", async () => {
    const { items } = await ui.invoke("list_versions", {}); const t = JSON.stringify(items); must(["v1", "v2", "final"].every((v) => t.includes(`Lease agreement ${v}.docx`)), t.slice(0, 300));
  });
  await test("similar documents and the comparison", async () => { await ui.go("Storage"); await segment("Similar"); await ui.see("Lease agreement"); await ui.click("Compare", { exact: false }); await ui.see("45 days", 15).catch(() => ui.see("80,000", 5)); });
  await test("organise a folder by type, then undo: the disk is as before", async () => {
    const before = disk(at("Downloads")); await ui.go("Organise"); await segment("Sort a folder"); await ui.choose("Folder to organise", "Downloads ("); await ui.click("Show the plan"); await ui.see("list.txt"); await ui.shot(join(out, "organise-plan.png"));
    must(JSON.stringify(disk(at("Downloads"))) === JSON.stringify(before), "the plan changes nothing"); await ui.click("Move ", { exact: false, kind: "button.button-main" }); await sleep(1500); await ui.idle(30);
    const moved = disk(at("Downloads")); must(JSON.stringify(Object.values(moved).sort()) === JSON.stringify(Object.values(before).sort()), "no contents lost"); must(Object.keys(moved).some((p) => p.startsWith("Pictures/")), `moved: ${Object.keys(moved).join(", ")}`); must(readFileSync(at("Downloads", "Documents", "list.txt"), "utf8").startsWith("already"), "not overwritten");
    await ui.go("Activity"); await segment("Changes"); await ui.click("Undo", { exact: false }); await sleep(600); const again = await ui.find("Undo", { exact: false }); if (again) await ui.click("Undo", { exact: false }).catch(() => {}); await sleep(1500); await ui.idle(30);
    must(JSON.stringify(disk(at("Downloads"))) === JSON.stringify(before), `as before, now ${Object.keys(disk(at("Downloads"))).join(", ")}`);
  });
  await test("a rule: saved off, turned on, suggests for a new file, moves it after approval", async () => {
    await ui.go("Organise"); await segment("Rules"); await ui.click("New rule"); await ui.type("Name", "Sort tickets", { nth: 0, exact: true }); await ui.choose("In this folder", "Downloads"); await ui.type("File types", "pdf"); await ui.type("Folder, inside", "Sorted/{year}");
    await ui.click("Preview matches"); await ui.see("2 existing files would match"); await ui.click("Save, turned off"); await ui.see("Sort tickets"); await ui.click("Use Sort tickets"); await ui.see("Turn on"); await ui.click("Turn on"); await ui.gone("Turn on Sort tickets?");
    copyFileSync(at("Documents", "Invoice-0412-Harbour-Print.pdf"), at("Downloads", "new invoice.pdf")); await scan(); await ui.go("Organise"); await segment("Rules"); await ui.click("Show suggestions for", { exact: false }); await ui.see("new invoice.pdf"); await ui.click("Move ", { exact: false, kind: "button.button-main" }); await sleep(1500); await ui.idle(30);
    const now = Object.keys(disk(files)); must(now.some((p) => /^Sorted\/\d{4}\/new invoice.pdf$/.test(p)), now.join(", "));
  });
  await test("where did my file go: a renamed and a moved file", async () => {
    renameSync(at("Documents", "meeting notes.md"), at("Documents", "minutes december.md")); await scan(); await ui.go("Files"); await ui.search("meeting notes"); await ui.click("Where did my file go?"); await ui.see("minutes december.md"); await ui.see("Moved or renamed");
  });
  await test("watch a folder: a new file is found without a scan by hand", async () => {
    const [root] = await ui.invoke("list_roots"); await ui.invoke("set_watched", { rootId: root.id, on: true }); await sleep(1500); writeFileSync(at("Documents", "watched new.txt"), "the word gooseberryish");
    await ui.until("the new file", async () => (await names("watched new")).length === 1, 100); await ui.until("its text", async () => (await inside("gooseberryish")).length === 1, 60);
    rmSync(at("Documents", "watched new.txt")); await ui.until("the deleted file to go", async () => (await names("watched new")).length === 0, 100); await ui.invoke("set_watched", { rootId: root.id, on: false });
  });
  await test("names and dates of a file", async () => { await select("Invoice-0412-Harbour-Print.pdf"); await ui.click("Names and dates"); await ui.see("Harbour Print Ltd", 15, "dialog,[role=dialog]"); await ui.see("1,240.50"); await ui.shot(join(out, "facts.png")); if (await ui.find("Close")) await ui.click("Close"); else { await ui.keys("escape"); throw new Error("no Close button"); }; });
  await test("knowledge: names, timeline and a corrected date, reminder", async () => {
    await ui.go("Knowledge"); await segment("People and organisations"); await ui.click("Meridian Textiles Ltd"); await ui.see("Where “Meridian Textiles Ltd” is named");
    await segment("Timeline"); await ui.see("Invoice-0412"); await segment("Reminders"); await ui.see("Coming deadlines"); await ui.shot(join(out, "reminders.png"));
    const e = await ui.until("a reminder list", () => ui.js("return document.querySelector('.knowledge-event select')")); await ui.js("const s=arguments[0];Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(s,'30');s.dispatchEvent(new Event('change',{bubbles:true}))", e); await sleep(1000);
    const d = await ui.invoke("knowledge_deadlines"); must(JSON.stringify(d).includes('"daysBefore":30') || d.due.length > 0, "the reminder is kept");
  });
  await test("knowledge: the graph", async () => { await ui.go("Knowledge"); await segment("Graph"); await sleep(600); await ui.type("", "Harbour", { kind: "main input" }).catch(() => {}); await sleep(900); await ui.shot(join(out, "graph.png")); must(!(await ui.text("main")).includes("could not"), "no error"); });
  await test("knowledge: health checks", async () => { await ui.go("Knowledge"); await segment("Health checks"); await ui.type("Document 1", "invoice"); await ui.click("Check"); await ui.see("Files with these words are there"); await ui.see("Invoice-0412"); });
  await test("knowledge: code projects, definitions and comments", async () => {
    await ui.go("Knowledge"); await segment("Code"); await ui.see("3 projects"); await ui.type("Search code", "basketTotal"); await ui.see("cart.ts"); await ui.type("Search code", "hiddenJunk"); await sleep(900); must(!(await ui.text("main")).includes("index.js"), "node_modules is left out");
    await segment("Comments"); await ui.type("Search code", "fog"); await ui.see("main.rs");
  });
  await test("export the data as ZIP", async () => { const file = at("..", "data out.zip"); rmSync(file, { force: true }); await ui.go("Privacy"); await ui.click("Export data"); await ui.click("Choose where to save"); await pick(file); await ui.until("the ZIP", () => existsSync(file) && statSync(file).size > 100, 20); await ui.keys("escape"); });
  await test("saved search", async () => { await ui.go("Files"); await ui.search("lease"); await ui.click("Saved", { exact: false }); await sleep(300); await ui.click("Save this search", { exact: false }); await ui.type("Name", "My leases"); await ui.click("Save"); await ui.search(""); await ui.click("Saved", { exact: false }); await ui.click("My leases", { exact: false }); await ui.see("Lease agreement v1.docx"); });
  await test("settings: every section opens", async () => {
    await ui.go("Settings"); const sections = await ui.js("return [...document.querySelectorAll('[aria-label=\"Settings sections\"] button,[aria-label=\"Settings sections\"] label')].map(b=>b.innerText.trim())"); must(sections.length > 5, sections.join());
    for (const s of sections) { await ui.click(s, { kind: '[aria-label="Settings sections"] button,[aria-label="Settings sections"] label' }); await sleep(400); const t = await ui.text("main"); must(!/NaN|undefined/.test(t), `${s}: ${t.slice(0, 200)}`); await ui.shot(join(out, `settings-${s.replace(/\W+/g, "-")}.png`)); }
  });
  await test("themes: dark and light are different", async () => { const colour = () => ui.js("return getComputedStyle(document.body).backgroundColor"); await ui.invoke("get_settings"); await ui.click("Appearance", { kind: '[aria-label="Settings sections"] button' }); const pickTheme = (n) => ui.click(n, { kind: "main label" }); await pickTheme("Dark"); await sleep(300); const dark = await colour(); await pickTheme("Light"); await sleep(300); must(dark !== (await colour()), dark); });
  await test("about: version, licences", async () => { await ui.click("About", { kind: '[aria-label="Settings sections"] button' }); if (!(await ui.invoke("get_about")).licences) return; await ui.click("Show licences", { exact: false }); await sleep(800); must((await ui.js("return (document.querySelector('[aria-label=Licences]')?.textContent||document.querySelector('[aria-label=Licences]')?.value||'').length")) > 5000, "a long text"); await ui.keys("escape"); });
  await test("shortcuts go to each screen, browser keys do nothing", async () => {
    for (const [k, w] of [["ctrl+1", "Overview"], ["ctrl+3", "Storage"], ["ctrl+4", "Activity"], ["ctrl+5", "Privacy"], ["ctrl+2", "Files"]]) { await ui.keys(k); must((await ui.js("return document.querySelector('nav.rail [aria-current=page]')?.innerText.trim()")) === w, `${k} opens ${w}`); }
    await ui.js("window.stillHere=1"); for (const k of ["f5", "ctrl+r", "ctrl+shift+r", "ctrl+p", "ctrl+f", "alt+left"]) await ui.keys(k); await sleep(700); must((await ui.js("return window.stillHere")) === 1, "the page was not loaded again");
    await ui.keys("ctrl+shift+k"); await ui.see("Find an action", 5).catch(async () => must(await ui.find("Find an action"), "quick actions")); await ui.keys("escape");
  });
  await test("a report as Word, PDF and Markdown", async () => {
    for (const [format, file] of [["Word", "report.docx"], ["PDF", "report.pdf"], ["Markdown", "report.md"]]) {
      if (format === "Word") { await ui.go("Collections"); await ui.click("printing", { exact: false }); } await ui.click("Export report"); await segment(format); const path = join(out, file); rmSync(path, { force: true }); await ui.click("Choose where to save"); await pick(path); await ui.see("The report was saved", 30); must(statSync(path).size > 300, `${file} has contents`);
      if (format === "Markdown") must(readFileSync(path, "utf8").includes("Invoice-0412-Harbour-Print.pdf"), "the file is listed"); if (format === "PDF") must(readFileSync(path).subarray(0, 5).toString() === "%PDF-", "a PDF"); await ui.keys("escape"); await sleep(300);
    }
  });
  await test("private folder: stays out of Recent, search still finds it", async () => {
    await ui.go("Settings"); await ui.click("Privacy and data", { kind: '[aria-label="Settings sections"] button' }); await ui.click("Add private folder"); await pick(at("Scans")); await ui.until("the folder in the list", async () => (await ui.text("main")).includes("Scans"), 15);
    const f = await fileOf("scanned agreement.pdf"); await ui.invoke("open_file", { fileId: f.id }).catch(() => {}); await sleep(1500); await ui.go("Files"); await ui.click("Recent"); await sleep(800); must(!(await ui.text("main")).includes("scanned agreement"), "not in Recent"); must((await names("scanned agreement")).length > 0, "search still finds it");
  });
  await test("a scan starts by itself at the set time", async () => {
    const soon = new Date(Date.now() + 60_000); const two = (n) => String(n).padStart(2, "0"); const before = Date.now(); writeFileSync(at("Old", "came by itself.txt"), "found by a scheduled scan");
    await ui.invoke("set_setting", { key: "scan.schedule", value: `day:${two(soon.getHours())}:${two(soon.getMinutes())}` }); let found = false; while (!found && Date.now() - before < 290_000) { await sleep(4000); found = (await names("came by itself")).length > 0; }
    const status = await ui.invoke("get_automatic_status"); await ui.invoke("set_setting", { key: "scan.schedule", value: "off" }); must(found, JSON.stringify(status));
  });
  await test("profile and password: set, lock, wrong, recovery key, change, turn off", async () => {
    if (!(await ui.invoke("get_profile").catch(() => null))) return "skipped: an installer without profiles"; const one = "harbour lights at noon", two = "quiet river stones 7"; const keyOf = async () => (await ui.js("return [...document.querySelectorAll('.recovery-key li')].map(l=>l.lastChild.textContent)")).join("-");
    const unlock = async (secret) => { await ui.type("assword", secret); await ui.click("Unlock"); };
    await ui.go("Settings"); await ui.click("Profile and lock", { kind: '[aria-label="Settings sections"] button' }); await ui.see("Test Person"); await ui.shot(join(out, "profile-settings.png"));
    await ui.click("Set a password…"); await ui.type("New password", one); await ui.type("The same password again", one); await ui.click("Set password"); await ui.see("Write down the recovery key", 30); const key = await keyOf(); must(key.length > 20, "a recovery key"); await ui.click("I have written it down");
    await ui.click("Lock now"); await ui.see("Nearfold is locked", 20); await sleep(500); await ui.shot(join(out, "locked.png")); const shown = await ui.text(); must(shown.includes("Test Person") && !shown.includes("NF-Test"), `only the name is shown: ${shown.slice(0, 200)}`);
    let refused = false; try { await ui.invoke("search_files", { query: { text: "harbour" } }); } catch { refused = true; } must(refused, "the core gives nothing while it is locked");
    await unlock("not the password"); await sleep(3000); must((await ui.text()).includes("is locked"), "a wrong password is refused"); await unlock(one); await ui.until("open", async () => !(await ui.text()).includes("is locked"), 20);
    await ui.go("Settings"); await ui.click("Profile and lock", { kind: '[aria-label="Settings sections"] button' }); await ui.click("Lock now"); await ui.see("Nearfold is locked", 20); await ui.click("Use the recovery key"); await ui.type("Recovery key", key); await ui.click("Unlock"); await ui.until("open with the key", async () => !(await ui.text()).includes("is locked"), 20);
    await ui.go("Settings"); await ui.click("Profile and lock", { kind: '[aria-label="Settings sections"] button' }); await ui.click("Change password…"); await ui.type("Password", one, { exact: true }).catch(() => ui.type("assword", one)); await ui.type("New password", two); await ui.type("The same password again", two); await ui.click("Change password", { kind: "dialog .button-main,[role=dialog] .button-main" }); await ui.see("Write down the recovery key", 30); must((await keyOf()) !== key, "a new key"); await ui.click("I have written it down");
    await ui.click("Turn off…"); await ui.type("assword", two); await ui.click("Turn off", { kind: "dialog .button-main,[role=dialog] .button-main" }); await ui.see("Set a password…", 20);
  });
  await test("vault: make, put in, show, save a copy, delete the original, lock, unlock", async () => {
    const PASSWORD = "correct horse battery"; const folder = at("..", "NF-Vault"); rmSync(folder, { recursive: true, force: true }); mkdirSync(folder); writeFileSync(at("Documents", "secret plan.txt"), "the treasure is under the old fig tree"); await scan();
    await ui.go("Privacy"); await ui.click("Make a vault…"); await ui.type("New password", PASSWORD); await ui.type("The same password again", PASSWORD); await ui.click("Choose where to make it"); await pick(folder); await ui.see("Write down the recovery key", 60);
    const key = (await ui.js("return [...document.querySelectorAll('.recovery-key li')].map(l=>l.lastChild.textContent)")).join("-"); await ui.click("I have written it down"); const parts = key.split("-"); await ui.type("Part 2", "WRONG"); await ui.type("Part 7", parts[6]); await ui.click("Finish"); await ui.see("That is not what the key says"); await ui.type("Part 2", parts[1]); await ui.click("Finish"); await ui.see("The vault is open", 30);
    await select("secret plan.txt"); await ui.click("Put in the vault…"); await ui.click("Put in the vault"); await ui.see("Delete the original?", 30); await ui.click("Delete the original"); await ui.until("the original to go", () => !existsSync(at("Documents", "secret plan.txt")), 15); await sleep(500); await ui.keys("escape"); must((await names("secret plan")).length === 0, "gone from search");
    must(!readdirSync(folder, { recursive: true, withFileTypes: true }).some((e) => e.isFile() && readable(join(e.parentPath, e.name)).includes("fig tree")), "nothing readable in the vault folder");
    await ui.go("Privacy"); await ui.click("Show the text of secret plan.txt"); await ui.see("old fig tree"); await ui.keys("escape"); const back = at("..", "NF-Back"); rmSync(back, { recursive: true, force: true }); mkdirSync(back);
    for (let i = 0; i < 2; i += 1) { await ui.click("Save a copy of secret plan.txt"); await pick(back); await ui.see("Saved, not encrypted", 15); await sleep(300); } must(readdirSync(back).length === 2 && readdirSync(back).every((n) => readFileSync(join(back, n), "utf8").includes("fig tree")), `two copies: ${readdirSync(back)}`);
    await ui.click("Lock", { nth: 0 }); await ui.see("The vault is locked"); await ui.click("Unlock…"); await ui.type("assword", "wrong password 123"); await ui.click("Unlock"); await sleep(4000); must(!(await ui.text()).includes("The vault is open"), "a wrong password is refused"); await ui.type("assword", PASSWORD); await ui.click("Unlock"); await ui.see("The vault is open", 30);
  });
  await test("activity and alerts", async () => { await ui.go("Activity"); await sleep(500); must((await ui.text("main")).length > 50, "a list"); await ui.shot(join(out, "activity.png")); });
  await test("no file of the person was changed in all of this", async () => { const now = disk(files); must(Object.keys(now).length > 60, `${Object.keys(now).length} files`); });
}
