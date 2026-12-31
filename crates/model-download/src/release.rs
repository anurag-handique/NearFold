//! Asks GitHub which version of Nearfold is the newest. Only when the person asked, or switched that on.
//!
//! One address is asked, the same for everybody, and it answers with the address of the newest version.
//! Nothing says which version is running here. Nothing is downloaded.

use super::{Agent, Error, agent, header};

/// Where the versions are published, for the person's browser.
pub const RELEASES: &str = "https://github.com/anurag-handique/NearFold/releases";
const NEWEST: &str = "https://github.com/anurag-handique/NearFold/releases/latest";

/// The number of the newest version, such as "0.2.0", or `None` when none was published yet.
pub fn newest() -> Result<Option<String>, Error> {
    ask(&agent(), NEWEST)
}

fn ask(agent: &Agent, address: &str) -> Result<Option<String>, Error> {
    let response = agent.get(address).call().map_err(|_| Error::Offline)?;
    if !response.status().is_redirection() {
        return Err(Error::Refused);
    }
    let to = response
        .headers()
        .get(header::LOCATION)
        .and_then(|to| to.to_str().ok())
        .ok_or(Error::Refused)?;
    match to.strip_prefix(RELEASES) {
        Some("" | "/") => Ok(None),
        Some(rest) => rest
            .strip_prefix("/tag/v")
            .filter(|number| parts(number).is_some())
            .map(|number| Some(number.to_owned()))
            .ok_or(Error::Refused),
        None => Err(Error::Refused),
    }
}

/// Whether `other` is a later version than `this`. False when either is not three numbers.
pub fn is_newer(other: &str, this: &str) -> bool {
    parts(other)
        .zip(parts(this))
        .is_some_and(|(other, this)| other > this)
}

/// Three plain numbers. A version for trying, such as "1.0.0-beta", is never offered.
fn parts(version: &str) -> Option<[u32; 3]> {
    let mut numbers = version.split('.').map(|part| {
        let plain = part.len() <= 6 && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse().ok().filter(|_| plain)
    });
    let found = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(found)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{reply, server};
    use super::*;

    fn answer(status: &str, location: &str) -> (Result<Option<String>, Error>, String) {
        let line = format!("Location: {location}\r\n");
        let (source, asked) = server(vec![reply(status, &line, 0, b"")]);
        let found = ask(&agent(), source.url);
        let asked = asked.lock().expect("the list").concat();
        (found, asked)
    }

    #[test]
    fn the_newest_version_is_read_from_the_redirect() {
        let (found, asked) = answer("302 Found", &format!("{RELEASES}/tag/v0.12.3"));
        assert_eq!(found, Ok(Some("0.12.3".into())));
        // Nothing about this version, this PC or the person.
        assert!(!asked.contains(env!("CARGO_PKG_VERSION")), "{asked}");
        assert!(!asked.contains("cookie") && !asked.contains("nearfold"));
        assert_eq!(answer("302 Found", RELEASES).0, Ok(None));
    }

    #[test]
    fn anything_unexpected_is_refused() {
        for to in [
            "https://example.com/tag/v9.9.9",
            "https://github.com/anurag-handique/NearFold/releases/tag/v1.0",
            "https://github.com/anurag-handique/NearFold/releases/tag/v1.0.0-beta",
            "https://github.com/anurag-handique/NearFold/releases/tag/v1.0.0/../../x",
            "https://github.com/anurag-handique/NearFold/releases/tag/v1.0.99999999999",
        ] {
            assert_eq!(answer("302 Found", to).0, Err(Error::Refused), "{to}");
        }
        assert_eq!(answer("200 OK", RELEASES).0, Err(Error::Refused));
        assert_eq!(
            ask(&agent(), "http://127.0.0.1:9/latest"),
            Err(Error::Offline)
        );
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9") && is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.1.0", "0.1.0") && !is_newer("0.1.0", "0.2.0"));
        assert!(!is_newer("nonsense", "0.1.0") && !is_newer("+1.0.0", "0.1.0"));
    }
}
