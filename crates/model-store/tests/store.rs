mod common;

use common::{Desk, Gguf, import, verify};
use nearfold_model_store::{Checksum, ChecksumStatus, Error, Phase, Problem, Store};
use std::cell::Cell;
use std::fs;
use std::path::Path;

/// Calculated with another program (Python), so that the store is not compared with itself.
const LICENSED_SHA256: &str = "67bf5e99b076d02adbab7cb3b52cd3224dc73d2fa06904a5da29b0d116d2c7ce";

#[test]
fn a_model_is_shown_imported_listed_checked_and_removed() {
    let desk = Desk::new();
    let bytes = Gguf::licensed().bytes();
    let original = desk.file("My model.gguf", &bytes);
    let store = desk.store();

    let preview = store.examine(&original).unwrap();
    assert_eq!(preview.file_name, "My model.gguf");
    assert_eq!(preview.title.as_deref(), Some("Made-up model"));
    assert_eq!(preview.size, bytes.len() as u64);
    assert_eq!(preview.licence.to_string(), "apache-2.0");
    assert_eq!(preview.destination, desk.store_path().join("models"));
    assert_eq!(preview.space.model, bytes.len() as u64);
    assert!(preview.space.free.is_some());
    desk.assert_tidy(0);

    let mut steps = Vec::new();
    let expected = LICENSED_SHA256.parse().unwrap();
    let imported = store
        .import(&preview, Some(expected), &|| false, &mut |step| {
            steps.push(step);
        })
        .unwrap();
    assert!(!imported.already_there);
    let model = imported.model;
    assert_eq!(model.id, expected);
    assert_eq!(model.expected_checksum, ChecksumStatus::Matched);
    assert!(model.imported_at.is_some());
    for phase in [Phase::Copying, Phase::Checking] {
        let done: Vec<u64> = steps
            .iter()
            .filter(|step| step.phase == phase)
            .map(|step| step.done)
            .collect();
        assert!(done.len() > 1 && done.is_sorted());
        assert_eq!(done.last(), Some(&(bytes.len() as u64)));
    }

    assert_eq!(store.list().unwrap().models, std::slice::from_ref(&model));
    assert_eq!(fs::read(store.path(model.id).unwrap()).unwrap(), bytes);
    assert_eq!(verify(&store, model.id), Ok(true));
    desk.assert_tidy(1);

    store.remove(model.id).unwrap();
    desk.assert_tidy(0);
    assert_eq!(fs::read(&original).unwrap(), bytes);
    assert_eq!(store.remove(model.id), Err(Error::NoSuchModel));
    assert_eq!(verify(&store, model.id), Err(Error::NoSuchModel));
    assert_eq!(store.path(model.id), Err(Error::NoSuchModel));
}

#[test]
fn a_missing_licence_and_checksum_are_unknown() {
    let desk = Desk::new();
    let original = desk.file("a.gguf", &Gguf::new().bytes());
    let store = desk.store();
    let preview = store.examine(&original).unwrap();
    assert!(preview.licence.is_unknown());
    assert_eq!(preview.licence.to_string(), "unknown");
    assert_eq!(preview.title, None);

    let model = import(&store, &preview, None).unwrap().model;
    assert_eq!(model.expected_checksum, ChecksumStatus::Unknown);
    assert_eq!(model.expected_checksum.to_string(), "unknown");
    assert_eq!(model.licence.to_string(), "unknown");
}

#[test]
fn a_named_licence_is_shown_in_full() {
    let desk = Desk::new();
    let file = Gguf::new()
        .with_text("general.license", "other")
        .with_text("general.license.name", "Made-up terms\u{202e}")
        .with_text("general.license.link", "https://nearfold.invalid/terms");
    let preview = desk
        .store()
        .examine(&desk.file("a.gguf", &file.bytes()))
        .unwrap();
    assert_eq!(
        preview.licence.to_string(),
        "other, Made-up terms, https://nearfold.invalid/terms"
    );
}

