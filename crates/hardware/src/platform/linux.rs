//! Linux. Reads only what the kernel shows every user under /proc and /sys, and the system's own list
//! of device names.

use crate::{Disk, Graphics, Memory, Processor, Status, clean_name, vendor_name};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

/// Where Debian and Ubuntu, then Fedora and others, keep the names of PCI devices.
const DEVICE_NAMES: &[&str] = &["usr/share/misc/pci.ids", "usr/share/hwdata/pci.ids"];

pub fn memory() -> Memory {
    memory_in(Path::new("/"))
}

pub fn processor() -> Processor {
    processor_in(Path::new("/"))
}

pub fn graphics() -> Option<Vec<Graphics>> {
    graphics_in(Path::new("/"))
}

pub fn disk(folder: &Path) -> Disk {
    // Links are resolved between the two checks. Only a link that leads from a local folder to a
    // network one makes the system look there, and its free space is still not asked for.
    let local = |path: &Path| {
        fs::read("/proc/self/mountinfo").is_ok_and(|mounts| is_local(&mounts, path) == Some(true))
    };
    if !local(folder) {
        return Disk::default();
    }
    let Ok(folder) = fs::canonicalize(folder) else {
        return Disk::default();
    };
    if !local(&folder) || !folder.is_dir() {
        return Disk::default();
    }
    let Ok(found) = rustix::fs::statvfs(&folder) else {
        return Disk::default();
    };
    // Some special filesystems have no size and answer zero for everything.
    if found.f_blocks == 0 {
        return Disk::default();
    }
    Disk {
        total: found.f_blocks.checked_mul(found.f_frsize),
        free: found.f_bavail.checked_mul(found.f_frsize),
    }
}

fn memory_in(root: &Path) -> Memory {
    let text = fs::read_to_string(root.join("proc/meminfo")).unwrap_or_default();
    let bytes = |field: &str| {
        let value = text
            .lines()
            .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))?;
        // The file writes "kB" and means 1,024 bytes.
        let kib: u64 = value.trim().strip_suffix("kB")?.trim().parse().ok()?;
        kib.checked_mul(1024)
    };
    Memory {
        total: bytes("MemTotal"),
        available: bytes("MemAvailable"),
    }
}

fn processor_in(root: &Path) -> Processor {
    let cpus = root.join("sys/devices/system/cpu");
    let online = fs::read_to_string(cpus.join("online"))
        .ok()
        .and_then(|list| parse_list(&list));
    Processor {
        // On ARM, the kernel gives no name here.
        name: field(&root.join("proc/cpuinfo"), "model name"),
        cores: online.as_ref().and_then(|online| {
            // Threads of one core name the same group. One gap would make the count wrong.
            online
                .iter()
                .map(|cpu| {
                    let group = cpus.join(format!("cpu{cpu}/topology/thread_siblings_list"));
                    fs::read_to_string(group).ok()
                })
                .collect::<Option<HashSet<_>>>()
                .map(|groups| groups.len())
        }),
        threads: online.map(|online| online.len()),
    }
}

/// The first "name : value" line with this name. Stops there, because serial numbers can follow.
fn field(path: &Path, name: &str) -> Option<String> {
    let lines = BufReader::new(File::open(path).ok()?).lines();
    lines.map_while(Result::ok).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == name).then(|| clean_name(value))
    })?
}

/// Numbers written like "0-3,8".
fn parse_list(list: &str) -> Option<Vec<usize>> {
    let mut numbers = Vec::new();
    for part in list.trim().split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        numbers.extend(first.parse::<usize>().ok()?..=last.parse().ok()?);
    }
    (!numbers.is_empty()).then_some(numbers)
}

fn graphics_in(root: &Path) -> Option<Vec<Graphics>> {
    let pci = entries(&root.join("sys/bus/pci/devices"))?;
    let drm = entries(&root.join("sys/class/drm"))?;
    // Neither is there, so nothing can be said.
    if pci.is_none() && drm.is_none() {
        return None;
    }
    let mut found = Vec::new();
    for device in pci.unwrap_or_default() {
        // 0x03 is the class of display controllers. Without it the list could be incomplete.
        if number(&device.join("class"))? >> 16 == 0x03 {
            found.push(pci_graphics(root, &device));
        }
    }
    // Phones, tablets and small boards have graphics that are not on the PCI bus. The kernel gives
    // their driver, not a name.
    for node in drm.unwrap_or_default() {
        let is_render = node
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("renderD"));
        if is_render && !is_on_pci(&fs::canonicalize(node.join("device")).ok()?) {
            found.push(Graphics {
                status: Some(Status::Ready),
                ..Graphics::default()
            });
        }
    }
    Some(found)
}

