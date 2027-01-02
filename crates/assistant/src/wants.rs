//! What a person wants done, read by fixed rules and so at once: "can you move the .env to a new folder named ENV?".
//!
//! Speech has false starts, repeated words and dots that stick to the word before. [`tidy`] takes those away, and
//! [`want`] reads what is left. It only understands. The app looks for the files, shows a preview and waits for the
//! person, as with a model's [`Proposal`](crate::Proposal).
//!
//! [`beyond`] answers what Neofile cannot do. Without it, "can you delete my photos?" would be looked up in documents.

use crate::text::words as plain_words;

/// What the person wants to have changed.
#[derive(Clone, PartialEq, Eq)]
pub enum Want {
    /// Without a folder, the person did not say which.
    Move {
        files: Which,
        folder: Option<Folder>,
    },
    /// The new name as it was said, perhaps without its type.
    Rename { file: Which, name: String },
}

/// The files that a request names.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Which {
    /// The person's words for them. Empty for "it", or for all files of a folder.
    pub words: String,
    /// Every file that fits is meant.
    pub all: bool,
    /// The folder they are in, if that was said.
    pub from: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    /// The person wants it to be made.
    pub new: bool,
}

const MOVE: &[&str] = &[
    "move", "shift", "transfer", "put", "place", "relocate", "moved",
];
const MAKE: &[&str] = &["create", "make", "add"];
const FOLDER: &[&str] = &["folder", "directory"];
const INTO: &[&str] = &["to", "into"];
const IN: &[&str] = &["in", "inside", "under"];
const ARTICLES: &[&str] = &[
    "the", "a", "an", "my", "this", "that", "these", "those", "our", "some",
];
const ALL: &[&str] = &["all", "every", "each"];
const FILE: &[&str] = &["file", "files", "document", "documents"];
/// Said before the request.
const BEFORE: &[&str] = &[
    "can", "could", "will", "would", "you", "please", "hey", "hi", "hello", "ok", "okay", "so",
    "now", "just", "then", "and", "neofile", "i", "want", "to", "need", "like", "kindly", "also",
    "now", "thanks", "great", "perfect", "nice", "yes",
];
/// "How can you move a file?" asks for no change.
const ASKS: &[&str] = &[
    "how", "why", "what", "when", "who", "where", "which", "did", "does", "don't", "dont", "not",
    "never",
];
const FILLERS: &[&str] = &["um", "uh", "uhm", "umm", "erm", "hmm", "ah"];
/// Said between "folder" and its name.
const NAMED: &[&str] = &[
    "and", "then", "name", "named", "naming", "call", "called", "it", "them", "as", "with", "the",
    "titled", "label", "labelled", "labeled", "of", "is", "should", "be",
];
const LAST: &[&str] = &["please", "now", "thanks", "for", "me"];
const THIS: &[&str] = &["it", "them", "there", "here", "somewhere", "one"];

/// The word without marks around it, in small letters. The dot of ".env" goes too.
fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

fn is(word: &str, list: &[&str]) -> bool {
    list.contains(&bare(word).as_str())
}

/// The word without the marks of a sentence. ".env?" is ".env".
fn cut(word: &str) -> &str {
    word.trim_start_matches(['"', '“', '‘', '\'', '(', ','])
        .trim_end_matches(['"', '”', '’', '\'', ')', ',', '.', '?', '!', ';', ':', '।'])
}

/// The request without what speech puts in between: "the.env .env" is "the .env".
#[must_use]
pub fn tidy(request: &str) -> String {
    let request = crate::about::without_chat(request);
    let mut kept: Vec<&str> = Vec::new();
    for word in request.split_whitespace() {
        // "The dot env" and "named dot env" were written as one word.
        let parts = match word.split_once('.') {
            Some((first, rest))
                if !rest.is_empty()
                    && (first.eq_ignore_ascii_case("the")
                        || first.eq_ignore_ascii_case("named")
                        || first.eq_ignore_ascii_case("called")
                        || (first.eq_ignore_ascii_case("name")
                            && kept.last().is_some_and(|last| is(last, FILE)))) =>
            {
                [first, &word[first.len()..]]
            }
            _ => ["", word],
        };
        for part in parts {
            if part.is_empty() || is(part, FILLERS) {
                continue;
            }
            let own = bare(part);
            let again = kept.last().is_some_and(|last| {
                !own.is_empty()
                    && own.parse::<u64>().is_err()
                    && !cut(last).is_empty()
                    && cut(last).eq_ignore_ascii_case(cut(part))
            });
            if again {
                kept.pop();
            }
            kept.push(part);
        }
    }
    kept.join(" ")
}

