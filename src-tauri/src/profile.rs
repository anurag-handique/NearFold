//! Who uses Nearfold: a name, a birth date if they gave one, and a picture. Kept in `profile.json` beside the index and
//! sent nowhere. It is not in the index, so deleting that keeps it, and not in exported settings.

use crate::vault::{read, write};
use nearfold_core::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

const MOST_NAME: usize = 60;
/// What the interface makes of a picture is 256 dots wide, so this is plenty.
const MOST_PICTURE: usize = 300_000;
/// A photo as it was picked.
const MOST_FILE: u64 = 25 << 20;
const FIRST_YEAR: i64 = 1900;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Picture {
    /// One of the ready-made ones, which the interface draws.
    Icon { name: String },
    /// A small JPEG in base64. Made by the interface, so nothing but the dots of the photo is left.
    Photo { jpeg: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub name: String,
    /// As `2001-02-28`.
    pub birth_date: Option<String>,
    pub picture: Option<Picture>,
    /// The person has been asked for a password, whatever they chose.
    #[serde(default)]
    pub finished: bool,
}

/// What the lock screen shows.
#[derive(Debug, Clone, Serialize)]
pub struct Who {
    name: String,
    picture: Option<Picture>,
}

pub struct Profiles {
    file: PathBuf,
    profile: Mutex<Option<Profile>>,
}

fn invalid(text: &str) -> Error {
    Error::new(ErrorCode::InvalidInput, text)
}

impl Profiles {
    /// One that cannot be read counts as none, and the person is asked again.
    pub fn new(data: &Path) -> Self {
        let file = data.join("profile.json");
        Self {
            profile: Mutex::new(read(&file)),
            file,
        }
    }

    fn hold(&self) -> MutexGuard<'_, Option<Profile>> {
        self.profile.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn get(&self) -> Option<Profile> {
        self.hold().clone()
    }

    pub fn who(&self) -> Option<Who> {
        self.get()
            .map(|Profile { name, picture, .. }| Who { name, picture })
    }

    pub fn save(
        &self,
        name: &str,
        birth_date: Option<String>,
        picture: Option<Picture>,
    ) -> Result<Profile> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() || name.chars().count() > MOST_NAME || name.chars().any(char::is_control)
        {
            return Err(invalid("Type a name of up to 60 letters."));
        }
        if let Some(date) = &birth_date
            && !is_past_day(date, today())
        {
            return Err(invalid("That is not a date of birth. Check the year."));
        }
        let good = match &picture {
            None => true,
            Some(Picture::Icon { name }) => {
                (1..=20).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_lowercase())
            }
            // "/9j/" is how every JPEG begins in base64.
            Some(Picture::Photo { jpeg }) => {
                jpeg.len() <= MOST_PICTURE
                    && jpeg.starts_with("/9j/")
                    && jpeg
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"+/=".contains(&byte))
            }
        };
        if !good {
            return Err(invalid("That picture could not be used. Choose another."));
        }
        let mut held = self.hold();
        let new = Profile {
            name,
            birth_date,
            picture,
            finished: held.as_ref().is_some_and(|old| old.finished),
        };
        write(&self.file, &new)?;
        *held = Some(new.clone());
        Ok(new)
    }

    /// The first steps are not shown again. Somebody who skipped the profile gets an empty one.
    pub fn finish(&self) -> Result<Profile> {
        let mut held = self.hold();
        let mut new = held.clone().unwrap_or(Profile {
            name: String::new(),
            birth_date: None,
            picture: None,
            finished: false,
        });
        new.finished = true;
        write(&self.file, &new)?;
        *held = Some(new.clone());
        Ok(new)
    }
}

/// Reads a picture that the person picked. The window decodes it, in its own locked-down process.
pub fn read_picture(path: &Path) -> Result<Vec<u8>> {
    let unreadable = |_| {
        Error::new(
            ErrorCode::Unavailable,
            "That file could not be read. Choose another.",
        )
    };
    let file = File::open(path).map_err(unreadable)?;
    let about = file.metadata().map_err(unreadable)?;
    if !about.is_file() || about.len() > MOST_FILE {
        return Err(invalid("Choose a picture smaller than 25 MB."));
    }
    let mut bytes = Vec::new();
    file.take(MOST_FILE)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    let known = bytes.starts_with(b"\xFF\xD8\xFF")
        || bytes.starts_with(b"\x89PNG\r\n\x1A\n")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"));
    if !known {
        return Err(invalid("Choose a JPG, PNG or WebP picture."));
    }
    Ok(bytes)
}

