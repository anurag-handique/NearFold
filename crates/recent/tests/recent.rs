use nearfold_recent::*;

const SECOND: i64 = 1_000_000_000;
const HOUR: i64 = 3600 * SECOND;
const DAY: i64 = 24 * HOUR;
/// Monday 4 January 2027, 12:00 UTC.
const NOW: i64 = 1_799_064_000 * SECOND;

fn file(id: i64, folder: &str, name: &str, modified_ns: i64) -> File {
    File {
        id,
        root_id: 1,
        root: r"C:\Made up\Docs".into(),
        folder: folder.into(),
        name: name.into(),
        modified_ns: Some(modified_ns),
        ..File::default()
    }
}

fn windows() -> Rules {
    Rules::for_system(true)
}

fn ids(groups: &[Group]) -> Vec<(Period, Vec<i64>)> {
    groups
        .iter()
        .map(|group| {
            (
                group.period,
                group.items.iter().map(|item| item.id).collect(),
            )
        })
        .collect()
}

#[test]
fn newest_first_in_groups_by_local_day() {
    let files = [
        file(1, "", "old.txt", NOW - 20 * DAY),
        file(2, "", "morning.txt", NOW - HOUR),
        file(3, "", "last-night.txt", NOW - 13 * HOUR),
        file(4, "", "last-week.txt", NOW - 4 * DAY),
        file(5, "", "too-old.txt", NOW - 31 * DAY),
    ];
    let utc = recent(&files, &windows(), &Options::new(NOW, 0));
    assert_eq!(
        ids(&utc),
        [
            (Period::Today, vec![2]),
            (Period::Yesterday, vec![3]),
            (Period::PastWeek, vec![4]),
            (Period::Earlier, vec![1]),
        ]
    );
    // Two hours east of UTC, 23:00 UTC is already the next day.
    let east = recent(&files, &windows(), &Options::new(NOW, 2 * 3600));
    assert_eq!(ids(&east)[0], (Period::Today, vec![2, 3]));
}

#[test]
fn dates_that_cannot_be_right_are_not_used() {
    let mut future = file(1, "", "future.txt", NOW + DAY);
    let mut epoch = file(2, "", "epoch.txt", 0);
    let mut none = file(3, "", "none.txt", 0);
    none.modified_ns = None;
    assert!(
        recent(
            &[future.clone(), epoch.clone(), none],
            &windows(),
            &Options::new(NOW, 0)
        )
        .is_empty()
    );
    // Another date of the same file can still be used.
    future.created_ns = Some(NOW - HOUR);
    epoch.opened_ns = Some(NOW - 2 * HOUR);
    let groups = recent(&[future, epoch], &windows(), &Options::new(NOW, 0));
    let kinds: Vec<Kind> = groups[0].items.iter().map(|item| item.kind).collect();
    assert_eq!(kinds, [Kind::Added, Kind::Opened]);
}

#[test]
fn added_changed_and_opened_are_told_apart() {
    let mut copied = file(1, "", "copied.txt", NOW - 100 * DAY);
    copied.created_ns = Some(NOW - HOUR);
    let mut edited = file(2, "", "edited.txt", NOW - 2 * HOUR);
    edited.created_ns = Some(NOW - 200 * DAY);
    let mut read = file(3, "", "read.txt", NOW - 100 * DAY);
    read.opened_ns = Some(NOW - 3 * HOUR);
    let groups = recent(&[copied, edited, read], &windows(), &Options::new(NOW, 0));
    let found: Vec<(i64, Kind)> = groups[0].items.iter().map(|i| (i.id, i.kind)).collect();
    assert_eq!(
        found,
        [(1, Kind::Added), (2, Kind::Changed), (3, Kind::Opened)]
    );
}

#[test]
fn ignored_and_private_places_never_show() {
    let mut rules = windows();
    rules.ignore(None, Ignore::FolderName("node_modules".into()));
    rules.ignore(None, Ignore::Extension("TMP".into()));
    rules.ignore(Some(2), Ignore::FolderName("Kept".into()));
    rules.ignore(None, Ignore::Path(r"C:\made up\docs\Skip\one.txt".into()));
    rules.private("C:/MADE UP/Docs/Diary");
    // The name of the approved folder itself does not count as a skipped name.
    rules.ignore(None, Ignore::FolderName("Docs".into()));
    let at = NOW - HOUR;
    let files = [
        file(1, "src/Node_Modules/x", "a.js", at),
        file(2, "", "b.tmp", at),
        file(3, "Skip", "one.txt", at),
        file(4, "Diary", "d.txt", at),
        file(5, "diary/2027", "e.txt", at),
        file(6, "", "~$report.docx", at),
        file(7, "", "Thumbs.db", at),
        file(8, "Diary notes", "f.txt", at),
        file(9, "Kept", "g.txt", at),
        file(10, "Skip", "two.txt", at),
    ];
    let groups = recent(&files, &rules, &Options::new(NOW, 0));
    let mut found: Vec<i64> = groups[0].items.iter().map(|item| item.id).collect();
    found.sort_unstable();
    assert_eq!(found, [8, 9, 10]);
}

#[test]
fn capitals_matter_outside_windows_and_a_private_file_stays_hidden() {
    let mut rules = Rules::for_system(false);
    rules.private("/home/made-up/Diary");
    let mut shown = file(1, "diary", "a.txt", NOW - HOUR);
    shown.root = "/home/made-up".into();
    let hidden = File {
        folder: "Diary".into(),
        ..shown.clone()
    };
    assert!(rules.allows(&shown));
    assert!(!rules.allows(&hidden));
    rules.private("/home/made-up/diary/a.txt");
    assert!(!rules.allows(&shown));
}

#[test]
fn a_copied_folder_does_not_fill_the_list() {
    let mut files: Vec<File> = (0..40)
        .map(|n| file(n, "Photos", &format!("{n:02}.jpg"), NOW - HOUR - n * SECOND))
        .collect();
    files.push(file(100, "", "letter.docx", NOW - 2 * HOUR));
    let mut opened = file(101, "Photos", "seen.jpg", NOW - 3 * HOUR);
    opened.opened_ns = Some(NOW - 3 * HOUR);
    files.push(opened);
    let groups = recent(&files, &windows(), &Options::new(NOW, 0));
    assert_eq!(
        ids(&groups),
        [(Period::Today, vec![0, 1, 2, 3, 4, 100, 101])]
    );
    assert_eq!(
        groups[0].more,
        [More {
            root_id: 1,
            folder: "Photos".into(),
            count: 35
        }]
    );
}

#[test]
fn the_limit_counts_all_groups_together() {
    let files: Vec<File> = (0..10)
        .map(|n| file(n, &format!("f{n}"), "a.txt", NOW - n * DAY))
        .collect();
    let mut options = Options::new(NOW, 0);
    options.limit = 3;
    let groups = recent(&files, &windows(), &options);
    assert_eq!(groups.iter().map(|g| g.items.len()).sum::<usize>(), 3);
    assert!(groups.iter().all(|group| !group.items.is_empty()));
}

#[test]
fn often_needs_two_opens_and_a_recent_one() {
    let opened = |id, opens, ago: i64| File {
        opens,
        opened_ns: Some(NOW - ago),
        ..file(id, "", "a.txt", NOW - 100 * DAY)
    };
    let files = [
        opened(1, 2, HOUR),
        opened(2, 9, DAY),
        opened(3, 1, HOUR),
        opened(4, 50, 40 * DAY),
    ];
    let found = often(&files, &windows(), &Options::new(NOW, 0));
    assert_eq!(found.iter().map(|item| item.id).collect::<Vec<_>>(), [2, 1]);
}
