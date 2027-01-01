//! Questions about Nearfold itself, such as "what can you do?".
//!
//! Every answer is a fixed text about this version of the app. No model writes it, so it is there at once, also
//! without a model, and cannot be made up. Keep the texts true when the app changes.
//!
//! A question counts only if all of its words are expected. "Who built you?" is about Nearfold, and "who built the
//! shed?" is a question for the person's documents.

use std::borrow::Cow;

use crate::text::words;

/// What the app knows about itself at this moment.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    pub version: &'a str,
    /// The model that answers questions, if one is there.
    pub model: Option<&'a str>,
}

/// The most different things that one message may ask.
const MOST: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Topic {
    Greeting,
    Thanks,
    Abilities,
    Limits,
    Who,
    Maker,
    Model,
    Privacy,
    Cost,
    Edit,
    Move,
    Delete,
    Update,
    Version,
    Trust,
    Languages,
    Voice,
}

/// What people say. A slash stands between words of which one is enough. The words of [`EXTRA`] are left out before.
const SAID: &[(Topic, &[&str])] = &[
    (
        Topic::Greeting,
        &[
            "hi/hello/hey/hii/hiii/namaste/namaskar/yo",
            "hi/hello/hey there/you",
            "good morning/afternoon/evening",
            "how are you",
            "how are you doing/today",
            "kaise/kaisa/kaisi ho/hai",
            "नमस्ते/नमस्कार/हैलो/हेलो",
            "आप/तुम कैसे/कैसी हो/हैं/हो",
        ],
    ),
    (
        Topic::Thanks,
        &[
            "thanks/thankyou/thx",
            "thank you",
            "thanks very much",
            "thank you very much",
            "thanks much",
            "thank you much",
            "thanks a lot",
            "shukriya/dhanyavad/dhanyawad",
            "धन्यवाद/शुक्रिया",
        ],
    ),
    (
        Topic::Abilities,
        &[
            "help",
            "help me",
            "what can/could/do/will you do",
            "what you can/could do",
            "what all can you do",
            "what all you can do",
            "what can you do for/with me",
            "what can you help with",
            "what can you help me with",
            "what can i/we do with/here/in you",
            "what can i/we do here",
            "what can i/we ask/say",
            "what can i/we ask/tell you",
            "what should i ask/say",
            "how can/could/do you help",
            "how can/could/do you help me",
            "how can you be useful",
            "what are you able/capable to/of do",
            "what are you able/capable to/of",
            "what are you capable of doing",
            "what are your capabilities/capability/abilities/features/functions/skills/powers",
            "what is your capabilities/capability/purpose/function/job/work/use",
            "what are the capabilities/features of you",
            "what features do you have",
            "what capabilities do you have",
            "your capabilities/abilities/features/functions",
            "what your capabilities/abilities/features/functions are",
            "show/list your capabilities/abilities/features/functions",
            "about your capabilities/abilities/features/functions",
            "what are you for",
            "what are you used for",
            "how do/can i use you",
            "how do you work",
            "tum/aap kya kar sakte/sakti/sakta ho/hai/hain",
            "kya kar sakte/sakti/sakta ho/hai/hain",
            "kya kya kar sakte/sakti/sakta ho/hai/hain",
            "tum/aap kya kya kar sakte/sakti/sakta ho/hai/hain",
            "आप/तुम क्या कर सकते/सकती हो/हैं/है",
            "आप/तुम क्या क्या कर सकते/सकती हो/हैं/है",
            "आप/तुम मेरी क्या मदद कर सकते/सकती हो/हैं/है",
            "आप/तुम मेरी मदद कैसे कर सकते/सकती हो/हैं/है",
            "मदद",
        ],
    ),
    (
        Topic::Limits,
        &[
            "what can you not do",
            "what can not you do",
            "what can t you do",
            "what cannot/cant you do",
            "what you can t do",
            "what you cannot/cant do",
            "what you can not do",
            "what are your limits/limitations",
            "your limits/limitations",
            "आप/तुम क्या नहीं कर सकते/सकती हो/हैं/है",
            "आप/तुम क्या नहीं कर सकते/सकती",
        ],
    ),
    (
        Topic::Who,
        &[
            "who are you",
            "who you are",
            "what are you",
            "what you are",
            "what is you",
            "what is this",
            "who is this",
            "what is your name",
            "what your name is",
            "your name",
            "what should i call you",
            "what do i call you",
            "about you/yourself",
            "describe/introduce/explain you/yourself",
            "do you have a name",
            "tum/aap kaun/kon ho/hai/hain",
            "tumhara/aapka naam kya hai",
            "आप/तुम कौन हो/हैं/है",
            "आपका/तुम्हारा नाम क्या है",
        ],
    ),
    (
        Topic::Maker,
        &[
            "who built/build/builds/made/make/makes/created/create/developed/develop/designed/programmed/coded/wrote/invented you",
            "who has built/made/created/developed/designed you",
            "who have built/made/created/developed/designed you",
            "who is your maker/creator/developer/builder/owner/author/boss/founder/designer/father",
            "who are your makers/creators/developers/builders/owners/authors",
            "who is the maker/creator/developer/builder/owner/author of you",
            "who your maker/creator/developer/builder/owner/author is",
            "who owns/own you",
            "who is behind you",
            "who were you built/made/created/developed by",
            "who was you built/made/created/developed by",
            "who you were built/made/created/developed by",
            "by whom were you built/made/created/developed",
            "where do/did you come from",
            "your maker/creator/developer/owner",
            "tumhe/tumko/aapko/apko kisne/kis banaya/banayi/ne",
            "tumhe/tumko/aapko/apko kisne banaya/banayi hai",
            "आपको/तुम्हें/तुमको/तुम्हे किसने बनाया",
            "आपको/तुम्हें/तुमको/तुम्हे किसने बनाया है/था",
            "आपका/तुम्हारा मालिक/निर्माता कौन है",
        ],
    ),
    (
        Topic::Model,
        &[
            "what/which model/ai/llm are you",
            "what/which model/ai/llm do you use/run/have",
            "what/which model/ai/llm is/are this/you",
            "what/which model/ai/llm are you using/running",
            "what/which ai model are/do you use/using/run/running",
            "what/which ai model are you",
            "what is your model",
            "are you chatgpt/gpt/claude/gemini/copilot/gemma/qwen",
            "are you an ai/llm/robot/bot/human",
            "are you ai/real/human",
            "are you a robot/bot/human/person/model/llm",
            "are you a real person/human",
            "what kind/type/sort of ai/model are you",
        ],
    ),
    (
        Topic::Privacy,
        &[
            "do/can you send/upload/share/sell/collect/store/save/keep/leak my data/files/documents/information/questions",
            "do/can you send/upload/share/sell/collect/store/save/keep my data/files/documents online/anywhere",
            "do you send my data/files/documents to internet/cloud/anyone/server",
            "is my data/files/information safe/private/secure",
            "are my files/documents/questions safe/private/secure",
            "is my data/information safe/private/secure with you/here",
            "are my files/documents safe/private/secure with you/here",
            "are you safe/private/secure/offline/online",
            "are you safe to use",
            "do you work offline",
            "do/can you work without internet",
            "do/can you work without an internet connection",
            "do/can you use/need/access/have internet",
            "do you use/need an internet connection",
            "where is my data stored/saved/kept/going",
            "where does my data go",
            "can anyone/someone see my files/data/questions",
            "who can see my files/data/questions",
            "mera data safe hai",
            "kya mera data safe hai",
            "क्या मेरा डेटा सुरक्षित है",
            "क्या मेरी फ़ाइलें/फाइलें सुरक्षित हैं/है",
        ],
    ),
    (
        Topic::Cost,
        &[
            "are you free",
            "are you free to use",
            "are you open source",
            "are you free and open source",
            "how much do you cost",
            "do you cost money/anything",
            "do i need/have to pay",
            "do i need/have to pay for you",
            "do i need an account/subscription",
            "what is your price/cost/licence/license",
        ],
    ),
    (
        Topic::Edit,
        &[
            "can/could/will/do you update/edit/change/modify/fix/rewrite/correct/write THINGS",
            "can/could/will you make changes",
            "can/could/will you make changes to/in THINGS",
            "are you able to update/edit/change/modify/fix/rewrite/correct THINGS",
            "update/edit/change/modify this/it/that",
            "can you update/edit/change/modify",
            "kya tum/aap isko/ise/file update/edit/change kar sakte/sakti ho/hai/hain",
            "क्या आप/तुम इसे/इसको/फ़ाइल/फाइल बदल/अपडेट/एडिट सकते/सकती/कर हो/हैं/सकते",
            "क्या आप/तुम इसे/इसको/फ़ाइल/फाइल अपडेट/एडिट कर सकते/सकती हो/हैं",
        ],
    ),
    (
        Topic::Move,
        &[
            "can/could/will/do you rename/move/organise/organize/sort/arrange/tidy THINGS",
            "are you able to rename/move/organise/organize/sort THINGS",
            "can/could you rename/move and move/rename THINGS",
        ],
    ),
    (
        Topic::Delete,
        &[
            "can/could/will/do/would you delete/remove/erase THINGS",
            "are you able to delete/remove/erase THINGS",
        ],
    ),
    (
        Topic::Update,
        &[
            "can/could/will/do you update/upgrade you/yourself",
            "how do/can/to i update/upgrade you",
            "how to update/upgrade you",
            "update/upgrade you/yourself",
            "are you up to date",
            "are you updated",
            "is there a new/newer version/update",
            "is there a new/newer version/update of you",
            "is there an update",
            "is there an update for you",
            "check for updates/update",
            "can you check for updates/update",
        ],
    ),
    (
        Topic::Version,
        &[
            "what/which version are you",
            "what/which version is this",
            "what/which version of you is this",
            "what is your version",
            "your version",
        ],
    ),
    (
        Topic::Trust,
        &[
            "are you accurate/reliable/correct",
            "are you always right/correct/accurate",
            "are your answers right/correct/accurate/reliable/true",
            "can i trust you",
            "can i trust your answers",
            "how accurate/reliable are you",
            "how accurate/reliable are your answers",
            "can you be wrong",
            "can you make mistakes",
            "do you make mistakes",
            "do you make things up",
            "where do your answers come from",
            "where do you get your answers",
            "where do you get your answers/information from",
        ],
    ),
    (
        Topic::Languages,
        &[
            "what/which language/languages do/can you speak/know/understand/support",
            "what/which language/languages are supported",
            "do/can you speak/know/understand/support hindi/english",
            "do/can you speak/know/understand hindi and english",
            "kya tumhe/aapko hindi aati hai",
            "kya tum/aap hindi bolte/samajhte/jaante ho/hai/hain",
            "क्या आप/तुम हिंदी/हिन्दी बोलते/समझते/जानते हो/हैं",
            "क्या आपको/तुम्हें हिंदी/हिन्दी आती है",
        ],
    ),
    (
        Topic::Voice,
        &[
            "can/do you hear/listen",
            "can/do you hear/listen me/to",
            "can/do you listen to me",
            "can you talk/speak",
            "can you talk/speak to me",
            "can i talk/speak to/with you",
            "can i use my voice",
            "can i use voice",
            "how do/can i talk/speak to you",
            "do you have voice/a voice",
            "do you support voice",
            "can you read aloud",
            "can you read answers aloud",
            "can you read answers/it out loud",
        ],
    ),
];