type Day = (i64, i64, i64);

/// Tomorrow in UTC, because it is that day already somewhere on Earth.
fn today() -> Day {
    let days = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() / 86_400) as i64
        + 1;
    // Howard Hinnant's `civil_from_days`, for days after 1970.
    let days = days + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day_of_year - (153 * shifted + 2) / 5 + 1)
}

fn is_past_day(text: &str, today: Day) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let [year, month, day] = parts[..] else {
        return false;
    };
    if (year.len(), month.len(), day.len()) != (4, 2, 2)
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-')
    {
        return false;
    }
    let number = |part: &str| part.parse::<i64>().unwrap_or(0);
    let (year, month, day) = (number(year), number(month), number(day));
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    year >= FIRST_YEAR && (1..=days).contains(&day) && (year, month, day) <= today
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_profile_survives_a_restart_and_a_damaged_one_is_asked_for_again() {
        let temp = tempfile::tempdir().unwrap();
        let profiles = Profiles::new(temp.path());
        assert!(profiles.get().is_none() && profiles.who().is_none());
        // The profile can be skipped. It is then asked for no more.
        let skipped = profiles.finish().unwrap();
        assert!(skipped.name.is_empty() && skipped.finished);
        assert!(Profiles::new(temp.path()).get().unwrap().finished);
        let icon = Some(Picture::Icon { name: "cat".into() });
        profiles
            .save("  अनुराग   H ", Some("1999-02-28".into()), icon.clone())
            .unwrap();
        profiles.finish().unwrap();
        profiles.save("Asha", None, icon).unwrap();
        let again = Profiles::new(temp.path()).get().unwrap();
        assert_eq!((again.name.as_str(), again.finished), ("Asha", true));
        assert_eq!(again.birth_date, None);
        fs::write(temp.path().join("profile.json"), "{\"name\":").unwrap();
        assert!(Profiles::new(temp.path()).get().is_none());
    }

    #[test]
    fn names_dates_and_pictures_are_checked() {
        let temp = tempfile::tempdir().unwrap();
        let profiles = Profiles::new(temp.path());
        for name in ["", "   ", "a\u{7}b", &"x".repeat(61)] {
            assert!(profiles.save(name, None, None).is_err(), "{name:?}");
        }
        let photo = |jpeg: &str| Picture::Photo { jpeg: jpeg.into() };
        let icon = |name: &str| Picture::Icon { name: name.into() };
        for bad in [
            photo("iVBORw0KGgo="),
            photo("/9j/<svg>"),
            photo(&format!("/9j/{}", "A".repeat(MOST_PICTURE))),
            icon(""),
            icon("../cat"),
        ] {
            assert!(profiles.save("Asha", None, Some(bad)).is_err());
        }
        assert!(profiles.get().is_none());
        profiles
            .save("Asha", None, Some(photo("/9j/4AAQ+w==")))
            .unwrap();
    }

    #[test]
    fn a_birth_date_is_a_real_day_in_the_past() {
        let now = (2027, 1, 2);
        for good in ["2000-02-29", "1900-01-01", "2027-01-02", "1999-12-31"] {
            assert!(is_past_day(good, now), "{good}");
        }
        for bad in [
            "1900-02-29",
            "2001-02-29",
            "2027-01-03",
            "1899-12-31",
            "2000-13-01",
            "2000-00-01",
            "2000-04-31",
            "2000-4-3",
            "+200-04-03",
            "",
            "2000-01-01-01",
        ] {
            assert!(!is_past_day(bad, now), "{bad}");
        }
        let (year, month, day) = today();
        assert!(year >= 2026 && (1..=12).contains(&month) && (1..=31).contains(&day));
    }

    #[test]
    fn only_pictures_are_read() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("me.png");
        fs::write(&file, b"MZ not a picture").unwrap();
        assert!(read_picture(&file).is_err());
        assert!(read_picture(temp.path()).is_err());
        fs::write(&file, b"\x89PNG\r\n\x1A\n...").unwrap();
        assert_eq!(read_picture(&file).unwrap().len(), 11);
    }
}