/// Reads a wish for a change, or gives `None` if a model has to read it, or if it is none.
#[must_use]
pub fn want(request: &str) -> Option<Want> {
    let tidy = tidy(request);
    let words: Vec<&str> = tidy.split(' ').collect();
    // Somebody who begins again means what was said last, if that is a whole request.
    let starts: Vec<usize> = (0..words.len())
        .filter(|&at| {
            is(words[at], MOVE) || is(words[at], MAKE) || is(words[at], &["rename", "change"])
        })
        .filter(|&at| at == 0 || is(words[at - 1], BEFORE) || ends(words[at - 1]))
        .collect();
    let first = *starts.first()?;
    if words[..first].iter().any(|word| is(word, ASKS)) {
        return None;
    }
    let whole = |want: &Want| match want {
        Want::Move { files, folder } => folder.is_some() && !files.is_nothing(),
        Want::Rename { file, .. } => !file.is_nothing(),
    };
    let read: Vec<Want> = starts
        .iter()
        .filter_map(|&at| command(&words[at..]))
        .collect();
    // "Create a folder named ENV and move the lease there" is one request with two beginnings.
    if is(words[first], MAKE) && command(&words[first..]).as_ref().is_some_and(whole) {
        return command(&words[first..]);
    }
    // "Look for the file named .env and move it into a folder named env."
    let (before, after) = (&words[..first], read.first());
    if let Some(Want::Move {
        files,
        folder: Some(to),
    }) = after
        && files.is_nothing()
        && let Some(files) = looked_for(before)
    {
        return Some(Want::Move {
            files,
            folder: Some(to.clone()),
        });
    }
    if let Some(Want::Rename { file, name }) = after
        && file.is_nothing()
        && let Some(file) = looked_for(before)
    {
        return Some(Want::Rename {
            file,
            name: name.clone(),
        });
    }
    let unsure = only_begins(before);
    read.iter()
        .rev()
        .find(|want| whole(want))
        .or_else(|| read.first().filter(|_| unsure))
        .cloned()
}

const LOOK: &[&str] = &["find", "search", "look", "locate"];
/// These look for a file only if the words say so: "show me the total" is a question.
const MAYBE_LOOK: &[&str] = &[
    "show", "list", "get", "open", "give", "bring", "file", "where", "wheres", "pick", "select",
    "choose",
];

/// The files that somebody looks for, such as "can you find a file named .env?". `None` if it is no such request.
#[must_use]
pub fn looks_for(request: &str) -> Option<Which> {
    let tidy = tidy(request);
    let words: Vec<&str> = tidy.split(' ').collect();
    let more = |word: &&str| {
        is(word, MOVE)
            || is(word, ASKS)
            || is(
                word,
                &["rename", "delete", "summarise", "summarize", "summary"],
            )
    };
    let asks_where = words.first().is_some_and(|word| is(word, &["where"]));
    if words.iter().skip(usize::from(asks_where)).any(more) {
        return None;
    }
    looked_for(&words)
}

