// Puts website/web.ts, as one small script, into website/index.html, so that the page stays a single file.
import { readFileSync, writeFileSync } from "node:fs";
import { rolldown } from "rolldown";

const page = "website/index.html";
const bundle = await rolldown({ input: "website/web.ts" });
const { output } = await bundle.generate({ format: "iife", minify: true });
const code = output[0].code.trim();
if (code.includes("</script")) throw new Error("The script would end too early.");
const html = readFileSync(page, "utf8");
const made = html.replace(/<script>[^]*<\/script>/, () => `<script>${code}</script>`);
if (!made.includes(code)) throw new Error("The page has no place for the script.");
writeFileSync(page, made);
console.log(`${page}: ${Math.round(Buffer.byteLength(made) / 1024)} KB`);
