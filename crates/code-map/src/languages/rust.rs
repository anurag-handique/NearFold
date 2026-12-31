use crate::Kind;
use crate::outline::Collector;
use crate::tokens::{RawComment, Reader, Result, TokenKind, Tokens};

pub fn read(reader: &mut Reader<'_>) -> Result<()> {
    if reader.follows("#!") && !reader.follows("#![") {
        reader.skip_line();
    }
    while !reader.is_at_end() {
        reader.check()?;
        let start = reader.at;
        match reader.byte(0) {
            b'/' if reader.byte(1) == b'/' => reader.line_comment(),
            b'/' if reader.byte(1) == b'*' => block_comment(reader),
            b'"' => text(reader, start),
            b'\'' => quote(reader),
            b'0'..=b'9' => reader.number(),
            b'r' | b'b' | b'c' if prefixed_text(reader) => {}
            byte if byte.is_ascii_whitespace() => reader.at += 1,
            _ => {
                if !reader.word(&[]) {
                    reader.sign(&["->", "=>", "::"]);
                }
            }
        }
    }
    Ok(())
}

/// Comments can hold comments.
fn block_comment(reader: &mut Reader<'_>) {
    let start = reader.at;
    let mut depth = 0_usize;
    loop {
        if reader.is_at_end() {
            reader.unfinished = true;
            break;
        } else if reader.follows("/*") {
            depth += 1;
            reader.at += 2;
        } else if reader.follows("*/") {
            depth -= 1;
            reader.at += 2;
            if depth == 0 {
                break;
            }
        } else {
            reader.at += 1;
        }
    }
    reader.comments.push(RawComment {
        start,
        end: reader.at,
    });
}

/// From the opening quote to the closing one.
fn text(reader: &mut Reader<'_>, start: usize) {
    reader.at += 1;
    loop {
        match reader.byte(0) {
            _ if reader.is_at_end() => {
                reader.unfinished = true;
                break;
            }
            b'"' => {
                reader.at += 1;
                break;
            }
            b'\\' => reader.skip_escaped(),
            _ => reader.at += 1,
        }
    }
    reader.push(TokenKind::Text, start);
}

/// `b"..."`, `r#"..."#` and the like. False if it is a word that starts with the same letter.
fn prefixed_text(reader: &mut Reader<'_>) -> bool {
    let start = reader.at;
    let mut length = 1;
    if matches!(reader.byte(0), b'b' | b'c') && reader.byte(1) == b'r' {
        length = 2;
    }
    let raw = reader.byte(length - 1) == b'r';
    let mut marks = 0;
    while raw && reader.byte(length + marks) == b'#' {
        marks += 1;
    }
    match reader.byte(length + marks) {
        b'"' if raw => {
            reader.at += length + marks + 1;
            // More marks than the language allows are not worth looking for.
            let end = format!("\"{}", "#".repeat(marks.min(255)));
            reader.skip_past(&end);
            reader.push(TokenKind::Text, start);
        }
        b'"' => {
            reader.at += length;
            text(reader, start);
        }
        b'\'' if !raw && reader.byte(0) == b'b' => {
            reader.at += length;
            quote(reader);
        }
        // `r#type` is the word `type`, used as a name.
        _ if raw && length == 1 && marks == 1 => {
            reader.at += 2;
            if !reader.word(&[]) {
                reader.at = start;
                return false;
            }
        }
        _ => return false,
    }
    true
}

/// A single letter such as `'a'`, or a lifetime such as `'a`.
fn quote(reader: &mut Reader<'_>) {
    let start = reader.at;
    reader.at += 1;
    if reader.byte(0) == b'\\' {
        reader.skip_escaped();
        // `'\u{1f600}'` and `'\x41'`
        while !reader.is_at_end() && !matches!(reader.byte(0), b'\'' | b'\n') {
            reader.at += 1;
        }
        reader.at += usize::from(reader.byte(0) == b'\'');
        reader.push(TokenKind::Text, start);
        return;
    }
    let Some(letter) = reader.letter() else {
        return;
    };
    if reader.byte(letter.len_utf8()) == b'\'' {
        reader.at += letter.len_utf8() + 1;
        reader.push(TokenKind::Text, start);
    } else {
        // Not a word: `'static` must not be taken for the keyword.
        while reader.byte(0).is_ascii_alphanumeric() || reader.byte(0) == b'_' {
            reader.at += 1;
        }
        reader.push(TokenKind::Number, start);
    }
}

