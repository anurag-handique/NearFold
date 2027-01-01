// After the app was closed and opened again: what the person set is still there, and the first steps do not come back.
import { connect } from "./system.mjs"; import { sleep } from "./ui.mjs";
const ui = await connect(); await sleep(3000); let bad = 0; const check = (ok, what) => { console.log(`${ok ? "pass" : "FAIL"}  after a restart: ${what}`); bad += !ok; };
const t = await ui.text(); check(!/Welcome to|Set up your profile/.test(t), "no first steps"); check(/files indexed/.test(t), "the index is there");
const p = await ui.invoke("get_profile").catch(() => null); check(p?.name === "Test Person" && p.finished, "the profile is kept");
await ui.go("Collections"); await ui.see("printing"); await ui.see("Lease papers"); check(true, "tags and collections are kept");
await ui.go("Files"); await ui.search("harbour"); await ui.see("Invoice-0412-Harbour-Print.pdf"); check(true, "search works");
console.log("Windows Hello here:", await ui.invoke("get_hello").catch(String));
process.exit(bad);