/// What a folder holds, in a fixed order. `Some(None)` when there is no such folder.
#[allow(clippy::option_option)]
fn entries(folder: &Path) -> Option<Option<Vec<PathBuf>>> {
    let list = match fs::read_dir(folder) {
        Ok(list) => list,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(None),
        Err(_) => return None,
    };
    let mut paths = list
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    paths.sort();
    Some(Some(paths))
}

fn is_on_pci(device: &Path) -> bool {
    device
        .components()
        .any(|part| part.as_os_str().to_string_lossy().starts_with("pci"))
}

fn pci_graphics(root: &Path, device: &Path) -> Graphics {
    let vendor = number(&device.join("vendor"));
    let from_driver = || {
        // NVIDIA's own driver knows the exact model. The same file holds the card's unique ID, which
        // is left unread.
        let gpus = root.join("proc/driver/nvidia/gpus");
        field(&gpus.join(device.file_name()?).join("information"), "Model")
    };
    let from_list = || {
        let model = number(&device.join("device"))?;
        DEVICE_NAMES
            .iter()
            .find_map(|list| device_name(&root.join(list), vendor?, model))
    };
    Graphics {
        name: from_driver().or_else(from_list),
        vendor: vendor.and_then(vendor_name),
        // Only AMD's driver writes this to a file. NVIDIA's and Intel's do not.
        dedicated_memory: fs::read_to_string(device.join("mem_info_vram_total"))
            .ok()
            .and_then(|bytes| bytes.trim().parse().ok()),
        // Without a driver, the kernel does not say why.
        status: device.join("driver").exists().then_some(Status::Ready),
    }
}

/// A file that holds one number like "0x10de".
fn number(path: &Path) -> Option<u32> {
    let text = fs::read_to_string(path).ok()?;
    u32::from_str_radix(text.trim().strip_prefix("0x")?, 16).ok()
}

/// Looks a device up in pci.ids: vendors at the start of a line, their devices after one tab.
fn device_name(list: &Path, vendor: u32, device: u32) -> Option<String> {
    let text = fs::read(list).ok()?;
    let (vendor, device) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    text.split(|byte| *byte == b'\n')
        .skip_while(|line| !line.starts_with(vendor.as_bytes()))
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with(b"\t") || line.starts_with(b"#"))
        .find_map(|line| line.strip_prefix(device.as_bytes()))
        .and_then(|name| clean_name(&String::from_utf8_lossy(name)))
}

/// Whether a path is on a disk of this computer, going by the list of mounted filesystems. This looks
/// at the text of the path only, so it cannot hang on a server that is gone.
fn is_local(mounts: &[u8], path: &Path) -> Option<bool> {
    let mut best: Option<(usize, bool)> = None;
    for line in mounts.split(|byte| *byte == b'\n') {
        let mut fields = line.split(|byte| *byte == b' ');
        let Some(point) = fields.nth(4) else {
            continue;
        };
        let point = PathBuf::from(OsString::from_vec(unescape(point)));
        let kind = fields.skip_while(|field| *field != b"-").nth(1)?;
        let depth = point.components().count();
        // Of two mounts in one place, the later one is on top.
        if path.starts_with(&point) && best.is_none_or(|(deepest, _)| depth >= deepest) {
            best = Some((depth, !is_network(&String::from_utf8_lossy(kind))));
        }
    }
    best.map(|(_, local)| local)
}

/// Filesystems that reach another computer, or may. `fuse.` covers sshfs, rclone and similar;
/// `fuseblk`, which is a local disk, does not match.
fn is_network(kind: &str) -> bool {
    kind.starts_with("fuse.")
        || kind.starts_with("nfs")
        || [
            "9p",
            "afs",
            "autofs",
            "ceph",
            "cifs",
            "coda",
            "fuse",
            "gfs2",
            "glusterfs",
            "lustre",
            "ncpfs",
            "ocfs2",
            "smb3",
            "smbfs",
        ]
        .contains(&kind)
}

