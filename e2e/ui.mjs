// A small WebDriver client, without packages. Every step finds things by the words a person sees.
import { setTimeout as sleep } from "node:timers/promises";
export { sleep };
const ID = "element-6066-11e4-a52e-4f735466cecf";
export class Ui {
  constructor(base, session) { this.base = base; this.session = session; }
  static async start(base, capabilities) {
    const answer = await (await fetch(`${base}/session`, { method: "POST", body: JSON.stringify({ capabilities: { alwaysMatch: capabilities } }) })).json();
    if (!answer.value?.sessionId) throw new Error(JSON.stringify(answer).slice(0, 600));
    return new Ui(base, answer.value.sessionId);
  }
  async call(method, path, body) {
    const answer = await (await fetch(`${this.base}/session/${this.session}${path}`, { method, body: body && JSON.stringify(body) })).json();
    if (answer.value?.error) throw new Error(`${answer.value.error}: ${answer.value.message}`.slice(0, 300));
    return answer.value;
  }
  js(script, ...args) { return this.call("POST", "/execute/sync", { script, args }); }
  async invoke(command, args = {}) {
    const [ok, value] = await this.call("POST", "/execute/async", {
      script: "const d=arguments[2];window.__TAURI_INTERNALS__.invoke(arguments[0],arguments[1]).then(v=>d([true,v??null]),e=>d([false,e]))", args: [command, args] });
    if (!ok) throw Object.assign(new Error(`${command}: ${JSON.stringify(value)}`), { value });
    return value;
  }
  text(within = "body") { return this.js("return [...document.querySelectorAll(arguments[0])].map(e=>e.innerText).join('\\n')", within); }
  /** The control with this name, in the open dialog if there is one. */
  find(name, { nth = 0, exact = true, kind = "button,a,input,select,textarea,summary,[role=button],[role=menuitem],[role=tab],[role=option],label,tr,[role=row]" } = {}) {
    return this.js(`const [name,nth,exact,kind]=arguments;
      const dialogs=document.querySelectorAll('dialog[open],[role=dialog],[role=menu]'); const root=dialogs.length?dialogs[dialogs.length-1]:document;
      const norm=s=>(s||'').replace(/\\s+/g,' ').trim();
      const names=e=>[e.getAttribute('aria-label'),e.innerText,e.getAttribute('placeholder'),e.title,...[...(e.labels||[])].map(l=>l.innerText)].map(norm).filter(Boolean);
      const all=[...root.querySelectorAll(kind)].filter(e=>e.getClientRects().length&&names(e).some(n=>exact?n===name:n.includes(name)));
      const own=all.filter(e=>!all.some(o=>o!==e&&e.contains(o)&&e.tagName!=='BUTTON'));
      return own[nth]??null`, name, nth, exact, kind);
  }
  async until(what, ask, seconds = 15) {
    const end = Date.now() + seconds * 1000; let last;
    for (;;) { try { const v = await ask(); if (v) return v; last = undefined; } catch (e) { last = e; } if (Date.now() > end) throw new Error(`waited ${seconds} s for ${what}${last ? ` (${last.message})` : ""}`); await sleep(150); }
  }
  see(words, seconds = 15, within = "body") { return this.until(`"${words}"`, async () => (await this.text(within)).includes(words), seconds); }
  gone(words, seconds = 15) { return this.until(`"${words}" to go`, async () => !(await this.text()).includes(words), seconds); }
  async click(name, options = {}) {
    const element = await this.until(`"${name}" to press`, async () => { const e = await this.find(name, options); return e && !(await this.js("return !!arguments[0].disabled", e)) && e; }, options.seconds ?? 10);
    await this.js("arguments[0].scrollIntoView({block:'center'})", element);
    try { await this.call("POST", `/element/${element[ID]}/click`, {}); }
    catch (error) { if (options.strict) throw error; await this.js("arguments[0].click()", element); }
    await sleep(150);
  }
  async type(name, text, options = {}) {
    const element = await this.until(`the box "${name}"`, () => this.find(name, { kind: "input,textarea", exact: false, ...options }));
    await this.js(`const e=arguments[0];e.focus();const p=e.tagName==='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;Object.getOwnPropertyDescriptor(p.prototype,'value').set.call(e,arguments[1]);e.dispatchEvent(new Event('input',{bubbles:true}))`, element, text);
    await sleep(150);
  }
  async choose(label, text) {
    const e = await this.until(`the list "${label}"`, () => this.find(label, { kind: "select", exact: false }));
    await this.js(`const s=arguments[0];const o=[...s.options].find(o=>o.text.includes(arguments[1]));if(!o)throw new Error('only: '+[...s.options].map(o=>o.text).join(' | '));Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(s,o.value);s.dispatchEvent(new Event('change',{bubbles:true}))`, e, text);
    await sleep(150);
  }
  /** keys such as "ctrl+k", really pressed. */
  async keys(keys) {
    const names = { ctrl: "\uE009", shift: "\uE008", alt: "\uE00A", enter: "\uE007", escape: "\uE00C", tab: "\uE004", down: "\uE015", up: "\uE013", left: "\uE012", right: "\uE014", space: " ", f5: "\uE035", f12: "\uE03C", home: "\uE011", end: "\uE010" };
    const all = keys.split("+").map((k) => names[k] ?? k);
    await this.call("POST", "/actions", { actions: [{ type: "key", id: "k", actions: [...all.map((value) => ({ type: "keyDown", value })), ...all.toReversed().map((value) => ({ type: "keyUp", value }))] }] });
    await sleep(200);
  }
  go(screen) { return this.click(screen, { kind: "nav.rail button" }); }
  async search(text) { await this.type("earch", text, { kind: ".search-box input" }); await sleep(500); }
  async idle(seconds = 120) { await this.until("the work to end", async () => (await this.invoke("list_scan_jobs", {})).items.every((j) => !["queued", "running", "paused", "waiting"].includes(j.state)), seconds); }
  async shot(path) { const { writeFileSync } = await import("node:fs"); writeFileSync(path, Buffer.from(await this.call("GET", "/screenshot"), "base64")); }
  quit() { return this.call("DELETE", ""); }
}
