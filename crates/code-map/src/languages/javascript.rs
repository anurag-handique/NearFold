//! JavaScript and TypeScript, with or without markup (JSX).

use crate::Kind;
use crate::outline::Collector;
use crate::tokens::{RawComment, Reader, Result, TokenKind, Tokens};

/// What surrounds the current place. Kept in a list, so that deep nesting costs no stack.
enum Mode {
    /// Code, with the number of open braces.
    Code(usize),
    /// Between backticks.
    Template,
    /// Between `<` and `>`. `closing` for `</name>`; `angles` counts `<` of types inside.
    Tag { closing: bool, angles: usize },
    /// Between `<name>` and `</name>`.
    Markup,
}

pub fn read(reader: &mut Reader<'_>, markup: bool) -> Result<()> {
    if reader.text.starts_with('\u{feff}') {
        reader.at = 3;
    }
    if reader.follows("#!") {
        reader.skip_line();
    }
    let mut modes = vec![Mode::Code(0)];
    while !reader.is_at_end() {
        reader.check()?;
        match modes.last_mut().expect("the first mode is never removed") {
            Mode::Code(depth) => {
                let change = code(reader, depth, markup);
                match change {
                    Change::None => {}
                    // The outermost code never ends, whatever brackets the file has.
                    Change::End if modes.len() == 1 => {}
                    Change::End => {
                        modes.pop();
                    }
                    Change::Into(mode) => modes.push(mode),
                }
            }
            Mode::Template => match reader.byte(0) {
                b'\\' => reader.skip_escaped(),
                b'`' => {
                    let start = reader.at;
                    reader.at += 1;
                    reader.push(TokenKind::Text, start);
                    modes.pop();
                }
                b'$' if reader.byte(1) == b'{' => {
                    reader.at += 1;
                    reader.sign(&[]);
                    modes.push(Mode::Code(0));
                }
                _ => reader.at += 1,
            },
            Mode::Tag { closing, angles } => match reader.byte(0) {
                b'"' | b'\'' => {
                    let quote = if reader.byte(0) == b'"' { "\"" } else { "'" };
                    reader.at += 1;
                    reader.skip_past(quote);
                }
                b'{' => {
                    reader.sign(&[]);
                    modes.push(Mode::Code(0));
                }
                b'/' if reader.byte(1) == b'*' => block_comment(reader),
                b'/' if reader.byte(1) == b'/' => reader.line_comment(),
                b'<' => {
                    *angles += 1;
                    reader.at += 1;
                }
                // An arrow function's `=>` can only be inside braces.
                b'>' if *angles > 0 => {
                    *angles -= 1;
                    reader.at += 1;
                }
                b'/' if reader.byte(1) == b'>' => {
                    reader.at += 1;
                    end_element(reader, &mut modes);
                }
                b'>' if *closing => end_element(reader, &mut modes),
                b'>' => {
                    reader.at += 1;
                    *modes.last_mut().expect("this mode") = Mode::Markup;
                }
                _ => reader.at += 1,
            },
            Mode::Markup => match reader.byte(0) {
                b'{' => {
                    reader.sign(&[]);
                    modes.push(Mode::Code(0));
                }
                b'<' if reader.byte(1) == b'/' => {
                    reader.at += 2;
                    *modes.last_mut().expect("this mode") = Mode::Tag {
                        closing: true,
                        angles: 0,
                    };
                }
                b'<' => {
                    reader.at += 1;
                    modes.push(Mode::Tag {
                        closing: false,
                        angles: 0,
                    });
                }
                _ => reader.at += 1,
            },
        }
    }
    reader.unfinished |= modes.len() > 1;
    Ok(())
}

/// At the `>` that ends it. To the code around it, the whole element is one value.
fn end_element(reader: &mut Reader<'_>, modes: &mut Vec<Mode>) {
    let start = reader.at;
    reader.at += 1;
    modes.pop();
    reader.push(TokenKind::Text, start);
}

enum Change {
    None,
    End,
    Into(Mode),
}

