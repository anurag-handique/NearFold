/** How the text of a code file is split into words of one colour. Small on purpose: it colours, it does not check. */
type Family = "markup" | "json" | "config" | "script" | "curly" | "query" | "style";
export type Language = { name: string; family: Family };
export type Tone = "comment" | "string" | "number" | "keyword" | "name";
export type Word = { start: number; end: number; tone: Tone };

const LANGUAGES: readonly (readonly [string, Family, string])[] = [
  ["XML", "markup", "xml xsd xsl xslt plist csproj vbproj fsproj vcxproj props targets config svg"],
  ["HTML", "markup", "html htm xhtml"],
  ["Vue", "markup", "vue"],
  ["Svelte", "markup", "svelte"],
  ["Astro", "markup", "astro"],
  ["JSON", "json", "json json5 jsonc jsonl ndjson"],
  ["YAML", "config", "yaml yml"],
  ["TOML", "config", "toml"],
  ["Configuration", "config", "ini cfg conf properties editorconfig gitattributes gitignore gitmodules dockerignore reg hcl tf nix"],
  ["Python", "script", "py pyi pyw"],
  ["Ruby", "script", "rb"],
  ["Shell script", "script", "sh bash zsh fish"],
  ["PowerShell", "script", "ps1 psm1 psd1"],
  ["R", "script", "r"],
  ["Perl", "script", "pl pm"],
  ["CMake", "script", "cmake"],
  ["Makefile", "script", "mk"],
  ["JavaScript", "curly", "js mjs cjs jsx"],
  ["TypeScript", "curly", "ts mts cts tsx"],
  ["C", "curly", "c h"],
  ["C++", "curly", "cpp cc cxx hpp hh hxx"],
  ["C#", "curly", "cs"],
  ["Java", "curly", "java"],
  ["Kotlin", "curly", "kt kts"],
  ["Rust", "curly", "rs"],
  ["Go", "curly", "go"],
  ["PHP", "curly", "php"],
  ["Swift", "curly", "swift"],
  ["Dart", "curly", "dart"],
  ["Scala", "curly", "scala"],
  ["Groovy", "curly", "groovy gradle"],
  ["Zig", "curly", "zig"],
  ["Protocol Buffers", "curly", "proto"],
  ["SQL", "query", "sql"],
  ["Lua", "query", "lua"],
  ["CSS", "style", "css"],
  ["SCSS", "style", "scss sass"],
  ["Less", "style", "less"],
];
const byExtension = new Map(LANGUAGES.flatMap(([name, family, all]) => all.split(" ").map((one) => [one, { name, family }] as const)));
const byName = new Map<string, Language>([
  ["dockerfile", { name: "Dockerfile", family: "script" }],
  ["makefile", { name: "Makefile", family: "script" }],
  ["cmakelists.txt", { name: "CMake", family: "script" }],
  ["gemfile", { name: "Ruby", family: "script" }],
  ["rakefile", { name: "Ruby", family: "script" }],
  ["jenkinsfile", { name: "Groovy", family: "curly" }],
]);

/** What a file is written in: by its name, or else by how its text begins. Undefined for text that is meant to be read. */
export function languageOf(fileName: string, beginning: string): Language | undefined {
  const name = fileName.toLowerCase();
  const known = byName.get(name) ?? byExtension.get(name.slice(name.lastIndexOf(".") + 1));
  if (known) return known;
  const start = beginning.trimStart().slice(0, 100).toLowerCase();
  if (start.startsWith("<?xml")) return byExtension.get("xml");
  if (start.startsWith("<!doctype html") || start.startsWith("<html")) return byExtension.get("html");
  if (start.startsWith("#!")) return { name: "Script", family: "script" };
  return undefined;
}

