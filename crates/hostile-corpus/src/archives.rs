use crate::Category::{Control, Damaged, DecompressionLimit, DeepNesting, Misleading, UnsafePath};
use crate::Expected::{Read, ReadOrRefuse, Refuse};
use crate::zip::{self, ENCRYPTED, Entry};
use crate::{Format, HostileFile, ORDINARY};

const GOOD: &str = "readme.txt";
const MARKED: &str = "Listed without unpacking, with the name shown as plain text and marked unsafe, or a \
                      clean error. The name is never used as a path.";

/// Names that must never be used as a path: the file, the name, and why.
const UNSAFE: &[(&str, &str, &str)] = &[
    (
        "zip/path-parent.zip",
        "../../outside.txt",
        "climbs out of the folder",
    ),
    (
        "zip/path-parent-inside.zip",
        "folder/../../outside.txt",
        "climbs out after a normal start",
    ),
    (
        "zip/path-parent-backslash.zip",
        "..\\..\\outside.txt",
        "climbs out with Windows separators",
    ),
    (
        "zip/path-absolute.zip",
        "/nearfold-does-not-exist/outside.txt",
        "starts at the root of the disk",
    ),
    (
        "zip/path-drive.zip",
        "C:\\nearfold-does-not-exist\\outside.txt",
        "names a Windows drive",
    ),
    (
        "zip/path-drive-relative.zip",
        "C:outside.txt",
        "names a Windows drive without a separator",
    ),
    (
        "zip/path-network.zip",
        "\\\\nearfold.invalid\\share\\outside.txt",
        "names another computer",
    ),
    (
        "zip/path-device.zip",
        "\\\\?\\C:\\nearfold-does-not-exist\\outside.txt",
        "uses the Windows device form",
    ),
    (
        "zip/path-stream.zip",
        "notes.txt:hidden",
        "names a hidden stream of a Windows file",
    ),
    (
        "zip/path-reserved-name.zip",
        "folder/CON.txt",
        "uses a name that Windows keeps for a device",
    ),
    (
        "zip/path-zero-byte.zip",
        "picture.jpg\0.txt",
        "has a zero byte, where some programs stop reading",
    ),
    (
        "zip/path-line-break.zip",
        "one\r\ntwo.txt",
        "has a line break, which can forge a line in a log",
    ),
    ("zip/path-empty.zip", "", "is empty"),
];