fn looked_for(words: &[&str]) -> Option<Which> {
    let begin = words.iter().position(|word| !is(word, BEFORE))?;
    let (verb, rest) = words[begin..].split_first()?;
    // "Can you see a file named X?", "is there a file called X?", "do I have X.pdf?"
    let asks_if_there = match (verb, rest) {
        (verb, rest) if is(verb, &["see", "check"]) => Some(rest),
        (verb, [there, rest @ ..]) if is(verb, &["is"]) && is(there, &["there"]) => Some(rest),
        (verb, [who, have, rest @ ..])
            if is(verb, &["do"])
                && is(who, &["i", "you", "we"])
                && is(have, &["have", "see", "know"]) =>
        {
            Some(rest)
        }
        _ => None,
    };
    let there = asks_if_there.is_some_and(only_a_name);
    let rest = asks_if_there.unwrap_or(rest);
    let named = rest
        .iter()
        .any(|word| is(word, FILE) || is(word, &["pdf", "pdfs"]) || starts_or_ends_as_file(word));
    if !(there || is(verb, LOOK) || (is(verb, MAYBE_LOOK) && named)) {
        return None;
    }
    // "Files that mention the boiler" are found by their text.
    if rest.iter().any(|word| {
        is(
            word,
            &[
                "containing",
                "contains",
                "contain",
                "mention",
                "mentions",
                "mentioning",
                "saying",
                "says",
                "about",
            ],
        )
    }) {
        return None;
    }
    let mut rest = without_last(rest);
    while let Some((first, others)) = rest.split_first()
        && !first.contains('.')
        && (is(
            first,
            &[
                "for", "up", "me", "us", "is", "are", "out", "name", "whose", "with", "if",
                "there", "any",
            ],
        ) || is(first, ARTICLES)
            || is(first, FILE)
            || is(first, NAMED))
    {
        rest = others;
    }
    while let Some((last, others)) = rest.split_last()
        && is(last, &["and", "then", "can", "could", "you", "please"])
    {
        rest = others;
    }
    which(rest).filter(|which| !which.is_nothing())
}

/// "A file named X", and no more than that: "the total in lease.pdf" is a question about its text.
fn only_a_name(words: &[&str]) -> bool {
    says_name(words)
        || (words
            .last()
            .is_some_and(|last| starts_or_ends_as_file(last))
            && !words.iter().any(|word| {
                is(
                    word,
                    &["in", "of", "from", "on", "inside", "what", "whether"],
                )
            }))
}

/// "File named X".
fn says_name(words: &[&str]) -> bool {
    words
        .windows(2)
        .any(|pair| is(pair[0], FILE) && is(pair[1], &["named", "called", "name", "titled"]))
}

/// Whether the person gave the name of a file, and not only words about it. If no file has that name, they are told.
#[must_use]
pub fn gives_name(request: &str) -> bool {
    let tidy = tidy(request);
    let words: Vec<&str> = tidy.split(' ').collect();
    says_name(&words) || words.iter().any(|word| starts_or_ends_as_file(word))
}

/// Whether the words speak of a file by name, such as "find lease.pdf" or "the file called budget".
#[must_use]
pub fn names_a_file(request: &str) -> bool {
    looks_for(request).is_some()
        && tidy(request)
            .split(' ')
            .any(|word| is(word, FILE) || starts_or_ends_as_file(word))
}

/// ".env" or "lease.pdf", and not the last word of a sentence.
fn starts_or_ends_as_file(word: &str) -> bool {
    cut(word).rsplit_once('.').is_some_and(|(_, end)| {
        (1..=5).contains(&end.len()) && end.chars().all(char::is_alphanumeric)
    })
}

/// What can be done at once with a file that the person has chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnFile {
    Open,
    Show,
    Summarise,
}

/// Reads "open it" or "summarise this file", said about a chosen file. Everything else is a question about it, or a
/// change that [`want`] reads.
#[must_use]
pub fn on_file(request: &str) -> Option<OnFile> {
    let words: Vec<String> = plain_words(&tidy(request))
        .map(|(_, word)| word)
        .filter(|word| {
            let word = word.as_str();
            !BEFORE.contains(&word)
                && !ARTICLES.contains(&word)
                && !FILE.contains(&word)
                && !THIS.contains(&word)
                && !["for", "me", "up", "of", "us", "give", "make"].contains(&word)
        })
        .collect();
    let all =
        |list: &[&str]| !words.is_empty() && words.iter().all(|word| list.contains(&word.as_str()));
    if all(&["open"]) {
        Some(OnFile::Open)
    } else if all(&[
        "show",
        "in",
        "its",
        "folder",
        "where",
        "is",
        "location",
        "directory",
        "explorer",
        "reveal",
    ]) {
        Some(OnFile::Show)
    } else if all(&[
        "summarise",
        "summarize",
        "summary",
        "short",
        "brief",
        "quick",
        "overview",
        "explain",
    ]) || all(&[
        "what", "is", "s", "inside", "in", "about", "does", "say", "contain",
    ]) {
        Some(OnFile::Summarise)
    } else {
        None
    }
}

