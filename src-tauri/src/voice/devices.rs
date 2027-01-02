//! The microphones and speakers of this PC by name, and the one the person chose.

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::{Device, Host};
use serde::Serialize;

/// The setting when the system decides.
const USUAL: &str = "system";

#[derive(Debug, Default, Serialize)]
pub struct Devices {
    microphones: Vec<String>,
    speakers: Vec<String>,
}

fn name(device: &Device) -> Option<String> {
    let found = device.description().ok()?;
    Some(found.name().trim().to_owned()).filter(|name| !name.is_empty())
}

/// Each name once, in the order of the alphabet.
fn names(devices: impl Iterator<Item = Device>) -> Vec<String> {
    let mut names: Vec<String> = devices.filter_map(|device| name(&device)).collect();
    names.sort();
    names.dedup();
    names
}

/// Asks the system, which opens none of them.
pub fn all() -> Devices {
    let host = cpal::default_host();
    Devices {
        microphones: host.input_devices().map(names).unwrap_or_default(),
        speakers: host.output_devices().map(names).unwrap_or_default(),
    }
}

/// The chosen one. When it is not connected, the one that the system uses.
pub fn microphone(host: &Host, wanted: &str) -> Option<Device> {
    let mut all = (wanted != USUAL)
        .then(|| host.input_devices().ok())
        .flatten();
    all.as_mut()
        .and_then(|all| all.find(|device| name(device).as_deref() == Some(wanted)))
        .or_else(|| host.default_input_device())
}

pub fn speaker(host: &Host, wanted: &str) -> Option<Device> {
    let mut all = (wanted != USUAL)
        .then(|| host.output_devices().ok())
        .flatten();
    all.as_mut()
        .and_then(|all| all.find(|device| name(device).as_deref() == Some(wanted)))
        .or_else(|| host.default_output_device())
}