/// The list writes a space in a folder name as "\040".
fn unescape(text: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&byte, after)) = rest.split_first() {
        let code = after
            .get(..3)
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(code) if byte == b'\\' => {
                plain.push(code);
                rest = &after[3..];
            }
            _ => {
                plain.push(byte);
                rest = after;
            }
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// A made-up system folder with these files in it.
    fn system(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = root.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        root
    }

    #[test]
    fn nothing_readable_means_unknown() {
        let root = system(&[]);
        assert_eq!(memory_in(root.path()), Memory::default());
        assert_eq!(processor_in(root.path()), Processor::default());
        assert_eq!(graphics_in(root.path()), None);
    }

    #[test]
    fn memory_is_in_bytes_and_a_missing_line_is_unknown() {
        let root = system(&[(
            "proc/meminfo",
            "MemTotal:       16473216 kB\nMemFree: 5 kB\n",
        )]);
        let memory = memory_in(root.path());
        assert_eq!(memory.total, Some(16_473_216 * 1024));
        assert_eq!(memory.available, None);
        let odd = system(&[("proc/meminfo", "MemTotal: lots\nMemAvailable: 12 MB\n")]);
        assert_eq!(memory_in(odd.path()), Memory::default());
    }

    #[test]
    fn threads_of_one_core_count_once() {
        let root = system(&[
            (
                "proc/cpuinfo",
                "processor\t: 0\nmodel name\t: Some  CPU @ 2.60GHz\n\nSerial\t\t: 1234\n",
            ),
            ("sys/devices/system/cpu/online", "0-2,4\n"),
            (
                "sys/devices/system/cpu/cpu0/topology/thread_siblings_list",
                "0,2\n",
            ),
            (
                "sys/devices/system/cpu/cpu1/topology/thread_siblings_list",
                "1\n",
            ),
            (
                "sys/devices/system/cpu/cpu2/topology/thread_siblings_list",
                "0,2\n",
            ),
            (
                "sys/devices/system/cpu/cpu4/topology/thread_siblings_list",
                "4\n",
            ),
        ]);
        let expected = Processor {
            name: Some("Some CPU @ 2.60GHz".into()),
            cores: Some(3),
            threads: Some(4),
        };
        assert_eq!(processor_in(root.path()), expected);

        let gap = "sys/devices/system/cpu/cpu4/topology/thread_siblings_list";
        fs::remove_file(root.path().join(gap)).unwrap();
        let processor = processor_in(root.path());
        assert_eq!((processor.cores, processor.threads), (None, Some(4)));
    }

    #[test]
    fn a_processor_without_a_name_does_not_give_its_serial_number() {
        let root = system(&[(
            "proc/cpuinfo",
            "processor\t: 0\nCPU part\t: 0xd08\n\nSerial\t\t: 100000001234\nModel\t\t: Some Board\n",
        )]);
        assert_eq!(processor_in(root.path()).name, None);
    }

    const NAMES: &str = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t1cbb  Wrong vendor\n\
        \t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n\
        10de  NVIDIA Corporation\n\t1cba  Another\n\t1cbb  GP107GLM [Quadro P1000 Mobile]\n\
        \t\t1cbc 0001  A maker's version\n8086  Intel Corporation\n\t1cbc  Not this one\n";

    fn device(address: &str, class: &str, vendor: &str, model: &str) -> [(String, String); 3] {
        let file = |name, text: &str| {
            (
                format!("sys/bus/pci/devices/{address}/{name}"),
                format!("{text}\n"),
            )
        };
        [
            file("class", class),
            file("vendor", vendor),
            file("device", model),
        ]
    }

    #[test]
    fn graphics_are_named_and_other_devices_left_out() {
        let devices = [
            device("0000:00:1f.3", "0x040300", "0x8086", "0xa348"),
            device("0000:01:00.0", "0x030200", "0x10de", "0x1cbb"),
            device("0000:02:00.0", "0x030000", "0x10de", "0x1cbb"),
            device("0000:03:00.0", "0x030000", "0x1002", "0x73bf"),
            device("0000:04:00.0", "0x030000", "0x10de", "0x1cbc"),
            device("0000:05:00.0", "0x038000", "0xabcd", "0x0001"),
        ]
        .concat();
        let mut files: Vec<(&str, &str)> = devices
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        files.extend([
            ("usr/share/misc/pci.ids", NAMES),
            (
                "proc/driver/nvidia/gpus/0000:02:00.0/information",
                "Model: \t\t Quadro P1000\nIRQ:   \t\t 130\nGPU UUID: \t GPU-1234\n",
            ),
            (
                "sys/bus/pci/devices/0000:03:00.0/mem_info_vram_total",
                "17163091968\n",
            ),
            ("sys/bus/pci/devices/0000:03:00.0/driver/uevent", ""),
        ]);
        let root = system(&files);
        let card = |name: Option<&str>, vendor, dedicated_memory| Graphics {
            name: name.map(str::to_owned),
            vendor,
            dedicated_memory,
            status: None,
        };
        assert_eq!(
            graphics_in(root.path()).unwrap(),
            [
                card(Some("GP107GLM [Quadro P1000 Mobile]"), Some("NVIDIA"), None),
                card(Some("Quadro P1000"), Some("NVIDIA"), None),
                Graphics {
                    status: Some(Status::Ready),
                    ..card(
                        Some("Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]"),
                        Some("AMD"),
                        Some(17_163_091_968)
                    )
                },
                card(None, Some("NVIDIA"), None),
                card(None, None, None),
            ]
        );

        // One device that cannot be judged leaves the whole list unknown, not one short.
        fs::remove_file(root.path().join(&devices[0].0)).unwrap();
        assert_eq!(graphics_in(root.path()), None);
    }

    #[test]
    fn graphics_off_the_pci_bus_are_counted_without_a_name() {
        let root = system(&[
            ("sys/devices/platform/v3d/uevent", ""),
            ("sys/devices/pci0000:00/0000:00:02.0/virtio0/uevent", ""),
            ("sys/class/drm/version", "drm"),
        ]);
        for (node, target) in [
            ("renderD128", "platform/v3d"),
            ("card0", "platform/v3d"),
            ("renderD129", "pci0000:00/0000:00:02.0/virtio0"),
        ] {
            let node = root.path().join("sys/class/drm").join(node);
            fs::create_dir(&node).unwrap();
            symlink(
                root.path().join("sys/devices").join(target),
                node.join("device"),
            )
            .unwrap();
        }
        assert_eq!(
            graphics_in(root.path()),
            Some(vec![Graphics {
                status: Some(Status::Ready),
                ..Graphics::default()
            }])
        );
    }

    #[test]
    fn network_folders_are_recognised_from_the_mount_list() {
        let mounts = b"22 1 8:1 / / rw shared:1 - ext4 /dev/sda1 rw\n\
            30 22 0:40 / /mnt/my\\040share rw - cifs //server/share rw\n\
            31 22 0:41 / /home/me/remote rw shared:2 master:3 - fuse.sshfs me@server: rw\n\
            32 22 8:2 / /mnt/windows rw - fuseblk /dev/sda2 rw\n\
            33 22 0:42 / /auto rw - autofs systemd-1 rw\n\
            34 33 8:3 / /auto rw - ext4 /dev/sda3 rw\n";
        let local = |path: &str| is_local(mounts, Path::new(path));
        assert_eq!(local("/home/me"), Some(true));
        assert_eq!(local("/home/me/remote/models"), Some(false));
        assert_eq!(local("/home/me/remote-not"), Some(true));
        assert_eq!(local("/mnt/my share/models"), Some(false));
        assert_eq!(local("/mnt/windows"), Some(true));
        assert_eq!(local("/auto/x"), Some(true));
        assert_eq!(is_local(b"", Path::new("/home")), None);
    }

    #[test]
    fn lists_of_numbers() {
        assert_eq!(parse_list("0-3,8\n"), Some(vec![0, 1, 2, 3, 8]));
        assert_eq!(parse_list("0"), Some(vec![0]));
        assert_eq!(parse_list("\n"), None);
        assert_eq!(parse_list("0-x"), None);
    }
}