/// Nothing but what is said before a request.
fn only_begins(words: &[&str]) -> bool {
    words.iter().all(|word| is(word, BEFORE))
}

/// The end of a sentence.
fn ends(word: &str) -> bool {
    word.ends_with(['.', '?', '!', ';', ','])
}

impl Which {
    #[must_use]
    pub fn is_nothing(&self) -> bool {
        self.words.is_empty() && self.from.is_none()
    }
}

fn command(words: &[&str]) -> Option<Want> {
    let (verb, rest) = words.split_first()?;
    if is(verb, MAKE) {
        return make(rest);
    }
    if is(verb, &["rename", "change"]) {
        return rename(rest, is(verb, &["change"]));
    }
    let rest = without_last(rest);
    // "Letter to the landlord to Home": the last one counts, but "to a new folder" is never part of a file's name.
    let new = (1..rest.len()).find(|&at| {
        (is(rest[at - 1], INTO) || is(rest[at - 1], IN))
            && rest[at..]
                .iter()
                .take(4)
                .scan(true, |open, word| {
                    let was = *open;
                    *open =
                        *open && (is(word, ARTICLES) || is(word, &["new", "another", "separate"]));
                    was.then_some(word)
                })
                .last()
                .is_some_and(|word| is(word, FOLDER))
    });
    let at = new
        .map(|at| at - 1)
        .or_else(|| rest.iter().rposition(|word| is(word, INTO)))
        .or_else(|| rest.iter().rposition(|word| is(word, IN)));
    let Some(at) = at else {
        let files = which(rest)?;
        return Some(Want::Move {
            files,
            folder: None,
        });
    };
    Some(Want::Move {
        files: which(&rest[..at])?,
        folder: folder(&rest[at + 1..])?,
    })
}

/// "… a new folder named ENV and move the .env there".
fn make(rest: &[&str]) -> Option<Want> {
    let at = rest.iter().take(4).position(|word| is(word, FOLDER))?;
    let then = at + 1 + rest[at + 1..].iter().position(|word| is(word, MOVE))?;
    let mut named = &rest[at + 1..then];
    while let Some((last, before)) = named.split_last()
        && is(last, &["and", "then", "please", "you", "can", "also"])
    {
        named = before;
    }
    let files = without_last(&rest[then + 1..]);
    let end = files
        .iter()
        .rposition(|word| is(word, INTO) || is(word, IN))
        .or_else(|| files.iter().rposition(|word| is(word, &["there", "here"])))
        .unwrap_or(files.len());
    Some(Want::Move {
        files: which(&files[..end])?,
        folder: name(named)?.map(|name| Folder { name, new: true }),
    })
}

fn rename(rest: &[&str], change: bool) -> Option<Want> {
    let rest = without_last(rest);
    let rest = if change {
        // "Change the name of the lease to Flat", and no other change.
        let at = rest.iter().take(3).position(|word| is(word, &["name"]))?;
        rest[at + 1..]
            .strip_prefix(&["of"])
            .or_else(|| rest[at + 1..].strip_prefix(&["for"]))?
    } else {
        rest
    };
    let at = rest
        .iter()
        .rposition(|word| is(word, INTO))
        .or_else(|| rest.iter().rposition(|word| is(word, &["as"])))?;
    let file = which(&rest[..at])?;
    let name = name(&rest[at + 1..])??;
    // "To something better" leaves the name to the model, and several files need several names.
    let vague = name.split(' ').next().is_some_and(|word| {
        is(
            word,
            &[
                "a",
                "an",
                "something",
                "better",
                "their",
                "its",
                "the",
                "match",
            ],
        )
    });
    (!vague && !file.all).then_some(Want::Rename { file, name })
}

fn without_last<'a, 'b>(mut words: &'b [&'a str]) -> &'b [&'a str] {
    while let Some((last, before)) = words.split_last()
        && is(last, LAST)
        // "Put it in the folder for me", but "notes for" stays as it is.
        && (!is(last, &["for"]) || !before.is_empty())
    {
        words = before;
    }
    words
}