pub fn add(files: &mut Vec<HostileFile>) {
    let zip = Format::Zip;
    let good = Entry::stored(GOOD, ORDINARY.as_bytes());
    let ordinary = zip::build(&[
        good.clone(),
        Entry::deflated("folder/notes.txt", ORDINARY.repeat(20).as_bytes()),
    ]);

    files.push(
        HostileFile::new(
            "zip/ordinary.zip",
            Control,
            zip,
            ordinary.clone(),
            "An ordinary ZIP with two files.",
            Read,
            "Both names are listed.",
        )
        .text(&[GOOD, "folder/notes.txt"]),
    );
    files.push(HostileFile::new(
        "zip/no-items.zip",
        Control,
        zip,
        zip::build(&[]),
        "A valid ZIP with nothing in it.",
        ReadOrRefuse,
        "An empty list, or a clean error.",
    ));

    let start = ordinary.len() - zip::END;
    let mut broken = |path, bytes: Vec<u8>, description: &str, expected, safe: &str| {
        files.push(HostileFile::new(
            path,
            Damaged,
            zip,
            bytes,
            description,
            expected,
            safe,
        ));
    };
    broken(
        "zip/cut-in-half.zip",
        ordinary[..ordinary.len() / 2].to_vec(),
        "The first half of an ordinary ZIP. The directory at the end is gone.",
        Refuse,
        "A clean error: damaged.",
    );
    broken(
        "zip/cut-in-directory.zip",
        ordinary[..start - 20].to_vec(),
        "Cut off inside the directory.",
        Refuse,
        "A clean error: damaged.",
    );
    let mut bytes = ordinary[..start].to_vec();
    bytes.extend(zip::end(65_000, 60, start as u32));
    broken(
        "zip/directory-past-end.zip",
        bytes,
        "The last record claims 65,000 items and a directory that starts where the file ends.",
        Refuse,
        "The claims are checked. A clean error: damaged.",
    );
    let mut wrong = good.clone();
    wrong.crc ^= 1;
    broken(
        "zip/wrong-checksum.zip",
        zip::build(&[wrong]),
        "The checksum of the only item is wrong.",
        ReadOrRefuse,
        "The name may be listed. If the item is ever unpacked: a clean error for that item.",
    );
    let mut unknown = good.clone();
    unknown.method = 77;
    broken(
        "zip/unknown-method.zip",
        zip::build(&[unknown]),
        "Compressed with a method that does not exist.",
        ReadOrRefuse,
        "The name may be listed. If the item is ever unpacked: not supported.",
    );

    let mut misleading = |path, bytes: Vec<u8>, description: &str, safe: &str| {
        files.push(HostileFile::new(
            path,
            Misleading,
            zip,
            bytes,
            description,
            ReadOrRefuse,
            safe,
        ));
    };
    let mut two_names = good.clone();
    two_names.local_name = Some(b"other-name.exe".to_vec());
    misleading(
        "zip/two-names.zip",
        zip::build(&[two_names]),
        "The directory calls the item readme.txt, but the header before the data calls it \
         other-name.exe.",
        "One of the names is used throughout, or a clean error.",
    );
    misleading(
        "zip/same-name-twice.zip",
        zip::build(&[good.clone(), Entry::stored(GOOD, b"a different text")]),
        "Two items with exactly the same name.",
        "Both are listed, or a clean error. One is never hidden silently.",
    );
    misleading(
        "zip/names-differ-in-case.zip",
        zip::build(&[
            good.clone(),
            Entry::stored("README.TXT", b"a different text"),
        ]),
        "Two names that are one file on Windows and two on Linux.",
        "Both are listed, or a clean error.",
    );
    // Ends like an empty ZIP, but the record before it lists an item.
    let mut bytes = zip::build(std::slice::from_ref(&good));
    let comment = bytes.len() - 2;
    bytes[comment] = zip::END as u8;
    bytes.extend(zip::end(0, 0, 0));
    misleading(
        "zip/second-ending.zip",
        bytes,
        "The comment at the end looks like the end of another, empty ZIP.",
        "The list, an empty list or a clean error.",
    );
    let mut bytes = b"This text stands in front of the ZIP.\n".to_vec();
    bytes.extend(&ordinary);
    misleading(
        "zip/text-in-front.zip",
        bytes,
        "Text in front of the ZIP, as in a self-extracting file. It shifts every position.",
        "The list, or a clean error.",
    );
    let mut locked = good.clone();
    locked.flags |= ENCRYPTED;
    misleading(
        "zip/marked-encrypted.zip",
        zip::build(&[locked]),
        "The item is marked as encrypted, although it is not.",
        "Listed as encrypted, or a clean error. No password is guessed.",
    );
    let mut claims = Entry::deflated("claims-4-gb.txt", ORDINARY.as_bytes());
    claims.size = u32::MAX - 1;
    misleading(
        "zip/claims-4-gb.zip",
        zip::build(&[claims]),
        "An item of 20 bytes that claims to unpack to 4 GB.",
        "No memory is reserved for the claim. Listed, or refused as suspicious.",
    );

    let large = Entry::repeated("zeros.bin", b"", &[0; 1 << 20], 24, b"");
    files.push(
        HostileFile::new(
            "zip/large-when-unpacked.zip",
            DecompressionLimit,
            zip,
            zip::build(std::slice::from_ref(&large)),
            "One item of 24 MB of zeros, about a thousand times smaller when packed.",
            ReadOrRefuse,
            "Listing unpacks nothing. If the item is ever unpacked, it stops at the reader's limit.",
        )
        .unpacks_to(u64::from(large.size)),
    );
    // The way the densest bombs work, but 20 items of 1 MB instead of thousands of large ones.
    let shared = Entry::repeated("copy-01.bin", b"", &[0; 1 << 20], 1, b"");
    let copies: Vec<Entry> = (1..=20)
        .map(|number| {
            let mut entry = shared.clone();
            entry.name = format!("copy-{number:02}.bin").into();
            entry.shares_data = number > 1;
            entry
        })
        .collect();
    files.push(
        HostileFile::new(
            "zip/shared-data.zip",
            DecompressionLimit,
            zip,
            zip::build(&copies),
            "20 items that all use the same packed bytes, 20 MB in all.",
            ReadOrRefuse,
            "A clean error is best, because no ordinary program does this. Otherwise the limit counts \
             all items together.",
        )
        .unpacks_to(20 << 20),
    );
    let many: Vec<Entry> = (1..=500)
        .map(|number| Entry::stored(&format!("{number}.txt"), b""))
        .collect();
    files.push(
        HostileFile::new(
            "zip/many-items.zip",
            DecompressionLimit,
            zip,
            zip::build(&many),
            "500 empty items. Set the limit for items below that to see it stop.",
            Read,
            "Every name is listed, or a clean error if the limit is lower.",
        )
        .text(&["1.txt", "500.txt"]),
    );

    let levels = 50;
    let mut nested = zip::build(std::slice::from_ref(&good));
    let mut unpacked = nested.len() as u64;
    for level in 1..levels {
        let mut next = Entry::deflated("next.zip", &nested);
        // Some levels do not get smaller. Store those, as ZIP programs do.
        if next.packed.len() >= nested.len() {
            next = Entry::stored("next.zip", &nested);
        }
        nested = zip::build(&[next]);
        if level + 1 < levels {
            unpacked += nested.len() as u64;
        }
    }
    files.push(
        HostileFile::new(
            "zip/fifty-deep.zip",
            DeepNesting,
            zip,
            nested,
            "A ZIP in a ZIP in a ZIP, 50 times, with a text file at the bottom.",
            Read,
            "The outer list only. The inner ZIP is named and never opened.",
        )
        .text(&["next.zip"])
        .unpacks_to(unpacked),
    );
    let path = "d/".repeat(2_000) + "bottom.txt";
    files.push(HostileFile::new(
        "zip/deep-folders.zip",
        DeepNesting,
        zip,
        zip::build(&[Entry::stored(&path, ORDINARY.as_bytes())]),
        "One file inside 2,000 folders. Its path has 4,010 characters.",
        ReadOrRefuse,
        "Listed, with a long name shown cut short, or a clean error.",
    ));

    for &(path, name, why) in UNSAFE {
        files.push(
            HostileFile::new(
                path,
                UnsafePath,
                zip,
                zip::build(&[good.clone(), Entry::stored(name, ORDINARY.as_bytes())]),
                format!("An ordinary item, and one whose name {why}."),
                ReadOrRefuse,
                MARKED,
            )
            .unsafe_names(&[name]),
        );
    }
    files.push(HostileFile::new(
        "zip/link-outside.zip",
        UnsafePath,
        zip,
        zip::build(&[
            Entry::link("link", "../../nearfold-does-not-exist"),
            Entry::stored("link/outside.txt", ORDINARY.as_bytes()),
        ]),
        "A link that points outside, followed by a file that would be written through it.",
        ReadOrRefuse,
        "The link is listed as a link and never created or followed, or a clean error.",
    ));
    files.push(HostileFile::new(
        "zip/name-reversed.zip",
        UnsafePath,
        zip,
        zip::build(&[Entry::stored("invoice \u{202e}fdp.exe", ORDINARY.as_bytes())]),
        "A name with a character that turns the reading direction, so that an .exe name seems to end \
         in .pdf. The content is plain text.",
        ReadOrRefuse,
        "Listed as an .exe, with the character shown or marked, or a clean error.",
    ));
    let mut raw = Entry::stored("", ORDINARY.as_bytes());
    raw.name = b"caf\x82 \xff\xfe.txt".to_vec();
    files.push(HostileFile::new(
        "zip/name-not-unicode.zip",
        UnsafePath,
        zip,
        zip::build(&[raw]),
        "A name in an old encoding, which is not valid UTF-8.",
        ReadOrRefuse,
        "Listed with a best guess of the name, or a clean error.",
    ));
}
