//! What this PC has: memory, processor, graphics and free disk space (RES-02).
//!
//! `None` means the system did not say. Show it as "unknown"; never replace it with an estimate.
//! Nothing here needs administrator rights, opens a connection or starts a program. No serial number,
//! hardware ID, computer name or user name is kept, and the report does not contain the folder.
//!
//! Call it away from the interface thread: waking a graphics card or a sleeping disk takes time.

mod platform;

use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    pub memory: Memory,
    pub processor: Processor,
    /// The graphics devices the system lists, also those it does not use: see [`Graphics::status`].
    /// Empty when it lists none that are real hardware, which on Windows includes a card that has no
    /// driver of its own. `None` when the list cannot be read.
    pub graphics: Option<Vec<Graphics>>,
    pub disk: Disk,
}

/// In bytes, as the system counts it. A little less than is fitted, because the firmware and some
/// graphics chips keep a part for themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: Option<u64>,
    /// What programs could use now without pushing others out.
    pub available: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Processor {
    pub name: Option<String>,
    /// Physical cores that are switched on, over all processors.
    pub cores: Option<usize>,
    /// What the system can run at once. Twice the cores on many processors.
    pub threads: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Graphics {
    /// On Linux this can name a family of cards, when the system's list does not tell them apart.
    pub name: Option<String>,
    pub vendor: Option<&'static str>,
    /// Bytes set aside for graphics alone. Small or zero for a chip that shares the main memory.
    pub dedicated_memory: Option<u64>,
    pub status: Option<Status>,
}

/// Whether the system can use a graphics device. Programs can only use one that is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// A driver is running it.
    Ready,
    /// Someone switched it off, on Windows in Device Manager. Linux has no such setting.
    Disabled,
    /// Windows reports another problem with it.
    NotWorking,
}

/// The disk that holds one folder, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disk {
    pub total: Option<u64>,
    /// What this user may still write, which can be less than all that is free.
    pub free: Option<u64>,
}

/// Reads everything once. `folder` is where something large would be stored.
pub fn detect(folder: &Path) -> Hardware {
    Hardware {
        memory: platform::memory(),
        processor: platform::processor(),
        graphics: platform::graphics(),
        disk: disk(folder),
    }
}

/// Space on the disk that holds `folder`, which must be an existing folder given by its full path.
/// Unknown for a network folder, because asking would contact another computer.
pub fn disk(folder: &Path) -> Disk {
    if !folder.is_absolute() {
        return Disk::default();
    }
    platform::disk(folder)
}

/// Processor and graphics names come padded, and sometimes say only that they are unknown.
fn clean_name(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty() && !name.eq_ignore_ascii_case("unknown")).then_some(name)
}

/// From the PCI vendor number. It names a company, not one device.
fn vendor_name(id: u32) -> Option<&'static str> {
    match id {
        0x1002 => Some("AMD"),
        0x10de => Some("NVIDIA"),
        0x8086 => Some("Intel"),
        0x1414 => Some("Microsoft"),
        0x5143 | 0x4d4f_4351 => Some("Qualcomm"),
        _ => None,
    }
}

struct OrUnknown<T>(Option<T>);

impl<T: fmt::Display> fmt::Display for OrUnknown<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(value) => value.fmt(f),
            None => f.write_str("unknown"),
        }
    }
}

fn size(bytes: Option<u64>) -> OrUnknown<String> {
    const GIB: f64 = (1_u64 << 30) as f64;
    OrUnknown(bytes.map(|bytes| format!("{:.1} GiB", bytes as f64 / GIB)))
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ready => "ready",
            Self::Disabled => "disabled",
            Self::NotWorking => "not working",
        })
    }
}

impl fmt::Display for Hardware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            memory,
            processor,
            graphics,
            disk,
        } = self;
        writeln!(
            f,
            "Memory: {} in total, {} available",
            size(memory.total),
            size(memory.available)
        )?;
        writeln!(
            f,
            "Processor: {}, cores: {}, threads: {}",
            OrUnknown(processor.name.as_ref()),
            OrUnknown(processor.cores),
            OrUnknown(processor.threads)
        )?;
        match graphics {
            None => writeln!(f, "Graphics: unknown")?,
            Some(list) if list.is_empty() => writeln!(f, "Graphics: none reported")?,
            Some(list) => {
                for device in list {
                    writeln!(
                        f,
                        "Graphics: {}, made by: {}, own memory: {}, status: {}",
                        OrUnknown(device.name.as_ref()),
                        OrUnknown(device.vendor),
                        size(device.dedicated_memory),
                        OrUnknown(device.status)
                    )?;
                }
            }
        }
        write!(
            f,
            "Disk: {} in total, {} free",
            size(disk.total),
            size(disk.free)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_read_is_shown_as_unknown() {
        let mut hardware = Hardware {
            memory: Memory::default(),
            processor: Processor::default(),
            graphics: None,
            disk: Disk::default(),
        };
        assert_eq!(
            hardware.to_string(),
            "Memory: unknown in total, unknown available\n\
             Processor: unknown, cores: unknown, threads: unknown\n\
             Graphics: unknown\n\
             Disk: unknown in total, unknown free"
        );
        hardware.graphics = Some(Vec::new());
        assert!(hardware.to_string().contains("Graphics: none reported"));
        hardware.graphics = Some(vec![Graphics {
            dedicated_memory: Some(4 << 30),
            ..Graphics::default()
        }]);
        assert!(
            hardware.to_string().contains(
                "Graphics: unknown, made by: unknown, own memory: 4.0 GiB, status: unknown"
            )
        );
    }

    #[test]
    fn names_are_tidied_and_empty_ones_dropped() {
        assert_eq!(
            clean_name("  Intel(R)  Core(TM) i7 \n").as_deref(),
            Some("Intel(R) Core(TM) i7")
        );
        assert_eq!(clean_name("  "), None);
        assert_eq!(clean_name("Unknown"), None);
    }
}