/// What `THINGS` stands for: the files in general, and never one that is named, because that is a request.
const THINGS: &[&str] = &[
    "",
    "this",
    "it",
    "that",
    "these",
    "them",
    "this/that/my/a/the file/document/documents/files/folder/pdf",
    "these/my/those/the/our files/documents/folders/pdfs",
    "files/documents/things/stuff/anything/folders/something",
    "the text/contents/content of a/my file/files/document/documents",
    "my files/documents for me",
    "files/documents for me",
    "this/it/that for me",
];

/// Said before a question, and never a part of it.
const BEFORE: &[&str] = &[
    "can/could/would/will you tell/show/explain me",
    "can/could/would/will you tell/show/explain to me",
    "can/could/would/will you tell/explain",
    "tell/show/explain/give me",
    "tell/explain",
    "let me know",
    "i want/would/like to know",
    "i would like to know",
    "i want to ask",
    "do you know",
    "see like",
];

/// Left out wherever they stand.
const EXTRA: &[&str] = &[
    "please",
    "pls",
    "plz",
    "ok",
    "okay",
    "so",
    "well",
    "just",
    "actually",
    "exactly",
    "really",
    "um",
    "uh",
    "etc",
    "basically",
    "then",
    "buddy",
    "bro",
    "sir",
    "कृपया",
    "ज़रा",
    "जरा",
];

