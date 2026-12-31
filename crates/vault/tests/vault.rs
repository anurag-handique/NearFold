//! Vaults in temporary folders with made-up files. The most important ones stop the program at every step and look
//! whether anything was lost.

use nearfold_vault::{Cost, Item, Problem, STOP_AT, Secret, Vault, is_vault, opens};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

/// Far too little for a real vault. Good for tests that open hundreds.
const QUICK: Cost = Cost {
    memory_kib: 64,
    passes: 1,
    lanes: 1,
};
const PASSWORD: &str = "correct horse battery";
static NEVER: AtomicBool = AtomicBool::new(false);

struct Setup {
    temp: TempDir,
}

impl Setup {
    fn new() -> (Self, Vault, String) {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("out")).unwrap();
        let (vault, shown) = Vault::create(&temp.path().join("vault"), PASSWORD, QUICK).unwrap();
        (Self { temp }, vault, shown.to_string())
    }

    fn vault(&self) -> PathBuf {
        self.temp.path().join("vault")
    }

    fn out(&self) -> PathBuf {
        self.temp.path().join("out")
    }

    fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.temp.path().join(name);
        fs::write(&path, contents).unwrap();
        path
    }
}

fn add(vault: &mut Vault, path: &Path) -> Result<Item, Problem> {
    let name = path.file_name().unwrap().to_str().unwrap();
    vault.add(
        &mut File::open(path).unwrap(),
        name,
        "C:\\Secret folder",
        Some(1_700_000_000_000),
        &NEVER,
        |_| {},
    )
}

fn contents(vault: &Vault, id: &str) -> Result<Vec<u8>, Problem> {
    let mut all = Vec::new();
    vault.read(id, &NEVER, &mut |piece| {
        all.extend_from_slice(piece);
        Ok(true)
    })?;
    Ok(all)
}

fn unlock(folder: &Path) -> Result<Vault, Problem> {
    Vault::unlock(folder, Secret::Password(PASSWORD))
}

/// Not the same from piece to piece.
fn made_up(size: usize) -> Vec<u8> {
    (0..size)
        .map(|at| (at ^ at >> 8 ^ at >> 16) as u8)
        .collect()
}

fn blob(setup: &Setup, item: &Item) -> PathBuf {
    setup.vault().join(format!("{}.sealed", item.id))
}

#[test]
fn files_of_every_size_come_back_as_they_were() {
    let (setup, mut vault, _) = Setup::new();
    let piece = 64 * 1024;
    let mut items = Vec::new();
    for size in [0, 1, piece - 1, piece, piece + 1, 3 * piece, 5 * piece + 17] {
        let path = setup.write(&format!("{size}.bin"), &made_up(size));
        items.push((size, add(&mut vault, &path).unwrap()));
        assert_eq!(
            fs::read(&path).unwrap(),
            made_up(size),
            "the original stays"
        );
    }
    drop(vault);
    let vault = unlock(&setup.vault()).unwrap();
    for (size, item) in &items {
        assert_eq!(contents(&vault, &item.id).unwrap(), made_up(*size));
        let copy = vault
            .take_out(&item.id, &setup.out(), &NEVER, |_| {})
            .unwrap();
        assert_eq!(fs::read(&copy).unwrap(), made_up(*size));
        let modified = fs::metadata(&copy).unwrap().modified().unwrap();
        assert_eq!(
            modified
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            1_700_000_000
        );
    }
    // A name that is taken gets a number, and the file that has it stays.
    let (size, item) = &items[1];
    fs::write(setup.out().join("1.bin"), "mine").unwrap();
    let copy = vault
        .take_out(&item.id, &setup.out(), &NEVER, |_| {})
        .unwrap();
    assert_eq!(copy.file_name().unwrap(), "1 (2).bin");
    assert_eq!(fs::read(setup.out().join("1.bin")).unwrap(), b"mine");
    assert_eq!(fs::read(copy).unwrap().len(), *size);
}