fn code(reader: &mut Reader<'_>, depth: &mut usize, markup: bool) -> Change {
    let start = reader.at;
    match reader.byte(0) {
        b'/' if reader.byte(1) == b'/' => reader.line_comment(),
        b'/' if reader.byte(1) == b'*' => block_comment(reader),
        b'/' if expects_value(reader) && pattern(reader) => reader.push(TokenKind::Text, start),
        quote @ (b'"' | b'\'') => {
            reader.at += 1;
            // Ends with the line at the latest, so that a mistake stays small.
            while !reader.is_at_end() && !matches!(reader.byte(0), b'\n' | b'\r') {
                match reader.byte(0) {
                    b'\\' => reader.skip_escaped(),
                    byte => {
                        reader.at += 1;
                        if byte == quote {
                            break;
                        }
                    }
                }
            }
            reader.push(TokenKind::Text, start);
        }
        b'`' => {
            reader.at += 1;
            reader.push(TokenKind::Text, start);
            return Change::Into(Mode::Template);
        }
        b'{' => {
            *depth += 1;
            reader.sign(&[]);
        }
        b'}' => {
            reader.sign(&[]);
            match depth.checked_sub(1) {
                Some(less) => *depth = less,
                None => return Change::End,
            }
        }
        b'<' if markup && expects_value(reader) && starts_markup(reader) => {
            reader.at += 1;
            return Change::Into(Mode::Tag {
                closing: false,
                angles: 0,
            });
        }
        b'0'..=b'9' => reader.number(),
        byte if byte.is_ascii_whitespace() => reader.at += 1,
        _ => {
            // `#` starts a private name, `@` stands alone.
            if !reader.word(b"$#") {
                reader.sign(&["===", "!==", "=>", "==", "!=", "<=", ">=", "?.", "++", "--"]);
            }
        }
    }
    Change::None
}

fn block_comment(reader: &mut Reader<'_>) {
    let start = reader.at;
    reader.at += 2;
    reader.skip_past("*/");
    reader.comments.push(RawComment {
        start,
        end: reader.at,
    });
}

/// Whether a value comes next. After a value, `/` divides and `<` compares.
fn expects_value(reader: &Reader<'_>) -> bool {
    let Some(token) = reader.tokens.last() else {
        return true;
    };
    let last = reader.last();
    match token.kind {
        TokenKind::Text | TokenKind::Number | TokenKind::Line => false,
        TokenKind::Word => matches!(
            last,
            "return"
                | "typeof"
                | "case"
                | "in"
                | "of"
                | "delete"
                | "void"
                | "throw"
                | "new"
                | "else"
                | "do"
                | "instanceof"
                | "yield"
                | "await"
                | "default"
                | "extends"
        ),
        TokenKind::Sign => !matches!(last, ")" | "]" | "}" | "++" | "--"),
    }
}

/// A pattern such as `/a[/]b/g`. It has to end on its line, otherwise this is a division.
fn pattern(reader: &mut Reader<'_>) -> bool {
    // Once none was found up to the end of a line, the rest of that line is not searched again.
    if reader.at < reader.no_pattern_before {
        return false;
    }
    let bytes = reader.text.as_bytes();
    let mut at = reader.at + 1;
    let mut in_set = false;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\n' | b'\r' => break,
            b'\\' => at += 1,
            b'[' => in_set = true,
            b']' => in_set = false,
            b'/' if !in_set => {
                reader.at = at + 1;
                while reader.byte(0).is_ascii_alphabetic() {
                    reader.at += 1;
                }
                return true;
            }
            _ => {}
        }
        at += 1;
    }
    reader.no_pattern_before = at;
    false
}

/// `<name` or `<>`, but not the start of a generic function: `<T,>(a: T)` or `<T extends X>(a: T)`.
fn starts_markup(reader: &Reader<'_>) -> bool {
    let rest = &reader.text[reader.at + 1..];
    if rest.starts_with('>') {
        return true;
    }
    if !rest.starts_with(|letter: char| letter.is_alphabetic() || matches!(letter, '_' | '$')) {
        return false;
    }
    let end = rest.find(|letter: char| {
        !(letter.is_alphanumeric() || matches!(letter, '_' | '$' | '.' | '-' | ':'))
    });
    let after = rest[end.unwrap_or(rest.len())..].trim_start();
    let generic = after.starts_with(',') || after.starts_with("extends ") || after.starts_with('=');
    !generic
}

