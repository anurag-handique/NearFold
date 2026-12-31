/// Characters that are invisible or change the reading order. In code they can make a line look like
/// something else than it is.
fn is_hidden(letter: char) -> bool {
    letter.is_control()
        || matches!(letter,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')
}

/// Text for the screen, at most `most` letters and then "…". Lines stay lines.
pub fn shown(lines: impl Iterator<Item = impl AsRef<str>>, most: usize) -> String {
    let mut out = String::new();
    let mut left = most;
    for line in lines {
        let line = line.as_ref().trim();
        // No empty lines at the start.
        if line.is_empty() && out.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        for letter in line.chars() {
            if left == 0 {
                out.truncate(out.trim_end().len());
                out.push('…');
                return out;
            }
            if letter == '\t' {
                out.push(' ');
            } else if !is_hidden(letter) {
                out.push(letter);
            } else {
                continue;
            }
            left -= 1;
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Where each line starts. Lines end as in most editors: with `\n`, `\r\n` or a single `\r`.
pub struct Lines(Vec<u32>);

impl Lines {
    pub fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let ends = bytes.iter().enumerate().filter(|&(at, &byte)| {
            byte == b'\n' || byte == b'\r' && bytes.get(at + 1) != Some(&b'\n')
        });
        Self(
            std::iter::once(0)
                .chain(ends.map(|(at, _)| at as u32 + 1))
                .collect(),
        )
    }

    /// Counted from 1.
    pub fn at(&self, place: usize) -> u32 {
        self.0.partition_point(|&start| start as usize <= place) as u32
    }

    /// The start of the line that holds `place`.
    pub fn start(&self, place: usize) -> usize {
        self.0[self.at(place) as usize - 1] as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_counted_as_in_an_editor() {
        let lines = Lines::new("a\nb\r\nc\rd");
        let found: Vec<_> = [0, 1, 2, 5, 7].map(|at| lines.at(at)).to_vec();
        assert_eq!(found, [1, 1, 2, 3, 4]);
        assert_eq!(lines.start(3), 2);
        assert_eq!(Lines::new("").at(0), 1);
    }

    #[test]
    fn hidden_letters_are_left_out() {
        let lines = ["", " a\u{202e}b\t ", "", "c\u{0}", ""];
        assert_eq!(shown(lines.iter(), 99), "ab\n\nc");
        assert_eq!(shown(["abcdef"].iter(), 3), "abc…");
    }
}