#[test]
fn nothing_in_the_folder_shows_names_or_contents() {
    let (setup, mut vault, shown) = Setup::new();
    let path = setup.write("Divorce papers.txt", b"the quince tree is mine");
    let id = add(&mut vault, &path).unwrap().id.clone();
    vault.take_out(&id, &setup.out(), &NEVER, |_| {}).unwrap();
    drop(vault);
    let words: [&[u8]; 5] = [
        b"Divorce",
        b"quince",
        b"Secret folder",
        PASSWORD.as_bytes(),
        shown.as_bytes(),
    ];
    for entry in fs::read_dir(setup.vault()).unwrap() {
        let entry = entry.unwrap();
        let bytes = fs::read(entry.path()).unwrap();
        assert!(!entry.file_name().to_str().unwrap().contains("Divorce"));
        for word in words {
            assert!(
                !bytes.windows(word.len()).any(|part| part == word),
                "{:?}",
                entry.file_name()
            );
        }
    }
}

#[test]
fn only_the_two_secrets_open_it() {
    let (setup, mut vault, shown) = Setup::new();
    let path = setup.write("a.txt", b"a");
    add(&mut vault, &path).unwrap();
    assert!(!vault.is_confirmed());
    vault.confirm().unwrap();
    assert_eq!(unlock(&setup.vault()).err(), Some(Problem::InUse));
    drop(vault);
    let wrong = Vault::unlock(&setup.vault(), Secret::Password("correct horse batterx"));
    assert_eq!(wrong.err(), Some(Problem::WrongSecret));
    // The recovery key alone, as on another PC after the password was forgotten.
    let mut vault = Vault::unlock(&setup.vault(), Secret::Recovery(&shown.to_lowercase())).unwrap();
    assert!(vault.is_confirmed() && vault.items().len() == 1);
    vault.set_password("another long password").unwrap();
    let newer = vault.new_recovery_key().unwrap();
    let header = vault.header();
    assert_eq!(opens(&header, Secret::Recovery(&newer)), Ok(()));
    assert_eq!(
        opens(&header, Secret::Password(PASSWORD)),
        Err(Problem::WrongSecret)
    );
    assert!(!vault.is_confirmed());
    drop(vault);
    assert_eq!(unlock(&setup.vault()).err(), Some(Problem::WrongSecret));
    assert!(Vault::unlock(&setup.vault(), Secret::Recovery(&shown)).is_err());
    assert!(Vault::unlock(&setup.vault(), Secret::Recovery(&newer)).is_ok());
    let vault = Vault::unlock(&setup.vault(), Secret::Password("another long password")).unwrap();
    assert_eq!(contents(&vault, &vault.items()[0].id).unwrap(), b"a");
}

#[test]
fn changed_cut_and_swapped_files_are_refused() {
    let (setup, mut vault, _) = Setup::new();
    let one = add(&mut vault, &setup.write("one", &made_up(200_000))).unwrap();
    let other = add(&mut vault, &setup.write("other", &made_up(200_000))).unwrap();
    let good = fs::read(blob(&setup, &one)).unwrap();
    let size = good.len();
    let refused = |bytes: &[u8], what: &str| {
        fs::write(blob(&setup, &one), bytes).unwrap();
        assert_eq!(contents(&vault, &one.id), Err(Problem::Damaged), "{what}");
        let taken = vault.take_out(&one.id, &setup.out(), &NEVER, |_| {});
        assert_eq!(taken.err(), Some(Problem::Damaged), "{what}");
        assert_eq!(fs::read_dir(setup.out()).unwrap().count(), 0, "{what}");
    };
    for at in [0, 9, 30, 70_000, size - 1] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        refused(&bad, "one bit");
    }
    let sealed = 64 * 1024 + 16;
    for length in [0, 5, 27, 27 + sealed, 27 + 2 * sealed, size - 1] {
        refused(&good[..length], "cut short");
    }
    refused(&[good.as_slice(), b"more"].concat(), "longer");
    let mut mixed = good.clone();
    mixed[27..27 + 2 * sealed].rotate_left(sealed);
    refused(&mixed, "pieces in another order");
    refused(&fs::read(blob(&setup, &other)).unwrap(), "another file");
    fs::write(blob(&setup, &one), &good).unwrap();
    assert!(contents(&vault, &one.id).is_ok());
}

