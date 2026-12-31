//! What the interface is told about this PC. `None` means that the system did not say.

use nearfold_hardware::{Hardware, Status};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThisPc {
    memory: Option<u64>,
    memory_available: Option<u64>,
    processor: Option<String>,
    cores: Option<usize>,
    threads: Option<usize>,
    /// `None` when the list cannot be read. Empty when the system lists none.
    graphics: Option<Vec<Card>>,
    disk: Option<u64>,
    disk_free: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    name: Option<String>,
    /// Bytes set aside for graphics alone.
    memory: Option<u64>,
    status: Option<&'static str>,
}

impl From<Hardware> for ThisPc {
    fn from(found: Hardware) -> Self {
        let card = |card: nearfold_hardware::Graphics| Card {
            name: card.name.or_else(|| card.vendor.map(str::to_owned)),
            memory: card.dedicated_memory,
            status: card.status.map(|status| match status {
                Status::Ready => "ready",
                Status::Disabled => "disabled",
                Status::NotWorking => "not_working",
            }),
        };
        Self {
            memory: found.memory.total,
            memory_available: found.memory.available,
            processor: found.processor.name,
            cores: found.processor.cores,
            threads: found.processor.threads,
            graphics: found
                .graphics
                .map(|cards| cards.into_iter().map(card).collect()),
            disk: found.disk.total,
            disk_free: found.disk.free,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nearfold_hardware::{Disk, Graphics, Memory, Processor};

    #[test]
    fn what_the_system_did_not_say_stays_unknown() {
        let found = Hardware {
            memory: Memory::default(),
            processor: Processor {
                cores: Some(6),
                ..Processor::default()
            },
            graphics: Some(vec![Graphics {
                vendor: Some("NVIDIA"),
                status: Some(Status::Disabled),
                ..Graphics::default()
            }]),
            disk: Disk::default(),
        };
        let told = serde_json::to_value(ThisPc::from(found)).unwrap();
        assert_eq!(
            told,
            serde_json::json!({
                "memory": null, "memoryAvailable": null, "processor": null, "cores": 6, "threads": null,
                "graphics": [{ "name": "NVIDIA", "memory": null, "status": "disabled" }],
                "disk": null, "diskFree": null,
            })
        );
    }

    #[test]
    fn this_pc_says_something() {
        let told = ThisPc::from(nearfold_hardware::detect(&std::env::temp_dir()));
        assert!(told.memory.is_some() && told.threads.is_some() && told.disk_free.is_some());
    }
}
