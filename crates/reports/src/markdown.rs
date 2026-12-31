use crate::{Block, Report, blocks, clean};

pub(crate) fn write(report: &Report) -> String {
    let mut out = String::new();
    let mut in_list = false;
    for block in blocks(report) {
        let bullet = matches!(block, Block::Bullet(_));
        if in_list && !bullet {
            out.push('\n');
        }
        in_list = bullet;
        match block {
            Block::Title(text) => out.push_str(&format!("# {}\n\n", line(&text))),
            Block::Heading(text) => out.push_str(&format!("## {text}\n\n")),
            Block::Text(text) => out.push_str(&format!("{}\n\n", line(&text))),
            Block::Bullet(text) => out.push_str(&format!("- {}\n", line(&text))),
            Block::Table(head, rows) => {
                out.push_str(&format!("| {} |\n", head.join(" | ")));
                out.push_str("| --- | --- | ---: | --- |\n");
                for row in rows {
                    let cells: Vec<String> = row.iter().map(|cell| line(cell)).collect();
                    out.push_str(&format!("| {} |\n", cells.join(" | ")));
                }
                out.push('\n');
            }
        }
    }
    out
}

/// Names, notes and text from documents are shown as they are: none of it becomes a link, a picture, a
/// heading or HTML. It is put on one line.
fn line(text: &str) -> String {
    let text = clean(text);
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(joined.len());
    for (place, sign) in joined.char_indices() {
        match sign {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\\' | '`' | '*' | '_' | '[' | ']' | '|' | '~' => {
                out.push('\\');
                out.push(sign);
            }
            // These start a heading or a list only at the front of a line.
            '#' | '-' | '+' | '=' if place == 0 => {
                out.push('\\');
                out.push(sign);
            }
            // So does a number with a dot or a bracket.
            '.' | ')'
                if place > 0
                    && joined[..place].bytes().all(|b| b.is_ascii_digit())
                    && matches!(joined.as_bytes().get(place + 1), None | Some(b' ')) =>
            {
                out.push('\\');
                out.push(sign);
            }
            // Without these, a web address is not turned into a link.
            ':' if joined[place..].starts_with("://") => out.push_str("&#58;"),
            '.' if joined[..place].ends_with("www") => out.push_str("&#46;"),
            _ => out.push(sign),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_text() {
        assert_eq!(
            line("![x](http://a) <b>\n# no"),
            "!\\[x\\](http&#58;//a) &lt;b&gt; # no"
        );
        assert_eq!(line("# one | two"), "\\# one \\| two");
        assert_eq!(line("12. march"), "12\\. march");
        assert_eq!(line("2.0 KB"), "2.0 KB");
        assert_eq!(line("www.example.org\u{202e}"), "www&#46;example.org");
    }
}