#[test]
fn a_wrong_checksum_leaves_nothing_behind() {
    let desk = Desk::new();
    let original = desk.file("a.gguf", &Gguf::licensed().bytes());
    let store = desk.store();
    let preview = store.examine(&original).unwrap();
    let wrong: Checksum = "0".repeat(64).parse().unwrap();
    assert_eq!(
        import(&store, &preview, Some(wrong)),
        Err(Error::ChecksumMismatch)
    );
    desk.assert_tidy(0);
    assert!(original.exists());
}

#[test]
fn cancelling_at_any_moment_leaves_nothing_behind() {
    let desk = Desk::new();
    let bytes = Gguf::licensed().bytes();
    let original = desk.file("a.gguf", &bytes);
    let store = desk.store();
    let preview = store.examine(&original).unwrap();
    let mut cancelled = 0;
    for allowed in 0.. {
        let asked = Cell::new(0);
        let result = store.import(
            &preview,
            None,
            &|| asked.replace(asked.get() + 1) >= allowed,
            &mut |_| {},
        );
        if result.is_ok() {
            break;
        }
        assert_eq!(result, Err(Error::Cancelled));
        desk.assert_tidy(0);
        cancelled += 1;
    }
    // Both passes over three blocks, and once more before the model appears.
    assert!(cancelled >= 7, "{cancelled}");
    desk.assert_tidy(1);
    assert_eq!(fs::read(original).unwrap(), bytes);
}

#[test]
fn a_file_that_changed_since_it_was_shown_is_refused() {
    let desk = Desk::new();
    let original = desk.file("a.gguf", &Gguf::licensed().bytes());
    let store = desk.store();

    let preview = store.examine(&original).unwrap();
    let mut other = Gguf::licensed();
    other.data.push(1);
    fs::write(&original, other.bytes()).unwrap();
    assert_eq!(import(&store, &preview, None), Err(Error::Changed));

    // The same size and time, but another licence.
    let preview = store.examine(&original).unwrap();
    let time = fs::metadata(&original).unwrap().modified().unwrap();
    let mut other = Gguf::new()
        .with_text("general.name", "Made-up model")
        .with_text("general.license", "unfree-2.0");
    other.data.push(1);
    fs::write(&original, other.bytes()).unwrap();
    fs::File::options()
        .write(true)
        .open(&original)
        .unwrap()
        .set_modified(time)
        .unwrap();
    assert_eq!(import(&store, &preview, None), Err(Error::Changed));

    // Longer while it is being copied.
    let preview = store.examine(&original).unwrap();
    let result = store.import(&preview, None, &|| false, &mut |_| {
        use std::io::Write;
        let mut file = fs::File::options().append(true).open(&original).unwrap();
        file.write_all(b"more").unwrap();
    });
    assert_eq!(result, Err(Error::Changed));

    fs::remove_file(&original).unwrap();
    assert_eq!(import(&store, &preview, None), Err(Error::NotFound));
    desk.assert_tidy(0);
}

#[test]
fn the_same_file_is_kept_once_and_can_gain_a_checksum() {
    let desk = Desk::new();
    let bytes = Gguf::licensed().bytes();
    let store = desk.store();
    let first = store.examine(&desk.file("a.gguf", &bytes)).unwrap();
    let second = store.examine(&desk.file("b.gguf", &bytes)).unwrap();
    let id = import(&store, &first, None).unwrap().model.id;

    let again = import(&store, &second, None).unwrap();
    assert!(again.already_there);
    assert_eq!(again.model.file_name, "a.gguf");
    assert_eq!(again.model.expected_checksum, ChecksumStatus::Unknown);

    let again = import(&store, &second, Some(id)).unwrap();
    assert!(again.already_there);
    assert_eq!(again.model.expected_checksum, ChecksumStatus::Matched);
    assert_eq!(store.list().unwrap().models, [again.model]);
    desk.assert_tidy(1);
}