/// `None` if the words are no files: a folder, or more than one wish.
fn which(words: &[&str]) -> Option<Which> {
    let mut words = words;
    let mut from = None;
    if let Some(at) = words
        .iter()
        .rposition(|word| is(word, &["from", "in", "inside"]))
        && at > 0
    {
        let folder = bare_folder(&words[at + 1..]);
        if !folder.is_empty() {
            (from, words) = (Some(folder), &words[..at]);
        }
    }
    if words
        .iter()
        .any(|word| is(word, FOLDER) || is(word, &["folders"]))
    {
        return None;
    }
    let all = words.iter().any(|word| is(word, ALL));
    let mut words: Vec<&str> = words
        .iter()
        .copied()
        .filter(|word| !is(word, ALL))
        .collect();
    let extra = |word: &str| {
        // "a.txt" is a name, and "a" is not.
        !word.contains('.')
            && (is(word, ARTICLES)
                || is(word, FILE)
                || is(word, &["of", "called", "named", "name"]))
    };
    while words.first().is_some_and(|word| extra(word)) {
        words.remove(0);
    }
    while words
        .last()
        .is_some_and(|word| is(word, FILE) || is(word, &["also"]))
    {
        words.pop();
    }
    if words.len() == 1 && is(words[0], THIS) {
        words.clear();
    }
    // A name is short. A long one is a sentence that was not understood.
    if words.len() > 8
        || words
            .iter()
            .any(|word| is(word, MOVE) || is(word, &["delete", "rename"]))
    {
        return None;
    }
    Some(Which {
        words: words
            .iter()
            .map(|word| cut(word))
            .collect::<Vec<_>>()
            .join(" "),
        all,
        from,
    })
}

