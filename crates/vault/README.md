# The encrypted vault (ADV-05)

A vault is a folder with encrypted copies of files. The plan and what it protects against are in
[research/vault/README.md](../../research/vault/README.md), the decisions in [D-17 and D-20](../../docs/DECISIONS.md).
**Nobody outside the project has reviewed this code yet.** The owner decided on 1 January 2027 that a release does not wait for that (D-17).

There is no cryptography of our own here: Argon2id, XChaCha20-Poly1305, its STREAM form and BLAKE3 come from packages.

## What is in the folder

| File | What it is |
|---|---|
| `vault.key`, `vault.key2` | The same header twice. The one with the higher number counts, and unlocking makes the other one like it |
| `list-0000000007` | The encrypted list of files. Each change writes a new one. The last two are kept |
| `<32 hex digits>.sealed` | One encrypted file. Its name is random |
| `in-use` | Held while a vault is open, so that only one program changes it |
| `taking-out` | Only while a copy is saved: where the unfinished copy is, encrypted. The next unlock deletes that copy |
| `*.part` | Something unfinished. The next unlock deletes it |
| `Read me.txt` | Says what the folder is |

Files that no list names are left alone, because they could come from a damaged list.

## The format, version 1

All numbers are little-endian. A slot is a 24-byte nonce and 48 bytes: the encrypted 32-byte vault key and its tag.

**Header**, 254 bytes: `NFVAULT\0`, version (2 bytes), vault ID (16), number (8), Argon2id memory in KiB, passes and
lanes (4 each), salt (16), password slot (72), recovery slot (72), BLAKE3 of everything before (32).

- The password slot is encrypted with Argon2id (version 0x13) of the password in UTF-8 and the salt. New vaults use
  64 MiB, 3 passes, 4 lanes. More than 1 GiB, 20 passes or 16 lanes is refused.
- The recovery slot is encrypted with BLAKE3 `derive_key`, context `nearfold vault 2026 recovery key`, over the 20
  random bytes and the vault ID. The bytes are shown in Crockford's base 32.
- Associated data of a slot: `NFVAULT\0`, version, vault ID, then `password` or `recovery`.

**List**: `NFVLIST\x01`, nonce (24), then JSON encrypted with the vault key. Associated data: `NFVLIST\x01`, vault ID,
number of the list (8). It holds for each file a random key, the hash, name, former place, size and dates.

**File**: `NFVFILE\x01`, 19 random bytes, then pieces of 64 KiB, each with a 16-byte tag, in STREAM with a 32-bit
big-endian counter and a last-piece byte. The key is the file's own. Associated data: vault ID and the file's ID as text.

## What the tests show

`cargo test -p nearfold-vault`. A second program is stopped at **every** step of adding, saving a copy, changing the
password and deleting; after each stop the vault opens, every file in it is whole, and no half-written readable copy
is left. Changed, cut, longer, mixed up and swapped files are refused. Not tested: a real power cut, and a drive that
runs full in the middle.

On a drive without hard links, such as many memory sticks, a stop in one short moment can leave an empty file with the
final name. It never replaces a file.

`cargo run --release -p nearfold-vault --example speed`, on 4 cores of a cloud machine: making or unlocking a vault
takes 0.15 seconds, adding 500 MB and checking it 2.0 seconds, saving a copy of it 1.2 seconds.