/// Answers a question about Nearfold, or gives `None` for every other question.
#[must_use]
pub fn about(question: &str, facts: &Facts<'_>) -> Option<String> {
    if question.len() > crate::MAX_QUESTION_BYTES {
        return None;
    }
    let mut topics: Vec<Topic> = Vec::new();
    for part in question.split(['?', '!', '.', ',', ';', '\n', '।']) {
        let words = plain(part);
        if !words.is_empty() {
            for topic in topics_of(&words, 0)? {
                if !topics.contains(&topic) {
                    topics.push(topic);
                }
            }
        }
    }
    // "Hello, what can you do?" asks one thing.
    if topics.len() > 1 {
        topics.retain(|topic| !matches!(topic, Topic::Greeting | Topic::Thanks));
    }
    if topics.is_empty() || topics.len() > MOST {
        return None;
    }
    let hindi = question.chars().any(|c| matches!(c, '\u{900}'..='\u{97f}'));
    let answers: Vec<Cow<'_, str>> = topics
        .iter()
        .map(|topic| {
            if hindi {
                topic.in_hindi(facts)
            } else {
                topic.in_english(facts)
            }
        })
        .collect();
    Some(answers.join("\n\n"))
}

/// The words of one part, with every name of the app as "you", and without what goes before the question.
fn plain(part: &str) -> Vec<String> {
    let mut plain: Vec<String> = Vec::new();
    let all: Vec<String> = words(part).map(|(_, word)| word).collect();
    let mut at = 0;
    while at < all.len() {
        let pair = (all[at].as_str(), all.get(at + 1).map_or("", String::as_str));
        let (word, used) = match pair {
            ("near", "fold" | "folds")
            | ("this" | "the", "app" | "application" | "software" | "assistant") => ("you", 2),
            // "What's" and "who's".
            ("what" | "who" | "where", "s") => {
                plain.push(pair.0.to_owned());
                ("is", 2)
            }
            ("nearfold" | "u" | "ya", _) => ("you", 1),
            ("ur", _) => ("your", 1),
            ("r", _) => ("are", 1),
            ("wat" | "wht", _) => ("what", 1),
            (word, _) => (word, 1),
        };
        if !EXTRA.contains(&word) {
            plain.push(word.to_owned());
        }
        at += used;
    }
    plain
}

