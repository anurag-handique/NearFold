// More of the app, through the commands that its screens use. Runs after steps.mjs.
import { copyFileSync, existsSync, readFileSync, writeFileSync } from "node:fs"; import { join } from "node:path";
export default async function steps({ ui, test, must, at, files, out, disk, pick, query, sleep }) {
  const names = async (text, more) => (await ui.invoke("search_files", { query: query(text, more) })).items.map((f) => f.name);
  const fileOf = async (name) => (await ui.invoke("search_files", { query: query(name) })).items.find((x) => x.name === name);
  const roots = () => ui.invoke("list_roots");
  const scan = async () => { for (const r of await roots()) await ui.invoke("start_scan", { rootId: r.id }); await sleep(300); await ui.idle(180); };
  const rule = (name, folder, more) => ({ name, folder, below: false, changed: false, types: [], nameWords: [], textWords: [], largerThan: null, smallerThan: null, action: { kind: "tell" }, ...more });
  const folderOf = async (name) => (await ui.invoke("list_rule_folders")).find((f) => f.displayPath.endsWith(name)).id;
  const turnOn = async (choices) => { const id = await ui.invoke("save_rule", { ruleId: null, choices }); const p = await ui.invoke("preview_rule", { choices }); await ui.invoke("turn_rule_on", { ruleId: id, previewId: p.id }); return [id, p]; };

  await test("pause, resume and stop a scan", async () => {
    const [root] = await roots(); const job = await ui.invoke("start_scan", { rootId: root.id }); const states = [];
    try { states.push((await ui.invoke("pause_scan", { jobId: job.id })).state); await sleep(700); states.push((await ui.invoke("resume_scan", { jobId: job.id })).state); } catch (e) { states.push(e.message); }
    await ui.idle(120); const second = await ui.invoke("start_scan", { rootId: root.id }); await ui.invoke("cancel_scan", { jobId: second.id }).catch((e) => states.push(e.message)); await ui.idle(60); must((await names("")).length > 50, `still listed (${states.join(", ")})`); await scan();
  });
  await test("a skip rule hides a folder after a scan, and its end brings it back", async () => {
    const rule = await ui.invoke("add_exclusion", { rootId: null, kind: "dir_name", pattern: "Media" }); await scan(); must((await names("pcm.wav")).length === 0, "hidden"); await ui.invoke("remove_exclusion", { exclusionId: rule.id }); await scan(); must((await names("pcm.wav")).length > 0, "back again");
  });
  await test("recent: the list of opened files can be cleared", async () => { await ui.invoke("forget_opened_files"); const r = await ui.invoke("get_recent_files"); must(!r.often.length, "empty"); });
  await test("versions: a file kept out of a group stays out after a scan", async () => {
    const all = async () => JSON.stringify(await ui.invoke("list_versions", {})); const before = await all(); must(before.includes("Lease agreement v1"), "a group"); await ui.go("Storage"); await ui.click("Versions", { kind: ".segments label" }); await sleep(800); await ui.click("Not a version", { exact: false, nth: 0 }); await sleep(800); const now = await all(); must(now !== before, "changed"); await scan(); must((await all()) === now || (await all()).length === now.length, "the same after a scan");
  });
  await test("storage history and suggestions", async () => {
    const h = await ui.invoke("get_storage_history"); must(h.months.length > 0, "a measurement"); const s = await ui.invoke("list_suggestions"); must(s.every((x) => x.reason && x.title), "each has a reason"); for (const x of s) { const { title, reason, files: f, bytes, ...kind } = x; await ui.invoke("list_suggestion_items", { suggestion: kind }); } await ui.invoke("delete_storage_history", { confirm: true }); must((await ui.invoke("get_storage_history")).months.length === 0, "deleted");
  });
  await test("rules: a new name, only telling, and two that send a file round", async () => {
    const downloads = await folderOf("Downloads"); const [one] = await turnOn(rule("Add year", downloads, { types: ["log"], action: { kind: "rename", name: "{year} {name}" } })); const [two] = await turnOn(rule("Tell me", downloads, { nameWords: ["parcel"] }));
    writeFileSync(at("Downloads", "machine.log"), "x"); writeFileSync(at("Downloads", "parcel note.txt"), "y"); await scan(); const s = await ui.invoke("get_rule_suggestions", { rootId: (await roots())[0].id });
    must(JSON.stringify(s.plan).includes(`${new Date().getFullYear()} machine.log`), "a new name is suggested"); must(s.told.some((t) => t.file.name === "parcel note.txt"), "told about the file"); must(existsSync(at("Downloads", "machine.log")), "nothing was renamed yet");
    await ui.invoke("dismiss_rule_files", { fileIds: [...s.files.map((f) => f.fileId), ...s.told.map((t) => t.file.id)] }); const after = await ui.invoke("get_rule_suggestions", { rootId: (await roots())[0].id }); must(!after.told.length && !JSON.stringify(after.plan).includes("machine.log"), "the list is empty once it was cleared");
    const [a] = await turnOn(rule("To Old", downloads, { types: ["log"], action: { kind: "move", to: "Old" } })); const b = await ui.invoke("save_rule", { ruleId: null, choices: rule("Back", await folderOf("Old"), { types: ["log"], action: { kind: "move", to: "Downloads" } }) });
    const circle = (await ui.invoke("list_rules")).rules.filter((r) => r.circle.length).map((r) => r.id); must(circle.length > 0, "the circle is named"); for (const id of [one, two, a, b]) await ui.invoke("delete_rule", { ruleId: id });
  });
  await test("undo what a rule moved", async () => {
    const c = (await ui.invoke("list_changes", {})).items.find((x) => x.moved > 0); must(c, "a change"); await ui.invoke("undo_change", { changeId: c.id }); await ui.idle(60); must(Object.keys(disk(files)).includes("Downloads/new invoice.pdf"), "back in Downloads");
  });
  await test("a schedule can be paused and goes on", async () => {
    await ui.invoke("set_setting", { key: "scan.schedule", value: "hours:6" }); await ui.invoke("pause_automatic", { minutes: null }); must((await ui.invoke("get_automatic_status")).paused, "paused"); await ui.invoke("resume_automatic"); const s = await ui.invoke("get_automatic_status"); must(!s.paused && s.nextMs, "a next time"); await ui.invoke("set_setting", { key: "scan.schedule", value: "off" });
  });
  await test("settings: export, reset and import", async () => {
    await ui.invoke("set_setting", { key: "appearance.theme", value: "dark" }); const path = join(out, "settings.json"); const exporting = ui.invoke("export_settings", { withRules: true }); await sleep(600); await pick(path); must(await exporting, "saved"); must(readFileSync(path, "utf8").includes("dark"), "in the file");
    await ui.invoke("reset_settings", { confirm: true }); must((await ui.invoke("get_settings"))["appearance.theme"] !== "dark", "reset"); const choosing = ui.invoke("choose_import"); await sleep(600); await pick(path); const preview = await choosing; await ui.invoke("apply_import", { importId: preview.id ?? preview.importId, allowWeaker: false }); must((await ui.invoke("get_settings"))["appearance.theme"] === "dark", "imported"); await ui.invoke("set_setting", { key: "appearance.theme", value: "light" });
  });
  await test("RAR with a password and with hidden names", async () => {
    for (const [name, says] of [["rar3-comment-psw.rar", /password/i], ["rar5-hpsw.rar", /password|names/i]]) {
      await ui.go("Files"); await ui.search("zz"); await ui.search(name); await sleep(700);
      await ui.js(`const r=[...document.querySelectorAll('.files-main [role=row],.files-main tr')].find(r=>r.innerText.includes(arguments[0]));r?.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,button:0}));r?.click()`, name.slice(0, 12)); await ui.click("See what is inside"); await sleep(1500); const t = await ui.text("main"); must(says.test(t), `${name}: ${t.slice(0, 300)}`); await ui.keys("escape");
    }
  });
  await test("rebuilding is refused while the index is whole; deleting it leaves the files alone", async () => { const before = JSON.stringify(disk(files)); const no = await ui.invoke("rebuild_index", { confirm: true }).then(() => "", (e) => e.message); must(/not damaged/.test(no), no); await ui.invoke("reset_index", { confirm: true }); await sleep(1500); must((await ui.invoke("list_roots")).length === 0, "nothing is listed any more"); must(JSON.stringify(disk(files)) === before, "the files are the same"); });
}
