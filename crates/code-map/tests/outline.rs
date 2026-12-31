use nearfold_code_map::{Kind, Language, Limits, Outline, outline};

fn read(text: &str, language: Language) -> Outline {
    outline(text, language, &Limits::default(), &|| false).unwrap()
}

/// Each definition as `line kind name` with `< around` if there is something around it.
fn definitions(text: &str, language: Language) -> Vec<String> {
    read(text, language)
        .definitions
        .into_iter()
        .map(|found| {
            let around = found
                .inside
                .map_or(String::new(), |name| format!(" < {name}"));
            format!("{} {:?} {}{around}", found.line, found.kind, found.name)
        })
        .collect()
}

/// Each comment as `first-last text`, with `!` for documentation.
fn comments(text: &str, language: Language) -> Vec<String> {
    read(text, language)
        .comments
        .into_iter()
        .map(|found| {
            let sign = if found.documentation { "!" } else { "" };
            format!(
                "{}-{} {sign}{}",
                found.first_line, found.last_line, found.text
            )
        })
        .collect()
}

#[test]
fn rust_definitions() {
    let text = r##"#!/usr/bin/env run
mod outer {
    pub(crate) struct Point<T: Fn() -> u8>(T);
    impl<T> std::fmt::Debug for Point<T> where T: Copy {
        const SIZE: usize = 1;
        type Out = u8;
        pub const unsafe fn size<const N: usize>(&'static self) -> impl Iterator { fn helper() {} }
    }
}
enum Kind { A, B }
union Bits { a: u8 }
trait Shape { fn area(&self); }
static mut COUNT: u32 = 0;
const _: () = ();
const TEXT: &str = "fn not_this() {} \" fn nor_this() {}";
const RAW: &str = r#"fn "not" this() {}"#;
type Callback = fn(u8) -> *const u8;
macro_rules! make { ($name:ident) => { fn $name() {} } }
fn r#type(c: char) { let union = 'f'; let q = '\''; let l: &'static str = "\u{1f600}"; }
fn गीत() {}
"##;
    assert_eq!(
        definitions(text, Language::Rust),
        [
            "2 Module outer",
            "3 Struct Point < outer",
            "5 Constant SIZE < Point",
            "6 Type Out < Point",
            "7 Method size < Point",
            "7 Function helper < size",
            "10 Enum Kind",
            "11 Union Bits",
            "12 Trait Shape",
            "12 Method area < Shape",
            "13 Variable COUNT",
            "15 Constant TEXT",
            "16 Constant RAW",
            "17 Type Callback",
            "18 Macro make",
            "19 Function type",
            "20 Function गीत",
        ]
    );
}

#[test]
fn rust_comments() {
    let text = "//! About the file.\n//! More.\n\n/// Adds.\n// Plain.\n//// Not documentation.\nfn a() {} // behind\n\
                // below\n/* one /* inside */ still one */\n/** Long.\n * Second.\n */\nconst A: &str = \"// text\";\n///\n";
    assert_eq!(
        comments(text, Language::Rust),
        [
            "1-2 !About the file.\nMore.",
            "4-4 !Adds.",
            "5-6 Plain.\nNot documentation.",
            "7-7 behind",
            "8-8 below",
            "9-9 one /* inside */ still one",
            "10-12 !Long.\nSecond.",
        ]
    );
}

#[test]
fn typescript_definitions() {
    let text = r"
export interface Shape<T> { area(): number; type: string }
export type Id = string | number;
export const enum Color { Red }
declare namespace Api { function call(): void; const version: string; }
export abstract class Box<T extends { a: string }> extends Base<T> implements Shape<T> {
  private readonly size = compute(1);
  #secret = 1;
  constructor(private a: string) { super(); }
  static async *items(): AsyncGenerator<{ a: string }> { if (this.size) { run(); } }
  get #hidden(): number { return 1; }
  readonly onClick = async (event: Event): Promise<void> => { const inner = () => 1; };
  abstract later(): void;
}
export default function <T,>(a: T) { return a; }
export async function load(): Promise<{ a: string }> { const local = 1; function deep() {} }
export const total = a < b, other = 1;
const typed: (a: number) => Map<string, number> = (a) => new Map();
let result = (function () { return 1; })();
const cast = <T>(value: T): value is NonNullable<T> => true;
";
    assert_eq!(
        definitions(text, Language::TypeScript),
        [
            "2 Trait Shape",
            "3 Type Id",
            "4 Enum Color",
            "5 Module Api",
            "5 Function call < Api",
            "5 Variable version < Api",
            "6 Struct Box",
            "10 Method items < Box",
            "11 Method #hidden < Box",
            "12 Method onClick < Box",
            "12 Function inner < onClick",
            "13 Method later < Box",
            "16 Function load",
            "16 Function deep < load",
            "17 Variable total",
            "18 Function typed",
            "19 Variable result",
            "20 Function cast",
        ]
    );
}

#[test]
fn javascript_text_patterns_and_markup_hide_nothing() {
    let text = r#"const pattern = /[/"'`]function no() {}/g, half = a / b / c;
const long = `function no() {} ${ [1].map(function yes() { return `${"}"}`; }) } class No {}`;
exports.share = function () {};
module.exports.value = 1;
function View() {
  return <div title="function no() {}" onClick={() => { function click() {} }}>
    Don't // not a comment, https://nearfold.invalid
    {/* a comment */}
    <>{list.map((item) => <Item key={item} />)}</>
  </div>;
}
const After = class { method() {} };
var object = { function: 1, class: 2, type: 3 };
const less = a <b, more = 1; // the end
"#;
    assert_eq!(
        definitions(text, Language::JavaScript),
        [
            "1 Variable pattern",
            "2 Variable long",
            "2 Function yes",
            "3 Function share",
            "4 Variable value",
            "5 Function View",
            "6 Function click < View",
            "12 Variable After",
            "12 Method method < After",
            "13 Variable object",
            "14 Variable less",
        ]
    );
    assert_eq!(
        comments(text, Language::JavaScript),
        ["8-8 a comment", "14-14 the end"]
    );
}

#[test]
fn python_definitions_and_comments() {
    let text = "#!/usr/bin/python\n'''About\n  the file.'''\nimport os\nLIMIT: int = 3\nLIMIT = 4\nif LIMIT == 3:\n    def maybe(): pass\n\n\
                class Box(Base,\n    metaclass=Meta):\n    \"\"\"A box.\"\"\"\n    size = 1  # behind\n    @property\n    async def area(self) -> int:\n\
                \t# one\n\t# two\n\t\ttext = 'def no(): # no'\n\t\tdef inner(): \"Short.\"\n        return f\"\"\"class No: '''\"\"\"\n    def last(self): ...\n\
                type Id = int\ntype = 5\ndef गीत(): 'x' ; y = 1\nelse_ = \\\n  1\n";
    assert_eq!(
        definitions(text, Language::Python),
        [
            "5 Variable LIMIT",
            "8 Function maybe",
            "10 Struct Box",
            "15 Method area < Box",
            "19 Function inner < area",
            "21 Method last < Box",
            "22 Type Id",
            "23 Variable type",
            "24 Function गीत",
            "25 Variable else_",
        ]
    );
    assert_eq!(
        comments(text, Language::Python),
        [
            "2-3 !About\nthe file.",
            "12-12 !A box.",
            "13-13 behind",
            "16-17 one\ntwo",
            "19-19 !Short.",
            "24-24 !x",
        ]
    );
}

#[test]
fn every_kind_of_line_end_counts() {
    for end in ["\n", "\r\n", "\r"] {
        let text = [
            "\u{feff}# a",
            "# b",
            "def f():",
            "    pass",
            "class C: pass",
            "",
        ]
        .join(end);
        assert_eq!(
            definitions(&text, Language::Python),
            ["3 Function f", "5 Struct C"]
        );
        assert_eq!(comments(&text, Language::Python), ["1-2 a\nb"]);
        let text = ["// a", "// b", "fn f() {}", ""].join(end);
        assert_eq!(definitions(&text, Language::Rust), ["3 Function f"]);
        assert_eq!(comments(&text, Language::Rust), ["1-2 a\nb"]);
    }
}

#[test]
fn languages_are_told_by_the_name() {
    assert_eq!(Language::of("a/b.D.TS"), Some(Language::TypeScript));
    assert_eq!(Language::of("a.py/readme"), None);
    assert_eq!(
        Kind::Function,
        read("fn a() {}", Language::Rust).definitions[0].kind
    );
}
