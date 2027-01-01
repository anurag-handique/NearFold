//! Keys, and the header that holds the vault's key twice: under the password and under the recovery key.

use crate::seal::{self, NONCE};
use crate::{Problem, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::{Zeroize, Zeroizing};

/// Letters of a password at least. No rules about symbols: length is what counts.
pub const MIN_PASSWORD: usize = 12;
/// The lock screen encrypts no files, and is typed far more often.
pub const MIN_LOCK_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 1024;

pub const KEY: usize = 32;
const SALT: usize = 16;
const SLOT: usize = NONCE + KEY + seal::TAG;
/// 160 bits.
const RECOVERY: usize = 20;
/// Without letters and digits that look alike: no I, L, O or U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

const MARK: &[u8; 8] = b"NFVAULT\0";
const VERSION: u16 = 1;
const FIXED: usize = 8 + 2 + 16 + 8 + 12 + SALT;
pub const HEADER: usize = FIXED + 2 * SLOT + 32;

pub type Key = Zeroizing<[u8; KEY]>;

/// What opens a vault.
#[derive(Clone, Copy)]
pub enum Secret<'a> {
    Password(&'a str),
    /// As it was shown, in small or capital letters, with or without the lines between the groups.
    Recovery(&'a str),
}

/// Leaves the secret out.
impl std::fmt::Debug for Secret<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Password(_) => "Password",
            Self::Recovery(_) => "Recovery",
        })
    }
}

/// How much work one guess of the password takes. Kept in the header, so a later version can raise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cost {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

/// The second recommendation of RFC 9106: 64 MiB, 3 passes, 4 lanes.
impl Default for Cost {
    fn default() -> Self {
        Self {
            memory_kib: 64 * 1024,
            passes: 3,
            lanes: 4,
        }
    }
}

impl Cost {
    /// A crafted header must not use up the memory or run for hours.
    fn is_sane(self) -> bool {
        (8 * self.lanes..=1024 * 1024).contains(&self.memory_kib)
            && (1..=20).contains(&self.passes)
            && (1..=16).contains(&self.lanes)
    }
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| Problem::File(std::io::ErrorKind::Other))?;
    Ok(bytes)
}

pub fn new_key() -> Result<Key> {
    Ok(Zeroizing::new(random()?))
}

pub fn check_password(password: &str, least: usize) -> Result<()> {
    if password.chars().count() < least || password.len() > MAX_PASSWORD {
        return Err(Problem::WeakPassword);
    }
    Ok(())
}

#[derive(Clone)]
pub struct Header {
    pub vault: [u8; 16],
    /// Grows with every change, so that the newer of the two copies is known.
    pub number: u64,
    cost: Cost,
    salt: [u8; SALT],
    password: [u8; SLOT],
    recovery: [u8; SLOT],
}

impl Header {
    /// A new vault's header, its key, and the recovery key to show once.
    pub fn new(password: &str, cost: Cost) -> Result<(Self, Key, Zeroizing<String>)> {
        Self::with_least(password, MIN_PASSWORD, cost)
    }

    /// The same for a password of at least so many letters.
    pub fn with_least(
        password: &str,
        least: usize,
        cost: Cost,
    ) -> Result<(Self, Key, Zeroizing<String>)> {
        check_password(password, least)?;
        let mut header = Self {
            vault: random()?,
            number: 0,
            cost,
            salt: [0; SALT],
            password: [0; SLOT],
            recovery: [0; SLOT],
        };
        let key = new_key()?;
        header.seal_password(&key, password)?;
        let shown = header.set_recovery(&key)?;
        Ok((header, key, shown))
    }

    pub fn set_password(&mut self, key: &Key, password: &str) -> Result<()> {
        check_password(password, MIN_PASSWORD)?;
        self.seal_password(key, password)
    }

    fn seal_password(&mut self, key: &Key, password: &str) -> Result<()> {
        self.salt = random()?;
        let outer = self.password_key(password)?;
        self.password = self.close(&outer, key, b"password")?;
        self.number += 1;
        Ok(())
    }

    /// Ends the old recovery key.
    pub fn set_recovery(&mut self, key: &Key) -> Result<Zeroizing<String>> {
        let secret = Zeroizing::new(random::<RECOVERY>()?);
        self.recovery = self.close(&self.recovery_key(&secret), key, b"recovery")?;
        self.number += 1;
        Ok(write_recovery(&secret))
    }