#[test]
fn removing_one_model_keeps_the_others() {
    let desk = Desk::new();
    let store = desk.store();
    let mut ids = Vec::new();
    for name in ["b.gguf", "a.gguf"] {
        let file = Gguf::new().with_text("general.name", name).bytes();
        let preview = store.examine(&desk.file(name, &file)).unwrap();
        ids.push(import(&store, &preview, None).unwrap().model.id);
    }
    let names: Vec<String> = store
        .list()
        .unwrap()
        .models
        .into_iter()
        .map(|model| model.file_name)
        .collect();
    assert_eq!(names, ["a.gguf", "b.gguf"]);
    store.remove(ids[0]).unwrap();
    assert_eq!(store.list().unwrap().models[0].id, ids[1]);
    assert_eq!(verify(&store, ids[1]), Ok(true));
}

#[test]
fn damage_from_outside_is_found_and_importing_again_repairs_it() {
    type Damage = fn(&Path);
    let cases: [(Damage, Option<Problem>); 5] = [
        (
            |folder| fs::remove_file(folder.join("model.gguf")).unwrap(),
            Some(Problem::Missing),
        ),
        (
            |folder| fs::write(folder.join("model.gguf"), "short").unwrap(),
            Some(Problem::WrongSize),
        ),
        (
            |folder| fs::remove_file(folder.join("record.json")).unwrap(),
            Some(Problem::Record),
        ),
        (
            |folder| fs::write(folder.join("record.json"), "{").unwrap(),
            Some(Problem::Record),
        ),
        // The size is still right, so only reading the whole file shows it.
        (
            |folder| {
                let path = folder.join("model.gguf");
                let mut bytes = fs::read(&path).unwrap();
                *bytes.last_mut().unwrap() ^= 1;
                fs::write(path, bytes).unwrap();
            },
            None,
        ),
    ];
    for (damage, problem) in cases {
        let desk = Desk::new();
        let store = desk.store();
        let bytes = Gguf::licensed().bytes();
        let preview = store.examine(&desk.file("a.gguf", &bytes)).unwrap();
        let id = import(&store, &preview, None).unwrap().model.id;
        damage(&desk.store_path().join("models").join(id.to_string()));

        let listing = store.list().unwrap();
        match problem {
            Some(problem) => {
                assert!(listing.models.is_empty());
                assert_eq!(
                    (listing.broken[0].id, listing.broken[0].problem),
                    (id, problem)
                );
                assert_eq!(store.path(id), Err(Error::Damaged));
            }
            None => assert!(listing.broken.is_empty()),
        }
        assert_eq!(verify(&store, id), Ok(false));

        let imported = import(&store, &preview, None).unwrap();
        assert!(!imported.already_there);
        assert_eq!(verify(&store, id), Ok(true));
        desk.assert_tidy(1);

        damage(&desk.store_path().join("models").join(id.to_string()));
        store.remove(id).unwrap();
        desk.assert_tidy(0);
    }
}

#[test]
fn files_that_are_not_ours_are_never_deleted() {
    let desk = Desk::new();
    let store = desk.store();
    let preview = store
        .examine(&desk.file("a.gguf", &Gguf::new().bytes()))
        .unwrap();
    let id = import(&store, &preview, None).unwrap().model.id;
    let models = desk.store_path().join("models");
    let inside = models.join(id.to_string()).join("mine.gguf");
    let beside = models.join("mine.gguf");
    let waiting = desk.store_path().join("incoming").join("mine.gguf");
    for path in [&inside, &beside, &waiting] {
        fs::write(path, "mine").unwrap();
    }
    assert_eq!(store.remove(id), Err(Error::UnexpectedFiles));
    assert_eq!(desk.store().list().unwrap().models.len(), 1);
    fs::remove_file(inside).unwrap();
    store.remove(id).unwrap();
    assert!(beside.exists() && waiting.exists());
}