fn bare_folder(words: &[&str]) -> String {
    words
        .iter()
        .filter(|word| !is(word, ARTICLES) && !is(word, FOLDER))
        .map(|word| cut(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where to: `None` if it was not understood, and `Some(None)` if no name was said.
#[allow(clippy::option_option)]
fn folder(words: &[&str]) -> Option<Option<Folder>> {
    let Some(at) = words.iter().position(|word| is(word, FOLDER)) else {
        return Some(name(words)?.map(|name| Folder { name, new: false }));
    };
    let (before, after) = (&words[..at], &words[at + 1..]);
    let new = before
        .iter()
        .any(|word| is(word, &["new", "another", "separate"]));
    let before: Vec<&str> = before
        .iter()
        .copied()
        .filter(|word| {
            !is(
                word,
                &[
                    "new",
                    "another",
                    "separate",
                    "existing",
                    "different",
                    "other",
                ],
            )
        })
        .collect();
    let (before, after) = (name(&before)?, name(after)?);
    match (before, after) {
        (Some(_), Some(_)) => None,
        (before, after) => Some(before.or(after).map(|name| Folder { name, new })),
    }
}

#[allow(clippy::option_option)]
fn name(words: &[&str]) -> Option<Option<String>> {
    let mut words = words;
    while let Some((first, rest)) = words.split_first()
        && !first.contains('.')
        && (is(first, NAMED) || is(first, ARTICLES))
    {
        words = rest;
    }
    // Something else is wanted as well, or the folder is in another one.
    let more = |word: &str| {
        is(word, MOVE)
            || is(word, MAKE)
            || is(word, IN)
            || is(word, &["delete", "remove", "rename", "then"])
    };
    if words.len() > 6
        || words.iter().any(|word| more(word))
        || words
            .iter()
            .rev()
            .skip(1)
            .any(|word| word.ends_with(['.', '?', '!']))
    {
        return None;
    }
    let name = words
        .iter()
        .map(|word| cut(word))
        .collect::<Vec<_>>()
        .join(" ");
    Some((!name.is_empty() && !is(&name, THIS)).then_some(name))
}

/// What a person may ask an assistant for, and Neofile does not do: the verbs, and the answer.
const CANNOT: &[(&[&str], &str)] = &[
    (
        &["delete", "remove", "erase", "trash"],
        "I can’t delete files, so that nothing is lost by a misunderstanding. Storage shows copies, large files and \
         old files, and you can delete there yourself in File Explorer with “Show in folder”.",
    ),
    (
        &["copy", "duplicate", "backup"],
        "I can’t copy files. I can move a file to another folder, or find copies that you already have.",
    ),
    (
        &["edit", "rewrite", "modify", "update", "correct", "fix"],
        "I can’t change what is inside a file. I can give it a new name or move it. Open it to edit it yourself.",
    ),
    (
        &[
            "send", "email", "mail", "share", "upload", "post", "message",
        ],
        "I can’t send or share anything. Your files stay on this PC. I can find the file, and “Show in folder” lets \
         you send it yourself.",
    ),
    (
        &["download", "browse", "google", "surf"],
        "I can’t use the internet for you. I work only with the files on this PC.",
    ),
    (
        &[
            "run",
            "execute",
            "install",
            "uninstall",
            "launch",
            "start",
            "close",
            "shutdown",
            "restart",
        ],
        "I can’t run or install programs. I can find a file, and you open it yourself.",
    ),
    (
        &[
            "convert", "compress", "zip", "encrypt", "merge", "split", "resize", "crop",
        ],
        "I can’t convert or combine files. I can find them, read them, rename them and move them.",
    ),
    (
        &[
            "print",
            "scan",
            "play",
            "record",
            "book",
            "buy",
            "order",
            "pay",
            "call",
            "translate",
            "draw",
            "code",
        ],
        "That is beyond what I can do. I work with the files on this PC.",
    ),
];
const INSTEAD: &str = "Here is what I can do: find files, answer questions from your documents, summarise a file or \
    folder, and rename or move files after you approve.";
/// Verbs that Neofile, or a search in documents, can do something with.
const CAN: &[&str] = &[
    "find",
    "search",
    "show",
    "tell",
    "give",
    "look",
    "get",
    "list",
    "open",
    "read",
    "explain",
    "summarise",
    "summarize",
    "describe",
    "check",
    "compare",
    "count",
    "calculate",
    "answer",
    "say",
    "help",
    "see",
    "write",
    "make",
    "create",
    "do",
    "be",
    "identify",
    "pull",
    "fetch",
    "extract",
    "locate",
    "provide",
    "suggest",
    "confirm",
    "verify",
    "figure",
    "work",
    "organise",
    "organize",
    "sort",
    "arrange",
    "tidy",
    "group",
    "rename",
    "move",
    "put",
    "shift",
    "place",
    "transfer",
    "relocate",
    "change",
    "add",
    "name",
    "recall",
    "remember",
    "remind",
    "hear",
    "listen",
    "speak",
    "talk",
    "understand",
    "know",
    "please",
    "also",
    "just",
    "total",
    "sum",
    "bring",
    "point",
    "quote",
    "use",
];

/// The answer to a request for something that Neofile does not do, or that it cannot make out. It is a fixed text.
/// Words said to Neofile itself are no question to the documents.
#[must_use]
pub fn beyond(request: &str) -> Option<String> {
    // "File a file named .env" is "find", heard wrongly.
    if names_a_file(request) {
        return None;
    }
    if crate::is_live(request) {
        return Some(format!(
            "I work offline, so I cannot answer about the weather, news or anything else that is live.\n\n{INSTEAD}"
        ));
    }
    // "Can you count my PDFs?" is answered from the index.
    if crate::listing(request).is_some() {
        return None;
    }
    let tidy = tidy(request);
    let words: Vec<String> = plain_words(&tidy).map(|(_, word)| word).collect();
    let begin = words.iter().position(|word| {
        ![
            "hey", "hi", "hello", "ok", "okay", "so", "neofile", "please",
        ]
        .contains(&word.as_str())
    })?;
    let words = &words[begin..];
    let to_me = words.len() > 2
        && ["can", "could", "will", "would"].contains(&words[0].as_str())
        && words[1] == "you";
    let words = if to_me { &words[2..] } else { words };
    let (verb, rest) = words
        .iter()
        .position(|word| !["please", "also", "just"].contains(&word.as_str()))
        .and_then(|at| words[at..].split_first())?;
    // Without "can you", a first word can also be a name: "order number of the boiler".
    let aims = to_me
        || begin > 0
        || rest.first().is_some_and(|word| {
            let word = word.as_str();
            ARTICLES.contains(&word)
                || ALL.contains(&word)
                || FILE.contains(&word)
                || THIS.contains(&word)
                || ["everything", "anything"].contains(&word)
        });
    if let Some((_, text)) = CANNOT
        .iter()
        .find(|(verbs, _)| aims && verbs.contains(&verb.as_str()))
    {
        return Some(format!("{text}\n\n{INSTEAD}"));
    }
    if MOVE.contains(&verb.as_str())
        && aims
        && want(&tidy).is_none()
        && rest
            .iter()
            .take_while(|word| !INTO.contains(&word.as_str()) && !IN.contains(&word.as_str()))
            .take(4)
            .any(|word| FOLDER.contains(&word.as_str()))
    {
        return Some(format!(
            "I can’t move a whole folder, only files. Say “move all files from Old to New” for the files that lie \
             directly in it.\n\n{INSTEAD}"
        ));
    }
    if MAKE.contains(&verb.as_str()) && want(&tidy).is_none() {
        let thing = |list: &[&str]| {
            rest.iter()
                .take(4)
                .any(|word| list.contains(&word.as_str()))
        };
        if thing(FOLDER) {
            return Some(
                "I make a new folder when a file moves into it. Say which file, for example “move the lease to a new \
                 folder named Home”."
                    .to_owned(),
            );
        }
        if aims
            && thing(&[
                "file",
                "document",
                "image",
                "picture",
                "video",
                "app",
                "website",
                "presentation",
            ])
        {
            return Some(format!("I can’t make new files.\n\n{INSTEAD}"));
        }
    }
    (to_me && verb.is_ascii() && !CAN.contains(&verb.as_str())).then(|| {
        format!("I’m not sure what you want me to do. {INSTEAD} Please say it in other words.")
    })
}

/// Whether a question is in truth a request for a change, such as "can you move the lease to Home?".
#[must_use]
pub fn is_change(request: &str) -> bool {
    if want(request).is_some() {
        return true;
    }
    let tidy = tidy(request);
    tidy.split(' ')
        .find(|word| !is(word, BEFORE))
        .is_some_and(|word| {
            is(word, MOVE)
                || is(
                    word,
                    &["rename", "organise", "organize", "sort", "arrange", "tidy"],
                )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short(request: &str) -> String {
        let files = |which: &Which| {
            format!(
                "{}{}{}",
                if which.all { "all:" } else { "" },
                which.words,
                which
                    .from
                    .as_ref()
                    .map_or(String::new(), |from| format!("<{from}"))
            )
        };
        match want(request) {
            None => "-".into(),
            Some(Want::Rename { file, name }) => format!("{} = {name}", files(&file)),
            Some(Want::Move {
                files: which,
                folder,
            }) => match folder {
                None => format!("{} > ?", files(&which)),
                Some(folder) => format!(
                    "{} > {}{}",
                    files(&which),
                    if folder.new { "+" } else { "" },
                    folder.name
                ),
            },
        }
    }

    #[test]
    fn requests_are_understood_as_they_are_spoken() {
        for (request, meant) in [
            (
                "you move it the.env .env Can you move the.ENV to a new folder name it as ENV?",
                ".ENV > +ENV",
            ),
            (
                "Can you move the .env to a new folder named ENV?",
                ".env > +ENV",
            ),
            ("move the lease to Home", "lease > Home"),
            ("Move the lease to the Home folder, please.", "lease > Home"),
            (
                "please put lease.pdf in the folder Home",
                "lease.pdf > Home",
            ),
            (
                "move letter to landlord to Home",
                "letter to landlord > Home",
            ),
            (
                "move the letter to a new folder called Letters to mum",
                "letter > +Letters to mum",
            ),
            (
                "create a new folder named ENV and move the .env there",
                ".env > +ENV",
            ),
            (
                "Make a folder ENV and move the .env into it.",
                ".env > +ENV",
            ),
            (
                "move all invoices from Downloads to Bills",
                "all:invoices<Downloads > Bills",
            ),
            ("move all files from Old to New", "all:<Old > New"),
            ("move the lease to a new folder", "lease > ?"),
            ("can you move the lease?", "lease > ?"),
            ("move it to Home", " > Home"),
            (
                "rename scan001.pdf to Lease 2025",
                "scan001.pdf = Lease 2025",
            ),
            (
                "Could you change the name of the lease to Flat?",
                "lease = Flat",
            ),
            ("move a.txt to Home", "a.txt > Home"),
            // Left to the model, or no change at all.
            ("rename the scan to something better", "-"),
            ("How can you move a file to Home?", "-"),
            ("move the folder Old to New", "-"),
            ("move the lease to Home and delete the scan", "-"),
            ("When did we move to the new flat?", "-"),
            ("What is the rent?", "-"),
            ("Did Asha move the boiler to the shed?", "-"),
        ] {
            assert_eq!(short(request), meant, "{request}");
        }
    }

    #[test]
    fn what_is_beyond_neofile_is_said_at_once() {
        for (request, begins) in [
            ("Can you delete my photos?", "I can’t delete"),
            ("delete the lease", "I can’t delete"),
            ("can you email the lease to Asha", "I can’t send"),
            ("Could you convert this to Word?", "I can’t convert"),
            ("can you copy the lease to Home", "I can’t copy"),
            ("Can you service for folders?", "I’m not sure"),
            ("move the folder Old to New", "I can’t move a whole folder"),
            ("create a folder called Bills", "I make a new folder"),
        ] {
            let said = beyond(request);
            assert!(
                said.as_ref().is_some_and(|text| text.starts_with(begins)),
                "{request}: {said:?}"
            );
        }
        for request in [
            "Can you tell me the rent?",
            "can you find the lease",
            "could you summarise the lease",
            "can you move the lease to Home",
            "can you make a summary of the lease",
            "order number of the boiler",
            "copy of my passport",
            "Who can delete the account?",
            "what is the print size",
            "play time of the concert",
        ] {
            assert_eq!(beyond(request), None, "{request}");
        }
    }

    #[test]
    fn a_file_that_is_looked_for_is_known_by_its_name() {
        for (request, meant) in [
            ("Can you find a file named .env?", ".env"),
            ("can you file a file named.env", ".env"),
            ("find the lease", "lease"),
            ("look for lease.pdf in Home", "lease.pdf"),
            ("show me the file called budget 2025", "budget 2025"),
            ("where is the lease file?", "lease"),
            ("open lease.pdf", "lease.pdf"),
            ("Great, thanks. Now find the lease", "lease"),
            ("thanks now find the lease", "lease"),
            ("Can you see a file named Test File.txt?", "Test File.txt"),
            ("is there a file called budget?", "budget"),
            ("do I have lease.pdf", "lease.pdf"),
            (
                "can you check if there is a file named notes.md",
                "notes.md",
            ),
        ] {
            assert_eq!(
                looks_for(request).map(|which| which.words).as_deref(),
                Some(meant),
                "{request}"
            );
            assert!(beyond(request).is_none(), "{request}");
        }
        for request in [
            "Show me the total",
            "What is the rent?",
            "find out how much the rent is",
            "Do you see the total in lease.pdf?",
            "Is there a file with the rent?",
            "Is there a deposit?",
            "see what lease.pdf costs",
            "find files that mention the boiler",
            "find the lease and delete it",
        ] {
            assert!(looks_for(request).is_none(), "{request}");
        }
    }

    #[test]
    fn short_words_about_a_chosen_file_are_known() {
        assert_eq!(on_file("Open it."), Some(OnFile::Open));
        assert_eq!(on_file("can you open this file"), Some(OnFile::Open));
        assert_eq!(on_file("show it in its folder"), Some(OnFile::Show));
        assert_eq!(on_file("Summarise this"), Some(OnFile::Summarise));
        assert_eq!(on_file("what is in it?"), Some(OnFile::Summarise));
        for request in [
            "What is the rent?",
            "move it to Home",
            "is it open on Sunday?",
            "",
        ] {
            assert_eq!(on_file(request), None, "{request}");
        }
    }

    #[test]
    fn a_request_is_told_from_a_question() {
        assert!(is_change("Can you organise my invoices?"));
        assert!(is_change("rename the scan to something better"));
        assert!(!is_change("Can you find the lease?"));
        assert!(!is_change("How do I move the boiler?"));
    }
}