    pub fn open(&self, secret: Secret<'_>) -> Result<Key> {
        let (outer, slot, name): (Key, _, &[u8]) = match secret {
            Secret::Password(password) if password.len() <= MAX_PASSWORD => {
                (self.password_key(password)?, &self.password, b"password")
            }
            Secret::Password(_) => return Err(Problem::WrongSecret),
            Secret::Recovery(shown) => {
                let secret = read_recovery(shown).ok_or(Problem::WrongSecret)?;
                (self.recovery_key(&secret), &self.recovery, b"recovery")
            }
        };
        let (nonce, sealed) = slot.split_at(NONCE);
        let mut plain = seal::open(&outer, nonce, sealed, &self.about(name))
            .map_err(|_| Problem::WrongSecret)?;
        let key = plain.as_slice().try_into().map(Zeroizing::new);
        plain.zeroize();
        key.map_err(|_| Problem::Damaged)
    }

    fn close(&self, outer: &Key, key: &Key, name: &[u8]) -> Result<[u8; SLOT]> {
        let nonce: [u8; NONCE] = random()?;
        let sealed = seal::close(outer, &nonce, &key[..], &self.about(name));
        let mut slot = [0; SLOT];
        slot[..NONCE].copy_from_slice(&nonce);
        slot[NONCE..].copy_from_slice(&sealed);
        Ok(slot)
    }

    /// What a slot belongs to. A slot from another vault does not open here.
    fn about(&self, name: &[u8]) -> Vec<u8> {
        [MARK.as_slice(), &VERSION.to_le_bytes(), &self.vault, name].concat()
    }

    fn password_key(&self, password: &str) -> Result<Key> {
        let Cost {
            memory_kib,
            passes,
            lanes,
        } = self.cost;
        let params =
            Params::new(memory_kib, passes, lanes, Some(KEY)).map_err(|_| Problem::Damaged)?;
        let mut key = Zeroizing::new([0; KEY]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(password.as_bytes(), &self.salt, &mut key[..])
            .map_err(|_| Problem::File(std::io::ErrorKind::OutOfMemory))?;
        Ok(key)
    }

    /// The recovery key is random already, so it needs no slow function.
    fn recovery_key(&self, secret: &[u8; RECOVERY]) -> Key {
        let mut from = Zeroizing::new(Vec::with_capacity(RECOVERY + 16));
        from.extend_from_slice(secret);
        from.extend_from_slice(&self.vault);
        Zeroizing::new(blake3::derive_key(
            "nearfold vault 2026 recovery key",
            &from,
        ))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER);
        bytes.extend_from_slice(MARK);
        bytes.extend_from_slice(&VERSION.to_le_bytes());
        bytes.extend_from_slice(&self.vault);
        bytes.extend_from_slice(&self.number.to_le_bytes());
        for part in [self.cost.memory_kib, self.cost.passes, self.cost.lanes] {
            bytes.extend_from_slice(&part.to_le_bytes());
        }
        bytes.extend_from_slice(&self.salt);
        bytes.extend_from_slice(&self.password);
        bytes.extend_from_slice(&self.recovery);
        // Only against accidents. Whoever changes it on purpose gains nothing: the slots do not open then.
        let sum = blake3::hash(&bytes);
        bytes.extend_from_slice(sum.as_bytes());
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if !bytes.starts_with(MARK) || bytes.len() < 10 {
            return Err(Problem::NotAVault);
        }
        if u16::from_le_bytes([bytes[8], bytes[9]]) > VERSION {
            return Err(Problem::TooNew);
        }
        if bytes.len() != HEADER || blake3::hash(&bytes[..HEADER - 32]) != bytes[HEADER - 32..] {
            return Err(Problem::Damaged);
        }
        let number = |at: usize| u32::from_le_bytes(array(bytes, at));
        let cost = Cost {
            memory_kib: number(34),
            passes: number(38),
            lanes: number(42),
        };
        if !cost.is_sane() {
            return Err(Problem::Damaged);
        }
        Ok(Self {
            vault: array(bytes, 10),
            number: u64::from_le_bytes(array(bytes, 26)),
            cost,
            salt: array(bytes, 46),
            password: array(bytes, FIXED),
            recovery: array(bytes, FIXED + SLOT),
        })
    }
}

/// The length was checked before.
pub fn array<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    let mut part = [0; N];
    part.copy_from_slice(&bytes[at..at + N]);
    part
}

/// Eight groups of four letters.
fn write_recovery(secret: &[u8; RECOVERY]) -> Zeroizing<String> {
    let mut shown = Zeroizing::new(String::with_capacity(40));
    for (at, five) in secret.chunks(5).enumerate() {
        let bits = five
            .iter()
            .fold(0_u64, |all, byte| all << 8 | u64::from(*byte));
        for letter in 0..8 {
            if letter % 4 == 0 && (at, letter) != (0, 0) {
                shown.push('-');
            }
            shown.push(char::from(
                LETTERS[(bits >> (35 - 5 * letter) & 31) as usize],
            ));
        }
    }
    shown
}

