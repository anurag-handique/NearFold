// Checks the declared licence of every npm package in package-lock.json, direct or not.
import { readFileSync } from "node:fs";

/** Fine to ship inside the app. */
const SHIPPED = new Set(["MIT", "Apache-2.0", "ISC", "BSD-3-Clause"]);
/** Also fine for build and test tools, which are never shipped. */
const TOOLS = new Set([...SHIPPED, "MPL-2.0", "BSD-2-Clause"]);

/** Understands plain "A OR B" and "A AND B". Anything more complex is refused for a person to read. */
function isAllowed(expression, allowed) {
  if (typeof expression !== "string") return false;
  const plain = expression.replace(/^\(([^()]*)\)$/, "$1");
  if (plain.includes(" OR ")) return plain.split(" OR ").some((part) => isAllowed(part, allowed));
  if (plain.includes(" AND ")) return plain.split(" AND ").every((part) => isAllowed(part, allowed));
  return allowed.has(plain);
}

const lockFile = process.argv[2] ?? "package-lock.json";
const packages = Object.entries(JSON.parse(readFileSync(lockFile, "utf8")).packages).filter(
  ([path]) => path !== "",
);
const refused = packages.filter(
  ([, info]) => !isAllowed(info.license, info.dev || info.devOptional ? TOOLS : SHIPPED),
);

for (const [path, info] of refused) {
  console.error(`${path} ${info.version}: licence "${info.license ?? "not declared"}" is not allowed`);
}
if (packages.length === 0) console.error(`No packages found in ${lockFile}`);
if (refused.length > 0 || packages.length === 0) process.exit(1);

const shipped = packages.filter(([, info]) => !info.dev && !info.devOptional).length;
console.log(`${packages.length} npm packages have an allowed licence; ${shipped} of them ship in the app`);