/// The topics of a part. Without question marks, as in speech, several questions can stand in one part. `None` if
/// any word is left over.
fn topics_of(words: &[String], depth: usize) -> Option<Vec<Topic>> {
    if words.is_empty() {
        return Some(Vec::new());
    }
    if depth > MOST * 3 {
        return None;
    }
    let rest = |used: usize| topics_of(&words[used..], depth + 1);
    // The longest first, so that "what can you do with me" is one thing.
    let mut fits: Vec<(usize, Topic)> = Vec::new();
    for (topic, all) in SAID {
        for said in *all {
            if let Some(before) = said.strip_suffix("THINGS") {
                for things in THINGS {
                    fits.extend(begins(words, before, things).map(|used| (used, *topic)));
                }
            } else {
                fits.extend(begins(words, said, "").map(|used| (used, *topic)));
            }
        }
    }
    fits.sort_by_key(|(used, _)| std::cmp::Reverse(*used));
    for (used, topic) in fits {
        if let Some(others) = rest(used) {
            return Some([vec![topic], others].concat());
        }
    }
    if depth > 0 && matches!(words[0].as_str(), "and" | "also" | "or" | "aur" | "और") {
        return rest(1);
    }
    // At least one word must follow, or else nothing was asked.
    BEFORE
        .iter()
        .filter_map(|before| begins(words, before, ""))
        .filter(|used| *used < words.len())
        .find_map(rest)
}

