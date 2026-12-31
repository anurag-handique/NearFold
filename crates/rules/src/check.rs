//! What a rule must be like before it may be kept, whoever wrote it.

use crate::{Action, Condition, Folder, Root, Rule};

const NAME: usize = 100;
const CONDITIONS: usize = 20;
const WORDS: usize = 50;
const WORD: usize = 100;
const PATH: usize = 1000;
const PART: usize = 200;

/// Names that Windows keeps for devices, with any type after them.
const DEVICES: &[&str] = &["con", "prn", "aux", "nul", "conin$", "conout$"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Problem {
    /// Empty, too long, or with characters that cannot be shown.
    Name,
    TooManyConditions,
    /// There are already as many rules as Nearfold keeps.
    TooManyRules,
    /// An empty, too long or unreadable word, or too many or none of them.
    Words,
    /// Not a plain file type such as "pdf".
    Type,
    /// No file can be larger than one size and smaller than the other.
    Sizes,
    /// The folder to look in, or the one to move to, is not in an approved folder.
    NotApproved,
    /// A path that leaves its folder or that a system would not accept.
    Path,
    /// Files would go where they already are.
    SameFolder,
    /// The two folders are on different drives, or this could not be found out.
    OtherDrive,
    /// The new name has no {name}, has it twice, changes nothing, or has something else in braces.
    NewName,
}

/// Every problem once. Empty means that the rule may be kept.
pub fn check(rule: &Rule, roots: &[Root]) -> Vec<Problem> {
    let mut problems = Vec::new();
    let mut found = |bad: bool, problem| {
        if bad && !problems.contains(&problem) {
            problems.push(problem);
        }
    };
    found(!is_plain(&rule.name, NAME), Problem::Name);
    found(
        rule.conditions.len() > CONDITIONS,
        Problem::TooManyConditions,
    );
    let (mut above, mut under) = (None, None);
    for condition in rule.conditions.iter().take(CONDITIONS) {
        match condition {
            Condition::Type(types) => {
                found(types.is_empty() || types.len() > WORDS, Problem::Words);
                found(!types.iter().all(|one| is_type(one)), Problem::Type);
            }
            Condition::NameContains(words) | Condition::TextContains(words) => found(
                words.is_empty()
                    || words.len() > WORDS
                    || !words.iter().all(|word| is_plain(word, WORD)),
                Problem::Words,
            ),
            Condition::LargerThan(size) => above = above.max(Some(*size)),
            Condition::SmallerThan(size) => {
                under = Some(under.map_or(*size, |other: u64| other.min(*size)));
            }
        }
    }
    // Something must fit in between.
    let least = above.map_or(Some(0), |size| size.checked_add(1));
    found(
        least.is_none() || under.is_some_and(|under| least.is_some_and(|least| least >= under)),
        Problem::Sizes,
    );

    let root = |folder: &Folder| roots.iter().find(|root| root.id == folder.root);
    found(root(&rule.folder).is_none(), Problem::NotApproved);
    found(!is_path(&rule.folder.path), Problem::Path);
    match &rule.then {
        Action::SuggestMove(to) => {
            found(root(to).is_none(), Problem::NotApproved);
            // Filled in with an ordinary day, it must be an ordinary path.
            let filled = to.path.replace("{year}", "2026").replace("{month}", "12");
            found(
                filled.contains(['{', '}']) || !is_path(&filled),
                Problem::Path,
            );
            found(
                to.root == rule.folder.root
                    && crate::key(&to.path) == crate::key(&rule.folder.path),
                Problem::SameFolder,
            );
            if to.root != rule.folder.root
                && let (Some(from), Some(to)) = (root(&rule.folder), root(to))
            {
                found(
                    from.volume.is_none() || from.volume != to.volume,
                    Problem::OtherDrive,
                );
            }
        }
        Action::SuggestRename(template) => {
            let filled = template
                .replacen("{name}", "a", 1)
                .replace("{year}", "2026")
                .replace("{month}", "12")
                .replace("{day}", "31");
            found(
                !template.contains("{name}")
                    || template.trim() == "{name}"
                    || filled.contains(['{', '}'])
                    // The type comes after it, so a dot at the end would do no harm, but nothing asks for it.
                    || !is_part(&filled),
                Problem::NewName,
            );
        }
        Action::Tell => {}
    }
    problems
}

/// Text that is shown as it is: no line ends, and nothing that reverses the reading direction, which can
/// make a name look like another one.
fn is_plain(text: &str, longest: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= longest && !text.chars().any(is_hidden_sign)
}

fn is_hidden_sign(sign: char) -> bool {
    sign.is_control()
        || matches!(sign, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

fn is_type(text: &str) -> bool {
    (1..=20).contains(&text.len())
        && text
            .bytes()
            .all(|one| one.is_ascii_alphanumeric() || b"_-+".contains(&one))
}

fn is_path(path: &str) -> bool {
    path.is_empty() || path.len() <= PATH && path.split('/').all(is_part)
}

/// One name of a folder or file that Windows and Linux both accept, so that rules mean the same on both.
pub(crate) fn is_part(part: &str) -> bool {
    let first = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_lowercase();
    let port = first
        .strip_prefix("com")
        .or_else(|| first.strip_prefix("lpt"))
        .is_some_and(|rest| rest.chars().count() == 1 && rest.chars().all(char::is_numeric));
    // This also refuses "", "." and "..".
    !part.is_empty()
        && part.chars().count() <= PART
        && !part.ends_with(['.', ' '])
        && !part.starts_with(' ')
        && !part.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !part.chars().any(is_hidden_sign)
        && !DEVICES.contains(&first.as_str())
        && !port
}
