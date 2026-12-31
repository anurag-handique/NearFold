# Encrypted vault (ADV-05): safety plan, before any code

Written 31 December 2026. A proposal: nothing here is built or tested. Facts about packages and Windows come from the
pages linked, read on that day; the rest is design judgement. This is not a security audit. Package claims were checked
again later that day (see "What was checked again"). The owner's decisions are D-17 in
[DECISIONS.md](../../docs/DECISIONS.md).

## The short version

A vault is a folder that holds **encrypted copies** of files the person chooses. Its files can be read only with the
password or with a recovery key shown once. It protects a vault that is **locked**. It cannot protect an unlocked PC,
and it cannot take back copies that already exist elsewhere.

## What it protects against, and what it does not

| Protects, while locked | Does not protect |
|---|---|
| Someone who gets the disk, a stolen laptop or a copy of the vault folder | Malware or another person using the unlocked session |
| Another account on the PC | A key logger, or anyone who watches the password being typed |
| A backup or synced copy of the vault falling into other hands | Copies of the file made **before** it went in (see "Copies left behind") |
| Changed, cut short or swapped content: it is detected | Deleting the whole vault, or putting an older copy of it back |
| | Hiding that a vault exists, roughly how big it is and how many files it has |
| | Memory written to disk by the system (hibernation, page file) while it was unlocked |
| | A weak password, against someone with the vault and time to guess |

**App lock is not encryption.** The design also shows "Lock Nearfold when idle". A lock screen stops someone at the
keyboard from looking in Nearfold; the index and the files stay readable on the disk. The screen text must not suggest
more.

**The index is a second copy.** The index is not encrypted ([threat model](../../docs/THREAT-MODEL.md)) and can hold a
file's name, its text, hashes, tags and notes. Putting a file in the vault has to remove all of them, and the vault
folder must be on the skip list for good. Passages are already deleted with FTS5 `secure-delete`; file names are not,
and SQLite can keep deleted bytes in free pages and in the write-ahead log. This needs `secure_delete`, a checkpoint,
and a test that searches the database file for the words afterwards.

## Keys and format

- One random 256-bit **vault key** encrypts the file list. Each file gets its own random key, kept in that list.
- The vault key is stored twice, each time encrypted: once under a key made from the password with **Argon2id**, once
  under the **recovery key**. Changing the password rewrites one small header, not the files.