pub fn define(tokens: &Tokens<'_>, out: &mut Collector<'_>) -> Result<()> {
    // What each open brace belongs to: the name to show, and whether functions in it are methods.
    let mut open: Vec<Option<(&str, bool)>> = Vec::new();
    let mut coming = None;
    for at in 0..tokens.list.len() {
        out.check(at)?;
        match tokens.get(at) {
            "{" => {
                open.push(coming.take());
                continue;
            }
            "}" => {
                open.pop();
                continue;
            }
            ";" => {
                coming = None;
                continue;
            }
            _ => {}
        }
        if !tokens.is_word(at) || matches!(tokens.before(at), "." | "$" | "::") {
            continue;
        }
        let inside = open.iter().rev().take(MAX_LOOK).find_map(|owner| *owner);
        let kind = match tokens.get(at) {
            "impl" if starts_item(tokens.before(at)) => {
                coming = implemented(tokens, at + 1).map(|name| (name, true));
                continue;
            }
            "fn" if open
                .last()
                .is_some_and(|owner| matches!(owner, Some((_, true)))) =>
            {
                Kind::Method
            }
            "fn" => Kind::Function,
            "struct" => Kind::Struct,
            "enum" => Kind::Enum,
            // Not reserved: it can be the name of a function.
            "union" if matches!(tokens.get(at + 2), "{" | "<" | "where") => Kind::Union,
            "trait" => Kind::Trait,
            "type" => Kind::Type,
            "mod" => Kind::Module,
            // Not `*const T` and `<const N: usize>`.
            "const" if !matches!(tokens.before(at), "*" | "<" | ",") => Kind::Constant,
            "static" => Kind::Variable,
            "macro_rules" if tokens.get(at + 1) == "!" => Kind::Macro,
            _ => continue,
        };
        let name = match (kind, tokens.get(at + 1)) {
            (Kind::Macro, _) | (Kind::Variable, "mut") => at + 2,
            // `const fn`, `const unsafe fn` and `const { }` are something else.
            (Kind::Constant, _) if tokens.get(at + 2) != ":" => continue,
            _ => at + 1,
        };
        if !tokens.is_word(name) || matches!(tokens.get(name), "_" | "for") {
            continue;
        }
        out.define(tokens, name, kind, inside.map(|(name, _)| name));
        coming = match kind {
            Kind::Trait => Some((tokens.get(name), true)),
            Kind::Module | Kind::Function | Kind::Method => Some((tokens.get(name), false)),
            _ => None,
        };
    }
    Ok(())
}

/// Deeper nesting has no name to show.
const MAX_LOOK: usize = 64;

/// `impl` also stands in types, as in `fn f() -> impl Copy`.
fn starts_item(before: &str) -> bool {
    matches!(before, "" | "{" | "}" | ";" | "]" | "unsafe" | "default")
}

/// The type in `impl<T> Trait<T> for Type<T> where ...`.
fn implemented<'a>(tokens: &Tokens<'a>, at: usize) -> Option<&'a str> {
    let mut at = tokens.after_angles(at)?;
    let mut name = None;
    for _ in 0..200 {
        match tokens.get(at) {
            "{" | "where" => return name,
            "" | ";" => return None,
            "for" => name = None,
            "<" => {
                at = tokens.after_angles(at)?;
                continue;
            }
            "dyn" | "mut" | "const" => {}
            word if tokens.is_word(at) => name = Some(word),
            _ => {}
        }
        at = tokens.next(at);
    }
    None
}
