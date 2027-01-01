// Opens the installed app so that the steps can use its window. Only for GitHub's Windows machines.
import { execSync, spawn } from "node:child_process";
import { join } from "node:path";
import { Cdp, sleep } from "./cdp.mjs";
const program = join(process.env.LOCALAPPDATA, "Nearfold", "nearfold.exe");
// WebView2 takes no arguments from the environment when the app runs as administrator, as it does here.
execSync(`reg add "HKLM\\SOFTWARE\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments" /v nearfold.exe /t REG_SZ /d "--remote-debugging-port=9222" /f`);
spawn(program, { detached: true, stdio: "ignore", env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9222" } }).unref();
let ui, last;
for (let i = 0; i < 25 && !ui; i += 1) { await sleep(1000); ui = await Cdp.attach(9222).catch((error) => { last = error; }); }
if (!ui) {
  console.log("not attached:", last?.message, last?.cause?.message);
  console.log(execSync(`powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \\"name='msedgewebview2.exe'\\" | Select-Object -First 1 -ExpandProperty CommandLine; Get-NetTCPConnection -State Listen | Where-Object LocalAddress -eq 127.0.0.1 | Select-Object LocalPort,OwningProcess"`, { encoding: "utf8" }));
  process.exit(1);
}
await ui.until("the page", async () => (await ui.text()).length > 20, 30);
console.log((await ui.text()).slice(0, 200));
process.exit(0);
