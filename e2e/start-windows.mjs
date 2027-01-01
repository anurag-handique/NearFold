// Opens the installed app so that the steps can use its window. Only for GitHub's Windows machines.
import { spawn } from "node:child_process";
import { join } from "node:path";
import { Ui, sleep } from "./ui.mjs";
import { save } from "./system.mjs";
const program = join(process.env.LOCALAPPDATA, "Nearfold", "nearfold.exe");
spawn(program, { detached: true, stdio: "ignore", env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222" } }).unref();
spawn(join(process.env.EDGEWEBDRIVER, "msedgedriver.exe"), ["--port=4444"], { detached: true, stdio: "ignore" }).unref();
let ui;
for (let i = 0; i < 30 && !ui; i += 1) {
  await sleep(1000);
  ui = await Ui.start("http://127.0.0.1:4444", { browserName: "webview2", "ms:edgeOptions": { debuggerAddress: "127.0.0.1:9222" } }).catch((error) => { if (i > 27) throw error; });
}
await ui.call("POST", "/timeouts", { script: 600000 });
save(ui);
await ui.until("the page", async () => (await ui.text()).length > 20, 30);
console.log((await ui.text()).slice(0, 200));
process.exit(0);