#[test]
fn only_one_change_at_a_time() {
    let desk = Desk::new();
    let store = desk.store();
    let preview = store
        .examine(&desk.file("a.gguf", &Gguf::new().bytes()))
        .unwrap();
    let mut tried = false;
    let id = store
        .import(&preview, None, &|| false, &mut |_| {
            // Opening the store again must not clean up the import that is running.
            let other = desk.store();
            assert_eq!(import(&other, &preview, None), Err(Error::Busy));
            let id = "0".repeat(64).parse().unwrap();
            assert_eq!(other.remove(id), Err(Error::Busy));
            assert!(other.list().unwrap().models.is_empty());
            tried = true;
        })
        .unwrap()
        .model
        .id;
    assert!(tried);
    assert_eq!(verify(&store, id), Ok(true));
}

#[test]
fn the_store_needs_a_full_path_and_real_folders() {
    assert!(matches!(
        Store::open(Path::new("models")),
        Err(Error::StoreFailed)
    ));
    let desk = Desk::new();
    let file = desk.file("file", b"");
    assert!(matches!(Store::open(&file), Err(Error::StoreFailed)));

    #[cfg(unix)]
    {
        let store = desk.store();
        let elsewhere = desk.folder.path().join("user");
        for part in ["models", "incoming"] {
            let path = desk.store_path().join(part);
            fs::remove_dir(&path).unwrap();
            std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
            assert_eq!(store.list(), Err(Error::StoreFailed));
            let id = "0".repeat(64).parse().unwrap();
            assert_eq!(store.remove(id), Err(Error::StoreFailed));
            assert!(Store::open(&desk.store_path()).is_err());
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
        }
        assert_eq!(common::names(&elsewhere), ["file"]);
    }
}

#[test]
fn errors_and_debug_output_hold_no_paths_or_names() {
    let desk = Desk::new();
    let store = desk.store();
    let file = Gguf::new()
        .with_text("general.name", "SECRET title")
        .with_text("general.license", "SECRET licence");
    let preview = store
        .examine(&desk.file("SECRET.gguf", &file.bytes()))
        .unwrap();
    let imported = import(&store, &preview, None).unwrap();
    let missing = store
        .examine(&desk.store_path().join("SECRET"))
        .unwrap_err();
    let folder = desk.folder.path().file_name().unwrap().to_str().unwrap();
    for output in [
        format!("{store:?}"),
        format!("{preview:?}"),
        format!("{imported:?}"),
        format!("{:?}", store.list().unwrap()),
        format!("{missing} {missing:?}"),
    ] {
        assert!(
            !output.contains("SECRET") && !output.contains(folder),
            "{output}"
        );
    }
}

#[test]
fn a_downloaded_file_is_moved_in_only_when_it_matches() {
    let desk = Desk::new();
    let bytes = Gguf::licensed().bytes();
    let store = desk.store();
    let expected: Checksum = LICENSED_SHA256.parse().unwrap();

    let file = desk.file("download", &bytes);
    let cancelled = store.adopt(&file, "model.gguf", expected, &|| true, &mut |_| {});
    assert_eq!(cancelled.unwrap_err(), Error::Cancelled);
    assert!(file.exists(), "a cancelled check keeps the download");

    let imported = store
        .adopt(&file, "model.gguf", expected, &|| false, &mut |_| {})
        .unwrap();
    assert_eq!(imported.model.expected_checksum, ChecksumStatus::Matched);
    assert_eq!(imported.model.file_name, "model.gguf");
    assert!(!file.exists(), "moved, so no second copy takes space");
    assert!(verify(&store, expected).unwrap());
    desk.assert_tidy(1);

    let mut wrong = bytes;
    *wrong.last_mut().unwrap() ^= 1;
    let file = desk.file("download", &wrong);
    let refused = store.adopt(&file, "model.gguf", expected, &|| false, &mut |_| {});
    assert_eq!(refused.unwrap_err(), Error::ChecksumMismatch);
    assert!(!file.exists(), "a wrong file is deleted");
    desk.assert_tidy(1);
}