- Argon2id settings: start with 64 MiB, 3 passes and 4 lanes, the second recommendation of
  [RFC 9106](https://www.rfc-editor.org/rfc/rfc9106). OWASP's
  [floor](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html) is 19 MiB and 2 passes.
  Measure on a slow PC before fixing them. The settings are stored in the header, with an upper limit when reading, so
  a crafted header cannot use up the memory.
- Files are encrypted in 64 KiB pieces with XChaCha20-Poly1305 in the STREAM construction, which detects pieces that
  were moved or cut off ([aead-stream](https://docs.rs/aead-stream/latest)). Large files never sit in memory whole.
- Real names, sizes and dates are only inside the encrypted list. Files in the vault folder have random names.
- The header and the list carry a format version. A newer version is refused, never guessed at.
- The password needs a minimum length (suggested: 12) and no rules about symbols.

## A forgotten password

The only other way in is the **recovery key**: 160 random bits, written as groups of letters and digits, shown once at
setup. The person has to type part of it back before the vault is used. Nearfold keeps no copy, and there is no reset
and no back door. **If both are lost, the files are gone**, and the setup screen says exactly that.

The design shows "Recovery key: Show". That would mean the app can read the key back at any time while unlocked. This
plan advises "Make a new one" instead, which ends the old one.

Changing the password or the recovery key does not reach old backups: they still open with what was valid when they
were made. If a password leaked, the vault has to be encrypted again with a new vault key, and old backups destroyed
by the person.

## A crash, a power cut or a full disk

Rule: at every moment there is at least one complete, readable copy of each file.

**Putting a file in**

1. Encrypt it to a new file with a temporary name, and flush it to disk.
2. Read that file back, decrypt it and compare its hash with the original's.
3. Rename it to its final name. Write a **new** file list beside the old one, flush it, and keep the old one.
4. Only now offer to remove the original: a separate step, with its own preview and approval, after checking that the
   original has not changed meanwhile.

| Stops during | Found at the next unlock | Result |
|---|---|---|
| 1 or 2 | A temporary file | Deleted; the original is untouched |
| 3 | A new blob that no list names, or a half-written list | The old list is used; the file is added again or cleared away |
| 4 | The file is in the vault and still in its folder | Said plainly; the person decides |

The list is never changed in place. Each version has a number and is authenticated, and the newest complete one wins.
This does not lean on replacing a file being all or nothing: Microsoft's page for
[ReplaceFileW](https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-replacefilew) describes partial
failures and promises no atomic result. The header is kept twice.

**Taking a file out:** decrypt to a temporary name in the chosen folder, check every piece, then rename. Never
overwrite. A half-written plain file is private data, so its place is written to a journal first and it is removed at
the next start.

A drive that does not really flush its cache can still lose the last step in a power cut. Test by killing the process
at each step, as the organiser's tests do; a real power cut is a separate test.

## Copies left behind

Moving a file into a vault does **not** remove every trace of it. Likely places:

- The disk blocks of the deleted original. Overwriting a file is not reliable on SSDs, which write elsewhere.
  [`cipher /w`](https://learn.microsoft.com/en-us/troubleshoot/windows-server/certificates-and-public-key-infrastructure-pki/use-cipher-to-overwrite-deleted-data)
  overwrites a whole volume's free space; the page says nothing about SSDs.
- The Recycle Bin, File History, [shadow copies](https://learn.microsoft.com/en-us/windows-server/storage/file-server/volume-shadow-copy-service),
  OneDrive or other sync with its version history, e-mail attachments, other backups.
- Temporary and autosave files of the program that edited it, thumbnails, recent-file lists, Windows Search.
- The Nearfold index, unless removed as above.

So: **do not offer "secure delete" and do not promise it.** Say in the approval dialog that other copies may exist,
and name these. For real protection of what was already on the disk, advise full-disk encryption (BitLocker or device
encryption; LUKS on Linux). Windows Home has no BitLocker. It has
[device encryption](https://support.microsoft.com/en-us/windows/0c453637-bc88-5f74-5105-741561aae838) on supported
hardware only, which turns itself on with a Microsoft or work account and not with a local one. Refuse to take files from a synced folder without a second warning, because the service
already has them.

**Opening a file in the vault** needs plain text somewhere. Handing it to another program leaves temporary files that
Nearfold cannot control. The first version should only offer "Take out", plus Nearfold's own text preview, which stays
in memory.

## Backups

- The vault folder holds only encrypted data, so copying it anywhere is safe in the sense above. Nearfold should say
  where it is and that **deleting it deletes the files**.
- A half-synced or half-copied vault must open with what is complete and list what is missing, not fail as a whole.
- "Encrypted backup of the index and settings" (in the design) uses the same header and pieces. Stream it, so no plain
  copy is written first. It holds text of documents, so it is as sensitive as the documents.
- A restore goes into a new folder, is checked completely before it is used, and overwrites nothing.

## Packages with an open licence

| Package | For | Licence | Notes |
|---|---|---|---|
| [argon2](https://github.com/RustCrypto/password-hashes/tree/master/argon2) | Password to key | MIT or Apache-2.0 | 0.6.0 (August 2026). No audit statement found |
| [chacha20poly1305](https://github.com/RustCrypto/AEADs/blob/master/chacha20poly1305/README.md) | Encryption | MIT or Apache-2.0 | 0.11.0 (June 2026). One [NCC Group audit](https://www.nccgroup.com/research/public-report-rustcrypto-aesgcm-and-chacha20pluspoly1305-implementation-review/) with no significant findings, published February 2020, so **of much older code**. No audit of 0.11 found |
| [aead-stream](https://docs.rs/aead-stream/latest) | Large files in pieces | MIT or Apache-2.0 | 0.6.0 (June 2026). No audit statement found |
| zeroize, getrandom, blake3 | Wiping keys, random numbers, hashes | In the project's lock file already | zeroize cannot reach copies the system made |
| [age](https://docs.rs/age/latest/age/) | A ready-made file format with password support | MIT or Apache-2.0 | 0.13.0 (December 2026). Calls every version before 1.0 a testing release |
| [libsodium](https://doc.libsodium.org) | A well-established C library with the same building blocks | ISC | ISC is not on `deny.toml`'s list; adds a C build |
| [VeraCrypt](https://github.com/veracrypt/VeraCrypt) | A separate, finished encrypted-disk program | Apache-2.0 and TrueCrypt 3.0 | Not to be built in; the TrueCrypt licence needs review |
| [Cryptomator](https://github.com/cryptomator/cryptomator) | A separate, finished vault program | GPL-3.0 | Cannot be linked into an MIT/Apache app |

**Proposed:** the three RustCrypto packages. They fit the licence list and need no C build. The weak point is not the
cipher but our own format and crash handling, so have someone who knows cryptography read the design and code before
it is released, and publish the format.

## What was checked again

31 December 2026. The versions above are from crates.io; each needs Rust 1.87 or older and the project asks for 1.95.
The [RustSec database](https://github.com/rustsec/advisory-db) as of that day had no advisory for argon2,
chacha20poly1305 or aead-stream, and one for age from 2024 with fixed versions. The licence files of cpal, Cryptomator,
VeraCrypt and libsodium match the table and the voice note. Not checked again: the RFC 9106 settings and the Microsoft
pages on ReplaceFileW, `cipher /w` and shadow copies.

## Before release

Kill tests at every step; a flipped bit, a cut file and a swapped file are each refused; wrong password and wrong key;
a full disk; a search of the index, logs and temporary folders for the words of a vaulted file; the format read by a
second, small program; and a recovery from the key alone on a second PC.

## Choices for the owner

1. **Build it at all?** Full-disk encryption covers the stolen-laptop case with no new risk of losing files. A vault
   adds protection for copies of the folder and against other accounts. *Suggested: build it after the public release,
   not before.*
2. **Recovery:** a recovery key shown once (suggested), or none at all, or a key the app can show again.
3. **Originals:** offer to remove them after checking (suggested), or only ever copy into the vault.
4. **Packages:** RustCrypto (suggested), age, or libsodium.
5. **Opening:** "Take out" and text preview only (suggested), or open in other programs with a warning.
6. **App lock:** ship it, clearly called a screen lock, or leave it out (suggested until the vault exists).
7. **Outside review** of the design before release: yes (suggested) or no.
