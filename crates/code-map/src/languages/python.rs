use crate::Kind;
use crate::outline::Collector;
use crate::tokens::{Reader, Result, TokenKind, Tokens};
use std::collections::HashSet;

pub fn read(reader: &mut Reader<'_>) -> Result<()> {
    if reader.text.starts_with('\u{feff}') {
        reader.at = 3;
    }
    if reader.follows("#!") {
        reader.skip_line();
    }
    // Inside brackets a new line does not end the statement.
    let mut depth = 0_usize;
    while !reader.is_at_end() {
        reader.check()?;
        match reader.byte(0) {
            b'#' => reader.line_comment(),
            b'"' | b'\'' => text(reader, reader.at),
            b'0'..=b'9' => reader.number(),
            b'\\' => reader.skip_escaped(),
            byte @ (b'\n' | b'\r') => {
                let start = reader.at;
                reader.at += 1;
                if depth == 0 && !(byte == b'\r' && reader.byte(0) == b'\n') {
                    reader.push(TokenKind::Line, start);
                }
            }
            byte if byte.is_ascii_whitespace() => reader.at += 1,
            byte => {
                let start = reader.at;
                if reader.word(&[]) {
                    // `r"..."`, `f'...'` and up to two letters more.
                    if matches!(reader.byte(0), b'"' | b'\'')
                        && reader.at - start <= 2
                        && is_prefix(&reader.text[start..reader.at])
                    {
                        reader.tokens.pop();
                        text(reader, start);
                    }
                    continue;
                }
                match byte {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                reader.sign(&["==", "->", ":="]);
            }
        }
    }
    Ok(())
}

fn is_prefix(word: &str) -> bool {
    word.bytes()
        .all(|letter| b"rbuft".contains(&letter.to_ascii_lowercase()))
}

/// From the opening quotes. `start` is where the letters before them start.
fn text(reader: &mut Reader<'_>, start: usize) {
    let quote = reader.byte(0);
    let long = reader.byte(1) == quote && reader.byte(2) == quote;
    reader.at += if long { 3 } else { 1 };
    loop {
        let byte = reader.byte(0);
        if reader.is_at_end() {
            reader.unfinished = true;
            break;
        } else if byte == b'\\' {
            reader.skip_escaped();
        } else if !long && matches!(byte, b'\n' | b'\r') {
            break;
        } else if byte != quote {
            reader.at += 1;
        } else if !long {
            reader.at += 1;
            break;
        } else if reader.byte(1) == quote && reader.byte(2) == quote {
            reader.at += 3;
            break;
        } else {
            reader.at += 1;
        }
    }
    reader.push(TokenKind::Text, start);
}

/// What stands between the quotes.
pub fn inside_quotes(text: &str) -> &str {
    let text = text.trim_start_matches(|letter: char| letter.is_ascii_alphabetic());
    for quote in ["\"\"\"", "'''", "\"", "'"] {
        if let Some(inside) = text.strip_prefix(quote) {
            return inside.strip_suffix(quote).unwrap_or(inside);
        }
    }
    text
}

pub fn define(tokens: &Tokens<'_>, out: &mut Collector<'_>) -> Result<()> {
    // The definitions around this line: how far they are indented, their name and whether it is a class.
    let mut around: Vec<(usize, &str, bool)> = Vec::new();
    let mut known = HashSet::new();
    // At the start of the file and of every definition, a text is documentation.
    let mut expects_text = true;
    let mut at = 0;
    while at < tokens.list.len() {
        out.check(at)?;
        let token = tokens.list[at];
        if token.kind == TokenKind::Line {
            at += 1;
            continue;
        }
        // The first token of a statement.
        let start = token.start as usize;
        let indent = indent(tokens.text, start);
        while around.last().is_some_and(|&(outer, ..)| outer >= indent) {
            around.pop();
        }
        if token.kind == TokenKind::Text && expects_text {
            out.docstring(tokens, at);
        }
        expects_text = false;
        let inside = around.last().map(|&(_, name, _)| name);
        let in_class = around.last().is_some_and(|&(.., class)| class);
        let word = if tokens.get(at) == "async" {
            at + 1
        } else {
            at
        };
        let name = word + 1;
        let kind = match tokens.get(word) {
            "def" if in_class => Some(Kind::Method),
            "def" => Some(Kind::Function),
            "class" => Some(Kind::Struct),
            // Only a keyword in this place: `type X = int`.
            "type" if matches!(tokens.get(at + 2), "=" | "[") => Some(Kind::Type),
            _ => None,
        };
        if let Some(kind) = kind.filter(|_| tokens.is_word(name)) {
            out.define(tokens, name, kind, inside);
            if kind != Kind::Type {
                around.push((indent, tokens.get(name), kind == Kind::Struct));
                expects_text = true;
            }
        } else if indent == 0
            && tokens.is_word(at)
            && matches!(tokens.get(at + 1), "=" | ":")
            && !is_keyword(tokens.get(at))
            // The first time only: later ones change the value.
            && known.insert(tokens.get(at))
        {
            out.define(tokens, at, Kind::Variable, None);
        }
        // To the end of the statement. After `def f(): "text"` the text is on the same line.
        let mut same_line = None;
        while let Some(token) = tokens.list.get(at)
            && token.kind != TokenKind::Line
        {
            if expects_text && tokens.get(at) == ":" && same_line.is_none() {
                same_line = Some(at + 1);
            }
            at = tokens.next(at);
        }
        if let Some(number) = same_line
            && number < at
        {
            if tokens.list[number].kind == TokenKind::Text {
                out.docstring(tokens, number);
            }
            expects_text = false;
        }
    }
    Ok(())
}

/// `else:` and the like look like a name with a type.
fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "else" | "try" | "finally" | "except" | "lambda" | "match" | "case"
    )
}

fn indent(text: &str, at: usize) -> usize {
    let line = text[..at].rfind(['\n', '\r']).map_or(0, |end| end + 1);
    // Python counts a tab as going on to the next multiple of eight.
    text[line..at].bytes().fold(0, |width, byte| match byte {
        b'\t' => (width / 8 + 1) * 8,
        b' ' => width + 1,
        _ => width,
    })
}
