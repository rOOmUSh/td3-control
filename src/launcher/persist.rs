//! Persistence helpers for launcher-controlled startup settings.

use std::collections::HashMap;
use std::path::Path;

use crate::device_protocol::DeviceFamily;
use crate::env_metadata;
use crate::env_writer;
use crate::error::Td3Error;

use super::child_args::{LauncherDeviceChoice, LauncherMidiChoice};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherPersistChoice {
    pub device: LauncherDeviceChoice,
    pub web_port: u16,
    pub midi: LauncherMidiChoice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherPersistReport {
    pub midi_persisted: bool,
}

/// Env updates for a launcher choice: the TD-3 scratch, the web port, the
/// device family, the B1 scratch slot for a B1 choice, and the MIDI port
/// substring when input and output share one exact name.
pub fn build_updates(choice: &LauncherPersistChoice) -> Result<HashMap<String, String>, Td3Error> {
    let mut updates = HashMap::new();
    updates.insert(
        "UI_SCRATCH_PATTERN".to_string(),
        choice.device.scratch.clone(),
    );
    updates.insert("WEB_PORT".to_string(), choice.web_port.to_string());
    updates.insert(
        "MIDI_DEVICE_FAMILY".to_string(),
        choice.device.family.wire_name().to_string(),
    );
    if choice.device.family == DeviceFamily::DonnerB1 {
        updates.insert(
            "UI_B1_SCRATCH_SLOT".to_string(),
            choice.device.b1_slot.to_string(),
        );
    }

    if let LauncherMidiChoice::ExactPair { input, output } = &choice.midi {
        if input == output {
            updates.insert("MIDI_PORT_SUBSTRING".to_string(), input.clone());
            updates.insert("MIDI_STRICT_NAME_MATCH".to_string(), "1".to_string());
        }
    }

    for (key, value) in &updates {
        env_metadata::validate_value(key, value)?;
    }

    Ok(updates)
}

pub fn persist_launcher_choice(
    env_path: &Path,
    choice: &LauncherPersistChoice,
) -> Result<LauncherPersistReport, Td3Error> {
    let updates = build_updates(choice)?;
    env_writer::apply_updates(env_path, &updates)?;
    Ok(LauncherPersistReport {
        midi_persisted: updates.contains_key("MIDI_PORT_SUBSTRING"),
    })
}