/// How many words a phrase takes, if the words begin with it.
fn begins(words: &[String], first: &str, then: &str) -> Option<usize> {
    let mut used = 0;
    for choices in first.split_whitespace().chain(then.split_whitespace()) {
        let word = words.get(used)?;
        if !choices.split('/').any(|choice| is_like(word, choice)) {
            return None;
        }
        used += 1;
    }
    Some(used)
}

/// Equal, or a long word with a slip of the keyboard: one letter for every four, such as "capablites".
fn is_like(word: &str, wanted: &str) -> bool {
    if word == wanted {
        return true;
    }
    if !word.is_ascii() || !wanted.is_ascii() {
        // The list may hold the dots below letters that `words` leaves out.
        return words(wanted).next().is_some_and(|(_, plain)| plain == word);
    }
    // Short words with a slip are often other words, such as "make" and "fake".
    let most = wanted.len() / 4;
    wanted.len() >= 7
        && word.len().abs_diff(wanted.len()) <= most
        && slips(word.as_bytes(), wanted.as_bytes()) <= most
}

/// How many letters must be put in, taken out or changed.
fn slips(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

impl Topic {
    fn in_english(self, facts: &Facts<'_>) -> Cow<'static, str> {
        match self {
            Self::Greeting => "Hello! Ask me about your documents, or ask what I can do.".into(),
            Self::Thanks => "You’re welcome.".into(),
            Self::Abilities => "I work with the files in the folders you add. I can:\n\
                • find files by name, and search the text inside them\n\
                • answer questions from your documents and show the source\n\
                • summarise a file or a folder\n\
                • find exact copies, large files and old files\n\
                • answer simple general questions, marked as not from your files
                • suggest names and folders for files, and move them after you approve\n\
                • listen to you, and read answers aloud\n\
                Everything stays on this PC."
                .into(),
            Self::Limits => "I can’t change what is inside a file, delete files when asked, run programs or look things \
                up on the internet. I can’t check news, weather, prices or \
                other things that change. General answers are not checked and may be wrong. I don’t remember earlier \
                questions."
                .into(),
            Self::Who => "I’m Nearfold, an app that finds, explains and sorts the files on this PC.".into(),
            Self::Maker => "Nearfold was built by Anurag Handique, with other contributors. It is open source.".into(),
            Self::Model => match facts.model {
                Some(model) => format!(
                    "I’m Nearfold, an app and not a person. {model}, an AI model that runs on this PC, writes my answers \
                     about your documents."
                )
                .into(),
                None => "I’m Nearfold, an app and not a person. No AI model for answers is set up yet. You can add one \
                    in Settings, under AI."
                    .into(),
            },
            Self::Privacy => "Your files and questions stay on this PC. I use the internet only to download a model when \
                you ask for it, and to look for a newer version if you choose that. Everything else works offline."
                .into(),
            Self::Cost => "Nearfold is free and open source, under the MIT or Apache-2.0 licence. There is no account.".into(),
            Self::Edit => "No, I can’t change what is inside a file. I can suggest a new name or another folder for it. \
                Nothing changes until you approve it."
                .into(),
            Self::Move => "Yes. I show what would change first, and nothing moves until you approve it. Say which files, \
                for example “move the lease to Home”. Suggestions must be on in Settings, under AI."
                .into(),
            Self::Delete => "No, I don’t delete files when asked. Storage shows copies, large files and old files, so \
                that you can decide."
                .into(),
            Self::Update => "I can’t update myself. In Settings, under About, press Check now to see whether there is a \
                newer version."
                .into(),
            Self::Version => format!("This is Nearfold {}.", facts.version).into(),
            Self::Trust => "I can be wrong. An answer from your documents is compared with \
                them, and I show the sentences behind it. A general answer is marked as not from your files and is not \
                checked."
                .into(),
            Self::Languages => "I answer questions in English and Hindi. The question and the document must be in the \
                same language."
                .into(),
            Self::Voice => "Yes. Hold Ctrl+Space and speak, or press Talk. Voice is switched on in Settings, under \
                Voice. “Read answers aloud” is there too."
                .into(),
        }
    }

    fn in_hindi(self, facts: &Facts<'_>) -> Cow<'static, str> {
        match self {
            Self::Greeting => "नमस्ते! अपने दस्तावेज़ों के बारे में पूछिए, या पूछिए कि मैं क्या कर सकता हूँ।".into(),
            Self::Thanks => "आपका स्वागत है।".into(),
            Self::Abilities => "मैं उन फ़ोल्डरों की फ़ाइलों के साथ काम करता हूँ जिन्हें आप जोड़ते हैं। मैं:\n\
                • नाम से फ़ाइलें ढूँढ सकता हूँ, और उनके अंदर का टेक्स्ट खोज सकता हूँ\n\
                • आपके दस्तावेज़ों से सवालों के जवाब दे सकता हूँ, स्रोत के साथ\n\
                • फ़ाइल या फ़ोल्डर का सारांश बना सकता हूँ\n\
                • आम सवालों के छोटे जवाब दे सकता हूँ, जो आपकी फ़ाइलों से नहीं होते\n\
                • एक जैसी, बड़ी और पुरानी फ़ाइलें ढूँढ सकता हूँ\n\
                • फ़ाइलों के लिए नाम और फ़ोल्डर सुझा सकता हूँ, और आपकी मंज़ूरी के बाद उन्हें ले जा सकता हूँ\n\
                सब कुछ इसी कंप्यूटर पर रहता है।"
                .into(),
            Self::Who => "मैं Nearfold हूँ, एक ऐप जो इस कंप्यूटर की फ़ाइलें ढूँढता, समझाता और व्यवस्थित करता है।".into(),
            Self::Maker => "Nearfold को Anurag Handique ने दूसरे योगदानकर्ताओं के साथ बनाया है। यह ओपन सोर्स है।".into(),
            Self::Limits => "मैं फ़ाइल के अंदर कुछ नहीं बदल सकता, कहने पर फ़ाइलें नहीं हटाता, और इंटरनेट पर कुछ नहीं खोजता। \
                आम जानकारी के जवाबों की जाँच नहीं होती, वे गलत हो सकते हैं।"
                .into(),
            Self::Edit => "नहीं, मैं फ़ाइल के अंदर कुछ नहीं बदल सकता। मैं नया नाम या दूसरा फ़ोल्डर सुझा सकता हूँ। आपकी मंज़ूरी के \
                बिना कुछ नहीं बदलता।"
                .into(),
            Self::Privacy => "आपकी फ़ाइलें और सवाल इसी कंप्यूटर पर रहते हैं। इंटरनेट सिर्फ़ तब इस्तेमाल होता है जब आप कोई मॉडल \
                डाउनलोड करते हैं या नया संस्करण देखते हैं।"
                .into(),
            Self::Languages => "मैं हिंदी और अंग्रेज़ी में जवाब देता हूँ। सवाल और दस्तावेज़ एक ही भाषा में होने चाहिए।".into(),
            // Nobody asks these in Hindi letters in the list above.
            Self::Model
            | Self::Cost
            | Self::Move
            | Self::Delete
            | Self::Update
            | Self::Version
            | Self::Trust
            | Self::Voice => self.in_english(facts),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FACTS: Facts<'_> = Facts {
        version: "1.2.3",
        model: Some("Gemma 4 E2B"),
    };

    fn topics(question: &str) -> Vec<Topic> {
        question
            .split(['?', '.', ',', '!'])
            .flat_map(|part| topics_of(&plain(part), 0).unwrap_or_default())
            .collect()
    }

    #[test]
    fn questions_about_nearfold_are_known_in_many_words() {
        for (question, topic) in [
            ("What can you do?", Topic::Abilities),
            ("what are your caapablites", Topic::Abilities),
            (
                "Hey Nearfold, please tell me what you can do",
                Topic::Abilities,
            ),
            ("what can this app do", Topic::Abilities),
            (
                "Can you tell me what your capabilities are?",
                Topic::Abilities,
            ),
            ("Tum kya kya kar sakte ho?", Topic::Abilities),
            ("आप क्या कर सकते हैं?", Topic::Abilities),
            ("Who built you?", Topic::Maker),
            ("who made near fold", Topic::Maker),
            ("Who's your developer?", Topic::Maker),
            ("do you know who created you", Topic::Maker),
            ("tumhe kisne banaya", Topic::Maker),
            ("आपको किसने बनाया?", Topic::Maker),
            ("who are you", Topic::Who),
            ("What is Nearfold?", Topic::Who),
            ("Tell me about yourself.", Topic::Who),
            ("can you update this", Topic::Edit),
            ("Can you edit my files?", Topic::Edit),
            ("can you update yourself", Topic::Update),
            ("How do I update the app?", Topic::Update),
            ("can you rename files", Topic::Move),
            ("Could you delete this file?", Topic::Delete),
            ("Are you ChatGPT?", Topic::Model),
            ("Is my data safe?", Topic::Privacy),
            ("do you need an internet connection", Topic::Privacy),
            ("what can't you do?", Topic::Limits),
            ("What can’t you do?", Topic::Limits),
            ("Can I talk to you?", Topic::Voice),
            ("Do you speak Hindi?", Topic::Languages),
            ("How accurate are you?", Topic::Trust),
            ("which version is this", Topic::Version),
            ("are you free?", Topic::Cost),
            ("thank you so much", Topic::Thanks),
            ("Good morning!", Topic::Greeting),
        ] {
            assert!(about(question, &FACTS).is_some(), "{question}");
            assert!(
                topics(question).contains(&topic),
                "{question} {:?}",
                topics(question)
            );
        }
    }

    #[test]
    fn questions_about_documents_and_requests_are_left_alone() {
        for question in [
            "Who built the shed?",
            "Who made the offer?",
            "what can you do about the leak",
            "What are the features of the boiler?",
            "What are your opening hours?",
            "Who is the owner of the flat?",
            "Can you update the lease to 2026?",
            "Can you rename the lease to Home?",
            "delete",
            "Rename these files by date",
            "move the files in Downloads",
            "What is the version of the contract?",
            "How much does it cost?",
            "Is the deposit safe?",
            "hello world",
            "Is my data plan unlimited?",
            "What can you do? And how much is the rent?",
            "tell me",
            "",
            "?",
            "किसने मकान बनाया?",
            "What is the capital of France?",
        ] {
            assert_eq!(about(question, &FACTS), None, "{question}");
        }
        // Every question of the test set is for the documents.
        for question in nearfold_answer_eval::TestSet::load().questions {
            assert_eq!(
                about(&question.question, &FACTS),
                None,
                "{}",
                question.question
            );
        }
    }

    #[test]
    fn several_questions_get_several_answers() {
        // As people type and speak, without a mark between them.
        let said = "what are your caapablites what can you do who built you etc can you update this etc etc";
        assert_eq!(
            about(said, &FACTS).unwrap(),
            [Topic::Abilities, Topic::Maker, Topic::Edit]
                .map(|topic| topic.in_english(&FACTS))
                .join("\n\n")
        );
        let said = about("Hi! Who are you and who built you?", &FACTS).unwrap();
        assert!(said.starts_with("I’m Nearfold") && said.contains("Anurag Handique"));
    }

    #[test]
    fn answers_hold_what_is_true_now() {
        assert!(
            about("which version are you", &FACTS)
                .unwrap()
                .contains("1.2.3")
        );
        assert!(
            about("which model do you use", &FACTS)
                .unwrap()
                .contains("Gemma 4 E2B")
        );
        let none = Facts {
            model: None,
            ..FACTS
        };
        assert!(
            about("which model do you use", &none)
                .unwrap()
                .contains("No AI model")
        );
        assert!(about("तुम कौन हो?", &FACTS).unwrap().contains("हूँ"));
    }

    #[test]
    fn a_long_message_ends_soon() {
        let started = std::time::Instant::now();
        assert_eq!(about(&"and what can you do ".repeat(50), &FACTS), None);
        assert_eq!(about(&"what can you do ".repeat(500), &FACTS), None);
        assert!(started.elapsed().as_secs() < 2);
    }
}