const KEYWORDS = new Set(
  (
    "abstract and as assert async await base begin bool boolean break byte case catch char class const constructor continue crate def default defer del delete do double elif else elseif end enum except explicit export extends extern false final finally float fn for foreach from fun func function global go goto if impl implements import in inline instanceof int interface internal is lambda let local long loop match mod module mut namespace new nil none nonlocal not null object operator or override package param pass private protected protocol pub public raise readonly ref require rescue return sealed self short signed sizeof static string struct super switch template then this throw throws trait true try type typedef typeof undefined union unless unsafe until use using val var virtual void volatile when where while with yield"
  ).split(" "),
);
const QUERY_WORDS = new Set(
  (
    "add all alter and as asc begin between by case check column commit constraint create cross default delete desc distinct do drop else elseif end exists false for foreign from full function group having if in index inner insert into is join key left like limit local nil not null offset on or order outer primary references repeat return right rollback select set table then transaction trigger true union unique until update values view when where while with"
  ).split(" "),
);

// Every pattern takes a whole word at a time, so that a very long line costs no more than it is long.
const BLOCK = String.raw`\/\*[\s\S]*?(?:\*\/|$)`;
const QUOTED = String.raw`"(?:\\[\s\S]|[^"\\\n])*"|'(?:\\[\s\S]|[^'\\\n])*'`;
const NUMBER = String.raw`(?<![\w.])-?\d[\w.]*`;
const PATTERNS: Record<Family, RegExp> = {
  markup: /(?<comment><!--[\s\S]*?(?:-->|$))|(?<keyword><[/?!]?[\w:.-]+|[/?]?>)|(?<string>(?<==\s?)(?:"[^"]*"|'[^']*'))|(?<name>[\w:.@-]+(?=\s?=\s?["']))|[\w:.@-]+/g,
  json: new RegExp(String.raw`(?<comment>${BLOCK}|\/\/[^\n]*)|(?<name>"(?:\\[\s\S]|[^"\\\n])*"(?=\s*:))|(?<string>${QUOTED})|(?<number>${NUMBER})|(?<word>[\w$]+)`, "g"),
  config: new RegExp(String.raw`(?<comment>(?<!\S)[#;][^\n]*)|(?<keyword>(?<![^\n])\[[^\]\n]*\])|(?<name>[\w.-]+(?=\s*(?:=|:(?:\s|$))))|(?<string>(?<![\w])(?:${QUOTED}))|(?<number>${NUMBER})|(?<word>[\w.-]+)`, "g"),
  script: new RegExp(String.raw`(?<comment>(?<!\S)#[^\n]*)|(?<string>"""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)|${QUOTED})|(?<number>${NUMBER})|(?<name>\$[\w:]+|@[\w.]+)|(?<word>\w+)`, "g"),
  curly: new RegExp(String.raw`(?<comment>${BLOCK}|\/\/[^\n]*)|(?<string>${QUOTED}|${"`"}(?:\\[\s\S]|[^${"`"}\\])*${"`"})|(?<number>${NUMBER})|(?<name>@\w+|(?<![^\n])[ \t]*#\w+)|(?<word>[\w$]+)`, "g"),
  query: new RegExp(String.raw`(?<comment>${BLOCK}|--[^\n]*)|(?<string>${QUOTED})|(?<number>${NUMBER})|(?<word>\w+)`, "g"),
  style: new RegExp(String.raw`(?<comment>${BLOCK})|(?<string>${QUOTED})|(?<number>(?<![\w.-])-?[\d.]*\d[\w%]*)|(?<keyword>[@.#][\w-]+)|(?<name>[\w$-]+(?=\s*:\s))|(?<word>[\w-]+)`, "g"),
};
const TONES: readonly Tone[] = ["comment", "string", "number", "keyword", "name"];

/** The coloured words of a text, in order. What is between them has the usual colour. */
export function wordsOf(text: string, { family }: Language): Word[] {
  const words: Word[] = [];
  for (const found of text.matchAll(PATTERNS[family])) {
    const { groups = {}, index } = found;
    const plain = groups["word"];
    let tone = TONES.find((each) => groups[each] !== undefined);
    if (plain && (family === "query" ? QUERY_WORDS.has(plain.toLowerCase()) : family !== "style" && KEYWORDS.has(plain))) tone = "keyword";
    if (tone) words.push({ start: index, end: index + found[0].length, tone });
  }
  return words;
}
