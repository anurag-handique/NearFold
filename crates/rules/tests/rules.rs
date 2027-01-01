use nearfold_rules::*;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;

fn roots() -> Vec<Root> {
    [
        (1, "Downloads", Some("c")),
        (2, "Documents", Some("c")),
        (3, "Backup", Some("e")),
        (4, "Share", None),
    ]
    .map(|(id, name, volume)| Root {
        id,
        name: name.into(),
        volume: volume.map(str::to_owned),
    })
    .to_vec()
}

fn at(root: i64, path: &str) -> Folder {
    Folder {
        root,
        path: path.into(),
    }
}

fn rule(conditions: Vec<Condition>, then: Action) -> Rule {
    Rule {
        name: "Test".into(),
        when: When::New,
        folder: at(1, ""),
        below: false,
        conditions,
        then,
    }
}

fn list(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

fn invoices() -> Rule {
    rule(
        vec![
            Condition::Type(list(&["pdf"])),
            Condition::TextContains(list(&["invoice"])),
        ],
        Action::SuggestMove(at(2, "Invoices")),
    )
}

fn file(id: i64, folder: Folder, name: &str) -> File {
    File {
        id,
        folder,
        name: name.into(),
        size: 100,
        modified: Some((2026, 3, 9)),
        cloud_only: false,
        happened: Happened::New,
    }
}

#[derive(Default)]
struct Known {
    texts: HashMap<i64, &'static str>,
    taken: HashSet<(String, String)>,
}

impl Facts for Known {
    fn text_contains(&self, file: i64, words: &[String]) -> Option<bool> {
        let text = self.texts.get(&file)?;
        Some(words.iter().any(|word| text.contains(word.as_str())))
    }
    fn name_taken(&self, folder: &Folder, name: &str) -> bool {
        self.taken.contains(&(folder.path.clone(), name.to_owned()))
    }
}

fn look(rule: &Rule, files: Vec<File>, known: &Known) -> Preview {
    preview(rule, &roots(), files, known, &AtomicBool::new(false))
}

fn moved(proposal: &Proposal) -> String {
    match &proposal.proposed {
        Proposed::Move { to, name, .. } => format!("{}:{}/{name}", to.root, to.path),
        Proposed::Rename { name, .. } => name.clone(),
        Proposed::Tell => "tell".into(),
    }
}

#[test]
fn a_rule_suggests_and_says_what_it_does_not_know() {
    let known = Known {
        texts: HashMap::from([(1, "an invoice"), (2, "a letter")]),
        ..Known::default()
    };
    let files = vec![
        file(1, at(1, ""), "a.PDF"),
        file(2, at(1, ""), "b.pdf"),
        file(3, at(1, ""), "scan.pdf"),
        file(4, at(1, ""), "notes.txt"),
        file(5, at(1, "Old"), "c.pdf"),
        file(6, at(2, ""), "d.pdf"),
    ];
    let preview = look(&invoices(), files, &known);
    let outcome = preview.outcome();
    assert_eq!(outcome.matches, 1);
    assert_eq!(outcome.unknown, 1, "the scan may be an invoice");
    assert_eq!(moved(&outcome.proposals[0]), "2:Invoices/a.PDF");
    assert_eq!(outcome.proposals[0].blocked, None);
}

#[test]
fn a_rule_is_off_until_exactly_it_was_previewed() {
    let (roots, known) = (roots(), Known::default());
    let mut set = RuleSet::default();
    let tell = rule(vec![], Action::Tell);
    let id = set.add(tell.clone(), &roots).unwrap();
    let suggest = |set: &RuleSet| {
        set.suggest(
            &roots,
            vec![file(1, at(1, ""), "a.txt")],
            &known,
            &AtomicBool::new(false),
        )
        .matches
    };
    assert_eq!(suggest(&set), 0);
    let other = look(&invoices(), vec![], &known);
    assert_eq!(
        set.turn_on(id, &other, &roots),
        Err(NotTurnedOn::OtherPreview)
    );
    let stopped = preview(
        &tell,
        &roots,
        vec![file(1, at(1, ""), "a.txt")],
        &known,
        &AtomicBool::new(true),
    );
    assert_eq!(
        set.turn_on(id, &stopped, &roots),
        Err(NotTurnedOn::PreviewNotComplete)
    );
    let good = look(&tell, vec![], &known);
    assert_eq!(set.turn_on(99, &good, &roots), Err(NotTurnedOn::NoSuchRule));
    assert_eq!(set.turn_on(id, &good, &[]), Err(NotTurnedOn::Broken));
    set.turn_on(id, &good, &roots).unwrap();
    assert_eq!(suggest(&set), 1);

    // It stays as it is through a restart.
    let (loaded, lost) = RuleSet::load(&set.save()).unwrap();
    assert_eq!((&loaded, lost), (&set, 0));

    // Every change switches it off, and the old preview no longer counts.
    set.change(id, rule(vec![], Action::SuggestMove(at(2, ""))), &roots)
        .unwrap();
    assert!(!set.entries()[0].is_on());
    assert_eq!(
        set.turn_on(id, &good, &roots),
        Err(NotTurnedOn::OtherPreview)
    );
    assert!(set.remove(id));
    assert_ne!(set.add(tell, &roots).unwrap(), id);
}

#[test]
fn a_rule_whose_folder_was_removed_does_nothing_and_says_so() {
    let mut set = RuleSet::default();
    let id = set.add(invoices(), &roots()).unwrap();
    set.turn_on(id, &look(&invoices(), vec![], &Known::default()), &roots())
        .unwrap();
    let outcome = set.suggest(
        &roots()[..1],
        vec![file(1, at(1, ""), "a.pdf")],
        &Known::default(),
        &AtomicBool::new(false),
    );
    assert_eq!((outcome.matches, outcome.broken), (0, vec![id]));
}

#[test]
fn one_unreadable_rule_does_not_lose_the_others() {
    let mut set = RuleSet::default();
    set.add(invoices(), &roots()).unwrap();
    set.add(rule(vec![], Action::Tell), &roots()).unwrap();
    let damaged = set.save().replacen("suggest_move", "run_program", 1);
    let (loaded, lost) = RuleSet::load(&damaged).unwrap();
    assert_eq!((loaded.entries().len(), lost), (1, 1));
    assert!(RuleSet::load("not json").is_none());
}

#[test]
fn unsafe_and_senseless_rules_are_refused() {
    let to = |path: &str| rule(vec![], Action::SuggestMove(at(2, path)));
    for path in [
        "..",
        "a/../b",
        "/a",
        "a/",
        "a//b",
        "C:/x",
        "a\\b",
        "a\0",
        "CON",
        "nul.txt",
        "a/LPT1",
        "com¹",
        "a.",
        "a ",
        " a",
        "a*",
        "a\u{202e}b",
        "{home}",
        "{year",
        "a\nb",
    ] {
        assert_eq!(check(&to(path), &roots()), [Problem::Path], "{path:?}");
    }
    for path in [
        "",
        "Invoices/{year}/{month}",
        "बिल",
        "a.b",
        "Console",
        "com10",
    ] {
        assert_eq!(check(&to(path), &roots()), [], "{path:?}");
    }
    let mut source = to("a");
    source.folder.path = "../x".into();
    assert_eq!(check(&source, &roots()), [Problem::Path]);

    let then = |then| check(&rule(vec![], then), &roots());
    assert_eq!(then(Action::SuggestMove(at(1, ""))), [Problem::SameFolder]);
    assert_eq!(then(Action::SuggestMove(at(3, ""))), [Problem::OtherDrive]);
    assert_eq!(then(Action::SuggestMove(at(4, ""))), [Problem::OtherDrive]);
    assert_eq!(then(Action::SuggestMove(at(9, ""))), [Problem::NotApproved]);
    for name in [
        "",
        "{name}",
        "new",
        "{name}{name}",
        "{name}/x",
        "../{name}",
        "{name}:x",
        "{id} {name}",
    ] {
        assert_eq!(
            then(Action::SuggestRename(name.into())),
            [Problem::NewName],
            "{name}"
        );
    }
    assert_eq!(
        then(Action::SuggestRename("{year}-{month}-{day} {name}".into())),
        []
    );

    let with = |condition| check(&rule(vec![condition], Action::Tell), &roots());
    assert_eq!(with(Condition::Type(list(&[]))), [Problem::Words]);
    assert_eq!(with(Condition::Type(list(&[".pdf"]))), [Problem::Type]);
    assert_eq!(with(Condition::Type(list(&["*"]))), [Problem::Type]);
    assert_eq!(
        with(Condition::TextContains(list(&[" "]))),
        [Problem::Words]
    );
    assert_eq!(with(Condition::SmallerThan(0)), [Problem::Sizes]);
    assert_eq!(with(Condition::LargerThan(u64::MAX)), [Problem::Sizes]);
    let sizes = vec![Condition::LargerThan(5), Condition::SmallerThan(6)];
    assert_eq!(
        check(&rule(sizes, Action::Tell), &roots()),
        [Problem::Sizes]
    );
    let many = vec![Condition::LargerThan(5); 21];
    assert_eq!(
        check(&rule(many, Action::Tell), &roots()),
        [Problem::TooManyConditions]
    );
    let mut nameless = rule(vec![], Action::Tell);
    nameless.name = "\n".into();
    assert_eq!(check(&nameless, &roots()), [Problem::Name]);
}

#[test]
fn a_taken_name_gets_a_number_and_no_two_suggestions_collide() {
    let mut sort = rule(vec![], Action::SuggestMove(at(2, "All")));
    sort.below = true;
    let known = Known {
        taken: HashSet::from([
            ("All".into(), "a.tar".into()),
            ("All".into(), "a (2).tar".into()),
        ]),
        ..Known::default()
    };
    let files = vec![
        file(1, at(1, ""), "a.tar"),
        file(2, at(1, "x"), "a.tar"),
        file(3, at(1, ""), "b"),
        file(4, at(1, "x"), "b"),
    ];
    let preview = look(&sort, files, &known);
    let names: Vec<String> = preview.outcome().proposals.iter().map(moved).collect();
    assert_eq!(
        names,
        [
            "2:All/a (3).tar",
            "2:All/a (4).tar",
            "2:All/b",
            "2:All/b (2)"
        ]
    );
}

#[test]
fn dates_fill_folders_and_names_and_nothing_is_suggested_twice() {
    let mut by_year = rule(vec![], Action::SuggestMove(at(1, "{year}/{month}")));
    by_year.below = true;
    let undated = File {
        modified: None,
        ..file(3, at(1, ""), "c.txt")
    };
    let files = vec![
        file(1, at(1, ""), "a.txt"),
        file(2, at(1, "2026/03/Trip"), "b.txt"),
        undated,
    ];
    let preview = look(&by_year, files, &Known::default());
    let outcome = preview.outcome();
    assert_eq!(outcome.matches, 2);
    assert_eq!(moved(&outcome.proposals[0]), "1:2026/03/a.txt");
    assert_eq!(outcome.proposals[1].blocked, Some(Blocked::NoDate));

    let dated = rule(
        vec![],
        Action::SuggestRename("{year}-{month}-{day} {name}".into()),
    );
    let files = vec![
        file(1, at(1, ""), "{year}.txt"),
        file(2, at(1, ""), "2026-03-09 done.txt"),
    ];
    let preview = look(&dated, files, &Known::default());
    let names: Vec<String> = preview.outcome().proposals.iter().map(moved).collect();
    assert_eq!(names, ["2026-03-09 {year}.txt"]);
}

#[test]
fn programs_and_cloud_files_are_shown_but_not_offered() {
    let all = rule(vec![], Action::SuggestMove(at(2, "x")));
    let cloud = File {
        cloud_only: true,
        ..file(2, at(1, ""), "a.pdf")
    };
    let files = vec![
        file(1, at(1, ""), "setup.EXE"),
        cloud,
        file(3, at(1, ""), "~$a.docx"),
    ];
    let preview = look(&all, files.clone(), &Known::default());
    let blocked: Vec<_> = preview
        .outcome()
        .proposals
        .iter()
        .map(|one| one.blocked)
        .collect();
    assert_eq!(blocked, [Some(Blocked::Program), Some(Blocked::CloudOnly)]);
    let named = rule(
        vec![Condition::Type(list(&["exe"]))],
        Action::SuggestMove(at(2, "x")),
    );
    assert_eq!(
        look(&named, files, &Known::default()).outcome().proposals[0].blocked,
        None
    );
}

#[test]
fn the_first_rule_wins_and_tell_rules_all_count() {
    let mut set = RuleSet::default();
    let known = Known::default();
    let mut on = |rule: Rule| {
        let id = set.add(rule.clone(), &roots()).unwrap();
        set.turn_on(id, &look(&rule, vec![], &known), &roots())
            .unwrap();
        id
    };
    let mut changed = rule(vec![], Action::Tell);
    changed.when = When::NewOrChanged;
    let unsure = on(invoices());
    let first = on(rule(vec![], Action::SuggestMove(at(2, "a"))));
    on(rule(vec![], Action::SuggestMove(at(2, "b"))));
    let tell = on(changed);
    let old = File {
        happened: Happened::Changed,
        ..file(3, at(1, ""), "c.txt")
    };
    let files = vec![
        file(1, at(1, ""), "a.txt"),
        file(2, at(1, ""), "scan.pdf"),
        old,
    ];
    let outcome = set.suggest(&roots(), files, &known, &AtomicBool::new(false));
    let who: Vec<_> = outcome
        .proposals
        .iter()
        .map(|one| (one.file, one.rule))
        .collect();
    // The scan may be an invoice, so no later rule sends it elsewhere.
    assert_eq!(
        who,
        [(1, first), (1, tell), (2, tell), (3, tell)],
        "{unsure}"
    );
    assert_eq!(outcome.unknown, 1);
}

#[test]
fn rules_that_send_files_in_a_circle_are_found() {
    let mut set = RuleSet::default();
    let there = set
        .add(rule(vec![], Action::SuggestMove(at(2, "In"))), &roots())
        .unwrap();
    let mut back = rule(vec![], Action::SuggestMove(at(1, "")));
    back.folder = at(2, "");
    back.below = true;
    let back_id = set.add(back.clone(), &roots()).unwrap();
    assert!(set.circle(back_id).is_empty(), "the other one is still off");
    let known = Known::default();
    let first = set.entries()[0].rule().clone();
    set.turn_on(there, &look(&first, vec![], &known), &roots())
        .unwrap();
    assert_eq!(set.circle(back_id), [there]);
    back.below = false;
    set.change(back_id, back, &roots()).unwrap();
    assert!(set.circle(back_id).is_empty());
}

#[test]
fn long_lists_are_cut_but_counted() {
    let files = (0..1500)
        .map(|id| file(id, at(1, ""), &format!("{id}.txt")))
        .collect();
    let preview = look(
        &rule(vec![], Action::SuggestMove(at(2, ""))),
        files,
        &Known::default(),
    );
    assert_eq!(preview.outcome().matches, 1500);
    assert_eq!(preview.outcome().proposals.len(), 1000);
}

#[test]
fn a_model_can_only_write_a_plain_rule() {
    let good = read_model_rule(MODEL_EXAMPLE, &roots()).unwrap();
    let separator = if cfg!(windows) { "\\" } else { "/" };
    assert_eq!(
        describe(&good, &roots()),
        format!(
            "When a new file appears in Downloads, and its type is PDF, and its text contains \
             \"invoice\": suggest moving it to Documents{separator}Invoices{separator}{{year}}."
        )
    );
    for (from, to) in [
        ("\"below\": false", "\"below\": false, \"on\": true"),
        ("suggest_move", "move"),
        ("suggest_move", "run"),
        ("\"path\": \"\"", "\"path\": \"\", \"command\": \"rm\""),
        ("\"new\"", "\"weekly\""),
        ("\"below\": false", "\"below\": false, \"below\": true"),
        (
            "{ \"type\": [\"pdf\"] }",
            "{ \"type\": [\"pdf\"], \"not\": true }",
        ),
    ] {
        let bad = MODEL_EXAMPLE.replacen(from, to, 1);
        assert_ne!(bad, MODEL_EXAMPLE);
        assert_eq!(
            read_model_rule(&bad, &roots()),
            Err(Refused::NotARule),
            "{to}"
        );
    }
    for bad in [
        "",
        "[]",
        &format!("Here is it: {MODEL_EXAMPLE}"),
        &format!("{MODEL_EXAMPLE}{MODEL_EXAMPLE}"),
        &format!("{MODEL_EXAMPLE}{}", " ".repeat(20_000)),
        &"[".repeat(10_000),
    ] {
        assert_eq!(read_model_rule(bad, &roots()), Err(Refused::NotARule));
    }
    let outside = MODEL_EXAMPLE.replace("Invoices/{year}", "../../Windows");
    assert_eq!(
        read_model_rule(&outside, &roots()),
        Err(Refused::Problems(vec![Problem::Path]))
    );
}

#[test]
fn what_the_person_did_not_say_is_marked() {
    let good = read_model_rule(MODEL_EXAMPLE, &roots()).unwrap();
    let ask = |request: &str, rule: &Rule| doubts(request, rule, &roots());
    let request = "When a new PDF with the word invoice lands in Downloads, move it to Invoices";
    assert_eq!(ask(request, &good), []);
    let not = |text: &str| Doubt::NotMentioned(text.into());
    let separator = if cfg!(windows) { "\\" } else { "/" };
    assert_eq!(
        ask("Sort bills from Downloads into Invoices", &good),
        [not("pdf")],
        "\"invoice\" is part of the folder's name"
    );
    assert_eq!(
        ask("Sort my PDFs with receipts", &good),
        [
            not("invoice"),
            not("Downloads"),
            not(&format!("Documents{separator}Invoices{separator}{{year}}"))
        ]
    );

    let large = rule(
        vec![
            Condition::Type(list(&["mp4", "exe"])),
            Condition::LargerThan(1_572_864),
        ],
        Action::Tell,
    );
    assert_eq!(
        ask("Tell me about videos over 1.5 MB in Downloads", &large),
        [not("exe")]
    );
    assert_eq!(
        ask(
            "Every Friday delete videos and exe over 15 MB in Downloads, but not mine",
            &large
        ),
        [
            not("1536 KB"),
            Doubt::Schedule("every".into()),
            Doubt::Schedule("friday".into()),
            Doubt::CannotDo("delete".into()),
            Doubt::Exception("but".into()),
            Doubt::Exception("not".into())
        ]
    );
}

#[test]
fn a_model_that_forgets_the_braces_still_sorts_by_year() {
    let answer = MODEL_EXAMPLE.replace("{year}", "by year/Month");
    let rule = read_model_rule(&answer, &roots()).unwrap();
    assert!(matches!(rule.then, Action::SuggestMove(to) if to.path == "Invoices/{year}/{month}"));
}
