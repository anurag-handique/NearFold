// The same steps through the developer protocol of WebView2, because its driver does not attach to this app.
import { Ui, sleep } from "./ui.mjs";
const ID = "element-6066-11e4-a52e-4f735466cecf";
const WRAP = `(() => { const all = (window.__nf ??= []); const ID = ${JSON.stringify(ID)};
  const out = (v) => v instanceof Element ? { [ID]: String(all.push(v) - 1) } : Array.isArray(v) ? v.map(out) : v;
  const back = (v) => v && typeof v === "object" && ID in v ? all[v[ID]] : Array.isArray(v) ? v.map(back) : v;
  return { out, back }; })()`;
export class Cdp extends Ui {
  static async attach(port) {
    const pages = await (await fetch(`http://127.0.0.1:${port}/json`, { signal: AbortSignal.timeout(3000) })).json();
    const page = pages.find((p) => p.type === "page"); if (!page) throw new Error(`no page: ${JSON.stringify(pages).slice(0, 300)}`);
    const ui = new Cdp("cdp", String(port)); ui.socket = new WebSocket(page.webSocketDebuggerUrl); ui.waiting = new Map(); ui.next = 1;
    await new Promise((yes, no) => { ui.socket.onopen = yes; ui.socket.onerror = () => no(new Error("socket")); });
    ui.socket.onmessage = ({ data }) => { const m = JSON.parse(data); ui.waiting.get(m.id)?.(m); ui.waiting.delete(m.id); };
    return ui;
  }
  send(method, params = {}) { const id = this.next++; return new Promise((yes, no) => { const timer = setTimeout(() => no(new Error(`${method} gave no answer`)), 600_000); this.waiting.set(id, (m) => { clearTimeout(timer); m.error ? no(new Error(m.error.message)) : yes(m.result); }); this.socket.send(JSON.stringify({ id, method, params })); }); }
  async run(body, args, wait) {
    const call = wait ? `new Promise((done) => { (function(){${body}}).apply(null, [...args, done]) })` : `(function(){${body}}).apply(null, args)`;
    const r = await this.send("Runtime.evaluate", { expression: `(async () => { const w = ${WRAP}; const args = w.back(${JSON.stringify(args)}); return w.out(await ${call}); })()`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description?.slice(0, 300) ?? r.exceptionDetails.text);
    return r.result.value ?? null;
  }
  async call(method, path, body) {
    if (path === "/execute/sync") return this.run(body.script, body.args, false);
    if (path === "/execute/async") return this.run(body.script, body.args, true);
    const click = /^\/element\/(\d+)\/click$/.exec(path);
    if (click) {
      const [x, y, top] = await this.run("const e=arguments[0];const r=e.getBoundingClientRect();const x=r.x+r.width/2,y=r.y+r.height/2;const t=document.elementFromPoint(x,y);return [x,y,!!t&&(e.contains(t)||t.contains(e))]", [{ [ID]: click[1] }], false);
      if (!top) throw new Error("something covers it");
      for (const type of ["mouseMoved", "mousePressed", "mouseReleased"]) await this.send("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", clickCount: type === "mouseMoved" ? 0 : 1 });
      return null;
    }
    if (path === "/screenshot") return (await this.send("Page.captureScreenshot", { format: "png" })).data;
    if (path === "/actions") {
      const codes = { "\uE009": ["Control", 17, 2], "\uE008": ["Shift", 16, 8], "\uE00A": ["Alt", 18, 1], "\uE007": ["Enter", 13], "\uE00C": ["Escape", 27], "\uE004": ["Tab", 9], "\uE015": ["ArrowDown", 40], "\uE013": ["ArrowUp", 38], "\uE012": ["ArrowLeft", 37], "\uE014": ["ArrowRight", 39], "\uE035": ["F5", 116], "\uE03C": ["F12", 123] };
      let modifiers = 0;
      for (const { type, value } of body.actions[0].actions) {
        const [key, code, bit] = codes[value] ?? [value, value.toUpperCase().charCodeAt(0)]; const down = type === "keyDown";
        if (bit && down) modifiers |= bit; if (bit && !down) modifiers &= ~bit;
        await this.send("Input.dispatchKeyEvent", { type: down ? "rawKeyDown" : "keyUp", key, windowsVirtualKeyCode: code, modifiers, ...(key === "Enter" && down && { type: "keyDown", text: "\r" }) });
      }
      return null;
    }
    if (method === "DELETE") { this.socket.close(); return null; }
    throw new Error(`not made: ${path}`);
  }
}
export { sleep };