#[test]
fn a_half_copied_vault_opens_with_what_it_has() {
    let (setup, mut vault, _) = Setup::new();
    let one = add(&mut vault, &setup.write("one", b"1")).unwrap();
    let other = add(&mut vault, &setup.write("other", b"2")).unwrap();
    drop(vault);
    fs::remove_file(blob(&setup, &other)).unwrap();
    fs::remove_file(setup.vault().join("vault.key")).unwrap();
    let newest = fs::read_dir(setup.vault())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("list-")
        })
        .max()
        .unwrap();
    let vault = unlock(&setup.vault()).unwrap();
    assert!(vault.is_there(&one) && !vault.is_there(&other) && !vault.is_older());
    assert!(contents(&vault, &other.id).is_err());
    drop(vault);
    assert!(
        setup.vault().join("vault.key").exists(),
        "the second copy is made again"
    );

    fs::write(&newest, b"half").unwrap();
    let mut vault = unlock(&setup.vault()).unwrap();
    assert!(vault.is_older());
    assert_eq!(vault.items().len(), 1);
    // A change takes a newer number and leaves the unreadable one alone.
    add(&mut vault, &setup.write("three", b"3")).unwrap();
    assert_eq!(fs::read(&newest).unwrap(), b"half");
    drop(vault);
    assert_eq!(unlock(&setup.vault()).unwrap().items().len(), 2);
}

#[test]
fn what_is_no_vault_is_said_plainly_and_nothing_is_overwritten() {
    let temp = tempfile::tempdir().unwrap();
    assert!(!is_vault(temp.path()));
    assert_eq!(unlock(temp.path()).err(), Some(Problem::NotAVault));
    assert_eq!(
        unlock(&temp.path().join("gone")).err(),
        Some(Problem::NotFound)
    );
    assert_eq!(
        Vault::create(temp.path(), PASSWORD, QUICK).err(),
        Some(Problem::Taken)
    );
    let folder = temp.path().join("weak");
    assert_eq!(
        Vault::create(&folder, "short", QUICK).err(),
        Some(Problem::WeakPassword)
    );
    assert!(!folder.exists());
}

#[test]
fn a_file_can_be_removed_and_work_can_be_stopped() {
    let (setup, mut vault, _) = Setup::new();
    let one = add(&mut vault, &setup.write("one", &made_up(300_000))).unwrap();
    let stop = AtomicBool::new(false);
    let mut original = File::open(setup.temp.path().join("one")).unwrap();
    let stopped = vault.add(&mut original, "x", "", None, &stop, |done| {
        stop.store(done > 100_000, Ordering::Relaxed);
    });
    assert_eq!(stopped.err(), Some(Problem::Cancelled));
    assert_eq!(vault.items().len(), 1);
    stop.store(false, Ordering::Relaxed);
    let stopped = vault.take_out(&one.id, &setup.out(), &stop, |_| {
        stop.store(true, Ordering::Relaxed)
    });
    assert_eq!(stopped.err(), Some(Problem::Cancelled));
    assert_eq!(fs::read_dir(setup.out()).unwrap().count(), 0);
    vault.remove(&one.id).unwrap();
    assert_eq!(vault.remove(&one.id), Err(Problem::NotFound));
    assert!(!blob(&setup, &one).exists());
    let left = fs::read_dir(setup.vault()).unwrap().flatten();
    assert!(
        left.into_iter()
            .all(|entry| entry.path().extension().is_none_or(|end| end != "part"))
    );
}

#[test]
fn an_original_that_grows_while_it_is_read_is_not_taken() {
    let (setup, mut vault, _) = Setup::new();
    let path = setup.write("log", &made_up(300_000));
    let mut writer = File::options().append(true).open(&path).unwrap();
    let mut once = true;
    let added = vault.add(
        &mut File::open(&path).unwrap(),
        "log",
        "",
        None,
        &NEVER,
        |done| {
            // After everything was read, while the copy is compared.
            if done > 300_000 && once {
                once = false;
                writer.write_all(b"new line").unwrap();
            }
        },
    );
    assert_eq!(added.err(), Some(Problem::Changed));
    assert!(vault.items().is_empty());
}

#[test]
fn text_is_shown_and_other_files_are_not() {
    let (setup, mut vault, _) = Setup::new();
    let long = "é".repeat(100_000);
    for (name, contents, shown) in [
        ("a", "किराया 18,500".as_bytes(), Some("किराया 18,500")),
        ("b", b"\x89PNG\0\0", None),
        ("c", b"\xff\xfe\x80", None),
        ("d", b"", Some("")),
        ("e", long.as_bytes(), Some(&long[..70_000])),
    ] {
        let id = add(&mut vault, &setup.write(name, contents))
            .unwrap()
            .id
            .clone();
        let text = vault.read_text(&id, 70_001).unwrap();
        assert_eq!(text.as_ref().map(|text| text.as_str()), shown, "{name}");
    }
}

