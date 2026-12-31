//! Files made to be slow, endless or misleading.

use nearfold_code_map::{Language, Limits, Reason, outline};
use std::time::{Duration, Instant};

const ALL: [Language; 5] = [
    Language::Rust,
    Language::TypeScript,
    Language::TypeScriptJsx,
    Language::JavaScript,
    Language::Python,
];

const SAMPLES: [&str; 3] = [
    "/// a\nimpl<T> A for B<T> { fn a() { r#\"b\"#; 'c'; /* d /* e */ */ } } macro_rules! f { () => {} }\n",
    "/** a */ class B<T> extends C { d = async (e) => `f${`g`}`; } const h = <i j=\"k\">l{/m[/]/}</i>;\n",
    "'''a'''\nclass B:\n  \"\"\"c\"\"\"\n  async def d(e): return f'g' # h\nI = {\n 'j': 1}\n",
];

#[test]
fn repeated_pieces_stay_fast() {
    // Each is the start of something that needs its end.
    let pieces = [
        "(",
        "[",
        "{",
        "<",
        "/*",
        "'",
        "\"",
        "`",
        "`${",
        "r#\"",
        "'''",
        "\"\"\"",
        "impl ",
        "impl<",
        "const a=",
        "const a:",
        "const a=(",
        "const a=<",
        "const a=function(",
        "class ",
        "class a<",
        "class a{b(",
        "class a{b=(",
        "function a(",
        "function a():",
        "<a ",
        "<a>",
        "<a b={",
        "x=<a>",
        "</",
        "/",
        "x=/",
        "x=/[",
        "def ",
        "class a:\n ",
        "def a():",
        "#",
        "# \n",
        "// \n",
        "\\",
        "\n",
        "\t",
        "})",
        "([{",
        "macro_rules!",
        "mod a{",
        "'a",
        "r####",
        "a.",
        "exports.a=",
        ")",
        "}",
        "गी",
        "\u{202e}",
        "async ",
        "type a=",
        "a\r",
    ];
    for piece in pieces {
        let text = piece.repeat((128 << 10) / piece.len());
        for language in ALL {
            let started = Instant::now();
            let result = outline(&text, language, &Limits::default(), &|| false);
            assert!(result.is_ok(), "{piece:?} {language:?} {result:?}");
            assert!(
                started.elapsed() < Duration::from_secs(8),
                "{piece:?} {language:?} was slow"
            );
        }
    }
}

#[test]
fn cut_and_changed_files_cause_no_crash() {
    let mut random = 1_u32;
    for sample in SAMPLES {
        let letters: Vec<char> = sample.chars().collect();
        for language in ALL {
            for length in 0..letters.len() {
                let text: String = letters[..length].iter().collect();
                assert!(outline(&text, language, &Limits::default(), &|| false).is_ok());
            }
            for _ in 0..3000 {
                let mut changed = letters.clone();
                for _ in 0..4 {
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    let signs = [
                        '"', '\'', '`', '/', '*', '{', '}', '<', '>', '\\', '\n', 'ग', '#', '$',
                    ];
                    let place = random as usize / 16 % changed.len();
                    changed[place] = signs[random as usize % signs.len()];
                }
                let text: String = changed.iter().collect();
                let result = outline(&text, language, &Limits::default(), &|| false);
                assert!(result.is_ok(), "{language:?} {text}");
            }
        }
    }
}

#[test]
fn limits_cut_the_lists_and_say_so() {
    let text = format!("// {}\nfn a() {{}}\nfn b() {{}}\n\n// c\n", "x".repeat(100));
    let limits = Limits {
        definitions: 1,
        comments: 1,
        comment_letters: 10,
        ..Limits::default()
    };
    let found = outline(&text, Language::Rust, &limits, &|| false).unwrap();
    assert!(found.truncated);
    assert_eq!((found.definitions.len(), found.comments.len()), (1, 1));
    assert_eq!(found.comments[0].text, format!("{}…", "x".repeat(10)));
}

#[test]
fn files_that_are_not_code_are_refused() {
    let limits = Limits {
        text_bytes: 5,
        ..Limits::default()
    };
    let read = |text: &str| outline(text, Language::TypeScript, &limits, &|| false).unwrap_err();
    assert_eq!(read("123456"), Reason::TooLarge);
    assert_eq!(read("G\0"), Reason::NotText);
}

#[test]
fn cancelling_and_the_time_limit_stop_it() {
    let text = "fn a() {}\n".repeat(50_000);
    let asked = std::cell::Cell::new(0);
    let cancel = || asked.replace(asked.get() + 1) == 2;
    let result = outline(&text, Language::Rust, &Limits::default(), &cancel);
    assert_eq!(result, Err(Reason::Cancelled));
    let limits = Limits {
        time: Duration::ZERO,
        ..Limits::default()
    };
    let result = outline(&text, Language::Rust, &limits, &|| false);
    assert_eq!(result, Err(Reason::TimedOut));
}

#[test]
fn unfinished_text_is_reported() {
    for (text, language) in [
        ("/* a", Language::Rust),
        ("\"a", Language::Rust),
        ("'''a", Language::Python),
        ("`a", Language::JavaScript),
    ] {
        let found = outline(text, language, &Limits::default(), &|| false).unwrap();
        assert!(found.unfinished, "{text}");
    }
    let found = outline("fn a() {}", Language::Rust, &Limits::default(), &|| false).unwrap();
    assert!(!found.unfinished);
}

#[test]
fn hidden_letters_are_taken_out_and_debug_shows_no_content() {
    let text = "// SECRET \u{202e}txet\u{2066}\nfn SECRET() {}\n";
    let found = outline(text, Language::Rust, &Limits::default(), &|| false).unwrap();
    assert_eq!(found.comments[0].text, "SECRET txet");
    assert!(!format!("{found:?}").contains("SECRET"));
}