fn read_recovery(shown: &str) -> Option<Zeroizing<[u8; RECOVERY]>> {
    let mut values = Zeroizing::new(Vec::with_capacity(32));
    for letter in shown.chars().filter(|letter| !matches!(letter, '-' | ' ')) {
        // As people read them.
        let letter = match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            letter => letter,
        };
        let value = LETTERS
            .iter()
            .position(|known| char::from(*known) == letter)?;
        if values.len() == 32 {
            return None;
        }
        values.push(value as u8);
    }
    if values.len() != 32 {
        return None;
    }
    let mut secret = Zeroizing::new([0; RECOVERY]);
    for (five, eight) in secret.chunks_mut(5).zip(values.chunks(8)) {
        let bits = eight
            .iter()
            .fold(0_u64, |all, value| all << 5 | u64::from(*value));
        five.copy_from_slice(&bits.to_be_bytes()[3..]);
    }
    Some(secret)
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUICK: Cost = Cost {
        memory_kib: 64,
        passes: 1,
        lanes: 1,
    };

    #[test]
    fn a_recovery_key_can_be_typed_as_people_type() {
        let secret = [
            0, 1, 2, 3, 255, 254, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 128,
        ];
        let shown = write_recovery(&secret);
        assert_eq!((shown.len(), shown.matches('-').count()), (39, 7));
        for typed in [
            shown.to_string(),
            shown.to_lowercase(),
            shown.replace('-', " "),
            shown.replace('-', "").replace('0', "o").replace('1', "l"),
        ] {
            assert_eq!(
                read_recovery(&typed).map(|key| *key),
                Some(secret),
                "{typed}"
            );
        }
        for wrong in [
            "",
            "ABCD",
            &shown[1..],
            &format!("{}0", *shown),
            "ééé",
            &shown.replace('0', "!"),
        ] {
            assert!(read_recovery(wrong).is_none());
        }
    }

    #[test]
    fn a_header_opens_with_both_secrets_and_nothing_else() {
        let (mut header, key, shown) = Header::new("correct horse battery", QUICK).unwrap();
        let again = Header::from_bytes(&header.to_bytes()).unwrap();
        assert_eq!(
            again
                .open(Secret::Password("correct horse battery"))
                .unwrap(),
            key
        );
        assert_eq!(again.open(Secret::Recovery(&shown)).unwrap(), key);
        for wrong in [
            Secret::Password("correct horse batterY"),
            Secret::Password(""),
            Secret::Recovery(""),
        ] {
            assert_eq!(again.open(wrong), Err(Problem::WrongSecret));
        }
        // A new one ends the old one.
        let newer = header.set_recovery(&key).unwrap();
        assert_eq!(
            header.open(Secret::Recovery(&shown)),
            Err(Problem::WrongSecret)
        );
        assert_eq!(header.open(Secret::Recovery(&newer)).unwrap(), key);
        assert_eq!(
            header.set_password(&key, "short"),
            Err(Problem::WeakPassword)
        );
        // A slot of another vault, although its key would fit.
        let (mut other, ..) = Header::new("correct horse battery", QUICK).unwrap();
        (other.password, other.salt) = (header.password, header.salt);
        assert!(
            other
                .open(Secret::Password("correct horse battery"))
                .is_err()
        );
    }

    #[test]
    fn a_crafted_header_is_refused_before_it_costs_anything() {
        let (header, ..) = Header::new("correct horse battery", QUICK).unwrap();
        let good = header.to_bytes();
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(Header::from_bytes(&bad).is_err(), "byte {at}");
        }
        assert!(Header::from_bytes(&good[..good.len() - 1]).is_err());
        assert!(Header::from_bytes(b"").is_err());
        for cost in [
            Cost {
                memory_kib: u32::MAX,
                ..QUICK
            },
            Cost {
                passes: 1_000_000,
                ..QUICK
            },
            Cost { lanes: 0, ..QUICK },
            Cost {
                memory_kib: 1,
                ..QUICK
            },
        ] {
            let crafted = Header {
                cost,
                ..header.clone()
            };
            assert!(Header::from_bytes(&crafted.to_bytes()).is_err(), "{cost:?}");
        }
        let mut newer = good;
        newer[8] = 2;
        assert_eq!(Header::from_bytes(&newer).err(), Some(Problem::TooNew));
    }
}