#[test]
fn many_files_and_one_large_one() {
    let (setup, mut vault, _) = Setup::new();
    let path = setup.write("small", b"x");
    let started = std::time::Instant::now();
    for _ in 0..300 {
        add(&mut vault, &path).unwrap();
    }
    println!("300 files: {:?}", started.elapsed());
    let large = setup.write("large", &made_up(40 << 20));
    let id = add(&mut vault, &large).unwrap().id.clone();
    assert!(contents(&vault, &id).unwrap() == made_up(40 << 20));
    drop(vault);
    assert_eq!(unlock(&setup.vault()).unwrap().items().len(), 301);
    println!("{:?}", started.elapsed());
}

/// Only does something when a test below starts this program again.
#[test]
fn child() {
    let Ok(work) = std::env::var("VAULT_CHILD") else {
        return;
    };
    let folder = PathBuf::from(std::env::var_os("VAULT_FOLDER").unwrap());
    let mut vault = unlock(&folder.join("vault")).unwrap();
    STOP_AT.store(
        std::env::var("VAULT_STOP").unwrap().parse().unwrap(),
        Ordering::Relaxed,
    );
    match work.as_str() {
        "add" => drop(add(&mut vault, &folder.join("new")).unwrap()),
        "take" => drop(
            vault
                .take_out(&vault.items()[0].id, &folder.join("out"), &NEVER, |_| {})
                .unwrap(),
        ),
        "password" => vault.set_password("another long password").unwrap(),
        "remove" => {
            let id = vault.items()[0].id.clone();
            vault.remove(&id).unwrap();
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_crash_at_any_step_loses_nothing() {
    for work in ["add", "take", "password", "remove"] {
        let mut stopped = 0;
        for stop in 1..200 {
            let (setup, mut vault, _) = Setup::new();
            let old = add(&mut vault, &setup.write("old", &made_up(150_000))).unwrap();
            let kept = add(&mut vault, &setup.write("kept", b"kept")).unwrap();
            setup.write("new", &made_up(150_000));
            drop(vault);
            let done = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "child"])
                .env("VAULT_CHILD", work)
                .env("VAULT_FOLDER", setup.temp.path())
                .env("VAULT_STOP", stop.to_string())
                .output()
                .unwrap()
                .status
                .success();
            let at = format!("{work}, step {stop}");
            // Whatever happened, one of the two passwords opens it, and the file before is there.
            let vault = unlock(&setup.vault())
                .or_else(|_| {
                    Vault::unlock(&setup.vault(), Secret::Password("another long password"))
                })
                .expect(&at);
            assert_eq!(contents(&vault, &kept.id).unwrap(), b"kept", "{at}");
            assert!(!vault.is_older(), "{at}");
            for item in vault.items() {
                contents(&vault, &item.id).expect(&at);
            }
            let named = |name: &str| vault.items().iter().any(|item| item.name == name);
            assert_eq!(
                fs::read(setup.temp.path().join("new")).unwrap(),
                made_up(150_000),
                "{at}"
            );
            assert!(work == "remove" || named("old"), "{at}");
            // Only a whole copy, or none. Nothing hidden is left.
            for entry in fs::read_dir(setup.out()).unwrap() {
                let path = entry.unwrap().path();
                assert_eq!(path.file_name().unwrap(), "old", "{at}");
                assert_eq!(fs::read(path).unwrap(), made_up(150_000), "{at}");
            }
            for entry in fs::read_dir(setup.vault()).unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                assert!(
                    !name.ends_with(".part") && name != "taking-out",
                    "{at}: {name}"
                );
            }
            drop(vault);
            if work == "password" {
                // Not both: the old one ends with the new one, on both copies of the header.
                let (one, other) = (
                    fs::read(setup.vault().join("vault.key")).unwrap(),
                    fs::read(setup.vault().join("vault.key2")).unwrap(),
                );
                assert_eq!(one, other, "{at}");
            }
            if done {
                assert!(work != "add" || named_after(&setup, "new"), "{at}");
                assert!(work != "remove" || !blob(&setup, &old).exists(), "{at}");
                break;
            }
            stopped += 1;
        }
        assert!(
            (4..150).contains(&stopped),
            "{work} was stopped {stopped} times"
        );
    }
}

fn named_after(setup: &Setup, name: &str) -> bool {
    let vault = unlock(&setup.vault()).unwrap();
    vault.items().iter().any(|item| item.name == name)
}