/// What an open bracket belongs to.
#[derive(Clone, Copy)]
enum Around<'a> {
    Class(&'a str),
    Namespace(&'a str),
    Function(&'a str),
    /// A round bracket, an object, a loop and so on.
    Other,
}

/// Deeper nesting has no name to show.
const MAX_LOOK: usize = 64;

pub fn define(tokens: &Tokens<'_>, out: &mut Collector<'_>) -> Result<()> {
    let mut open: Vec<Around<'_>> = Vec::new();
    // The brace that will open the body of what was just named.
    let mut coming: Option<(usize, Around<'_>)> = None;
    for at in 0..tokens.list.len() {
        out.check(at)?;
        let word = tokens.get(at);
        match word {
            "(" | "[" | "{" => {
                let owner = coming.filter(|&(brace, _)| brace == at);
                if owner.is_some() {
                    coming = None;
                }
                open.push(owner.map_or(Around::Other, |(_, owner)| owner));
                continue;
            }
            ")" | "]" | "}" => {
                open.pop();
                continue;
            }
            _ => {}
        }
        let before = tokens.before(at);
        // `module.exports.name` is the only one that matters after a dot.
        let of_module = word == "exports" && at >= 2 && tokens.get(at - 2) == "module";
        if !tokens.is_word(at) || matches!(before, "." | "?.") && !of_module {
            continue;
        }
        let inside = open
            .iter()
            .rev()
            .take(MAX_LOOK)
            .find_map(|around| match *around {
                Around::Class(name) | Around::Namespace(name) | Around::Function(name) => {
                    Some(name)
                }
                Around::Other => None,
            });
        if let Some(&Around::Class(_)) = open.last() {
            if let Some((brackets, arrow)) = member(tokens, at) {
                out.define(tokens, at, Kind::Method, inside);
                coming = body(tokens, brackets, arrow).map(|brace| (brace, Around::Function(word)));
            }
            continue;
        }
        let next = at + 1;
        // `{ type: 1 }` and `type = 1` use these words as names.
        let named = tokens.is_word(next);
        match word {
            "function" => {
                let name = if tokens.get(next) == "*" {
                    at + 2
                } else {
                    next
                };
                if tokens.is_word(name) {
                    out.define(tokens, name, Kind::Function, inside);
                    coming = tokens
                        .after_angles(name + 1)
                        .and_then(|brackets| body(tokens, brackets, false))
                        .map(|brace| (brace, Around::Function(tokens.get(name))));
                }
            }
            "class" => {
                let has_name = named && !matches!(tokens.get(next), "extends" | "implements");
                // `const Name = class { }`
                let assigned = before == "=" && at >= 2 && tokens.is_word(at - 2);
                let name = match (has_name, assigned) {
                    (true, _) => tokens.get(next),
                    (false, true) => tokens.get(at - 2),
                    (false, false) => "",
                };
                if has_name {
                    out.define(tokens, next, Kind::Struct, inside);
                }
                coming = brace_after(tokens, next).map(|brace| (brace, Around::Class(name)));
            }
            "interface" if named && matches!(tokens.get(at + 2), "{" | "<" | "extends") => {
                out.define(tokens, next, Kind::Trait, inside);
            }
            "enum" if named && tokens.get(at + 2) == "{" => {
                out.define(tokens, next, Kind::Enum, inside);
            }
            "type" if named && matches!(tokens.get(at + 2), "=" | "<") => {
                out.define(tokens, next, Kind::Type, inside);
            }
            "namespace" | "module" if named && matches!(tokens.get(at + 2), "{" | ".") => {
                out.define(tokens, next, Kind::Module, inside);
                coming = brace_after(tokens, next)
                    .map(|brace| (brace, Around::Namespace(tokens.get(next))));
            }
            "const" | "let" | "var" if named && tokens.get(next) != "enum" => {
                let value = value(tokens, at + 2);
                let function = value.and_then(|value| function(tokens, value));
                let outside = open.len() <= MAX_LOOK
                    && open
                        .iter()
                        .all(|around| matches!(around, Around::Namespace(_)));
                if let Some(brace) = function {
                    out.define(tokens, next, Kind::Function, inside);
                    coming = brace.map(|brace| (brace, Around::Function(tokens.get(next))));
                } else if outside {
                    out.define(tokens, next, Kind::Variable, inside);
                }
            }
            // The older way to share something with other files.
            "exports"
                if tokens.get(next) == "."
                    && tokens.is_word(at + 2)
                    && tokens.get(at + 3) == "="
                    && !open
                        .iter()
                        .take(MAX_LOOK)
                        .any(|around| matches!(around, Around::Function(_))) =>
            {
                let kind = match function(tokens, at + 4) {
                    Some(_) => Kind::Function,
                    None => Kind::Variable,
                };
                out.define(tokens, at + 2, kind, inside);
            }
            _ => {}
        }
    }
    Ok(())
}

/// At a possible name directly in a class. Returns where its round brackets start, if it is a method or
/// a field that holds a function, and whether it is such a field.
fn member(tokens: &Tokens<'_>, at: usize) -> Option<(usize, bool)> {
    if matches!(
        tokens.get(at),
        "constructor" | "if" | "for" | "while" | "switch" | "return" | "new"
    ) {
        return None;
    }
    let before = at.checked_sub(1).map(|before| tokens.list[before]);
    let line_break = before.is_some_and(|before| {
        tokens.text[before.end as usize..tokens.list[at].start as usize].contains(['\n', '\r'])
    });
    let starts = line_break
        && !matches!(
            tokens.before(at),
            "=" | ":" | "|" | "&" | "?" | "=>" | "+" | ","
        )
        || matches!(
            tokens.before(at),
            "{" | "}"
                | ";"
                | "*"
                | "public"
                | "private"
                | "protected"
                | "static"
                | "async"
                | "get"
                | "set"
                | "readonly"
                | "override"
                | "abstract"
                | "accessor"
                | "declare"
                | ")"
        );
    if !starts {
        return None;
    }
    let after = at + 1 + usize::from(matches!(tokens.get(at + 1), "?" | "!"));
    if matches!(tokens.get(after), "(" | "<") {
        return tokens
            .after_angles(after)
            .filter(|&after| tokens.get(after) == "(")
            .map(|after| (after, false));
    }
    if !matches!(tokens.get(after), "=" | ":") {
        return None;
    }
    let value = value(tokens, after)?;
    function(tokens, value)?;
    let value = value + usize::from(tokens.get(value) == "async");
    Some((tokens.after_angles(value)?, true))
}

/// After a name: where its value starts, past a type if there is one.
fn value(tokens: &Tokens<'_>, mut at: usize) -> Option<usize> {
    for _ in 0..200 {
        match tokens.get(at) {
            "=" => return Some(at + 1),
            "" | ";" | "," | ")" | "}" => return None,
            "<" => at = tokens.after_angles(at)?,
            _ => at = tokens.next(at),
        }
    }
    None
}

/// Whether a value is a function, and the brace of its body if it has one.
fn function(tokens: &Tokens<'_>, mut at: usize) -> Option<Option<usize>> {
    if tokens.get(at) == "async" && tokens.get(at + 1) != "=>" {
        at += 1;
    }
    if tokens.get(at) == "function" {
        let brace = brace_after(tokens, at + 1);
        // `function () { ... }()` is the result of a call.
        let called = brace.is_some_and(|brace| matches!(tokens.get(tokens.next(brace)), "(" | "."));
        return (!called).then_some(brace);
    }
    if tokens.is_word(at) && tokens.get(at + 1) == "=>" {
        return Some(Some(at + 2).filter(|&brace| tokens.get(brace) == "{"));
    }
    let brackets = tokens
        .after_angles(at)
        .filter(|&at| tokens.get(at) == "(")?;
    let after = tokens.partner(brackets)? + 1;
    match tokens.get(after) {
        "=>" => {}
        // The type of the result. A value can also be followed by `:`, but not where one starts.
        ":" => {}
        _ => return None,
    }
    Some(body(tokens, brackets, true))
}

/// The brace after the round brackets at `at` and the type of the result.
fn body(tokens: &Tokens<'_>, at: usize, arrow: bool) -> Option<usize> {
    let mut at = tokens.partner(at)? + 1;
    let typed = tokens.get(at) == ":";
    if typed {
        at += 1;
    }
    let mut type_starts = typed;
    for _ in 0..200 {
        match tokens.get(at) {
            // In a type, a brace can be an object: `f(): { a: string } { ... }`.
            "{" if !type_starts && !arrow => return Some(at),
            "" | ";" | "}" | ")" | "," => return None,
            "<" => {
                at = tokens.after_angles(at)?;
                type_starts = false;
                continue;
            }
            "=>" if arrow && tokens.get(at + 1) == "{" => return Some(at + 1),
            "=>" if !typed => return None,
            sign => type_starts = matches!(sign, "|" | "&" | "=>" | "is" | "extends" | "?" | ":"),
        }
        at = tokens.next(at);
    }
    None
}

/// The first brace, past types in angle brackets.
fn brace_after(tokens: &Tokens<'_>, mut at: usize) -> Option<usize> {
    for _ in 0..200 {
        at = tokens.after_angles(at)?;
        match tokens.get(at) {
            "{" => return Some(at),
            "" | ";" | "}" => return None,
            "<" => {}
            _ => at = tokens.next(at),
        }
    }
    None
}
