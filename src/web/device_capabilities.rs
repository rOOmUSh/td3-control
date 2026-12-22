//! Optional device features derived from the device family and the probed
//! firmware version. Every function is pure so the detection rule is
//! testable without a MIDI port.

use crate::device_protocol::DeviceFamily;

/// Firmware version string, as produced by `probe_device`, whose TD-3
/// accepts Filter Cutoff (CC 74) and Pitch Bend over USB MIDI.
pub(crate) const DEVICE_CONTROL_FIRMWARE: &str = "2.0.1";

/// True when the probed TD-3 firmware is the version that accepts Filter
/// Cutoff (CC 74) and Pitch Bend over USB MIDI. The product name plays
/// no part: firmware 2.0.1 alone enables the controls.
pub(crate) fn supports_device_controls(firmware: &str) -> bool {
    firmware == DEVICE_CONTROL_FIRMWARE
}

/// What the connected device can do. Built once per session from the
/// family and firmware; every handler that sends a family-specific message
/// checks the relevant flag before touching MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub family: DeviceFamily,
    /// Longest pattern the device stores.
    pub max_steps: u8,
    /// Physical pattern slots on the device.
    pub physical_slots: u16,
    /// Ratchet editing is offered for this family.
    pub ratchet: bool,
    /// Program Change is sent by any application workflow.
    pub program_change: bool,
    /// Filter Cutoff over CC 74.
    pub filter_cutoff: bool,
    /// Pitch Bend.
    pub pitch_bend: bool,
    /// Pattern memory writes.
    pub pattern_write: bool,
    /// Host-sequenced Note On/Off playback.
    pub host_notes: bool,
    /// Device-sequenced playback under host MIDI clock.
    pub clock_playback: bool,
    /// The native pattern format stores a triplet flag.
    pub native_triplet: bool,
}

impl DeviceCapabilities {
    /// Legacy `device_controls` value: both controls available.
    pub const fn device_controls(&self) -> bool {
        self.filter_cutoff && self.pitch_bend
    }
}

/// Capabilities for a probed device.
///
/// TD-3: everything except ratchet and Program Change, with the two USB
/// controls gated on firmware 2.0.1. Donner B1: 16 steps, 128 slots, no
/// ratchet, no Program Change, no cutoff, no pitch bend, no native triplet
/// flag; firmware plays no part.
pub(crate) fn capabilities_for(family: DeviceFamily, firmware: &str) -> DeviceCapabilities {
    match family {
        DeviceFamily::Td3 => {
            let controls = supports_device_controls(firmware);
            DeviceCapabilities {
                family,
                max_steps: 16,
                physical_slots: family.physical_slot_count(),
                ratchet: false,
                program_change: false,
                filter_cutoff: controls,
                pitch_bend: controls,
                pattern_write: true,
                host_notes: true,
                clock_playback: true,
                native_triplet: true,
            }
        }
        DeviceFamily::DonnerB1 => DeviceCapabilities {
            family,
            max_steps: 16,
            physical_slots: family.physical_slot_count(),
            ratchet: false,
            program_change: false,
            filter_cutoff: false,
            pitch_bend: false,
            pattern_write: true,
            host_notes: true,
            clock_playback: true,
            native_triplet: false,
        },
    }
}

/// Maximum CC 74 value.
pub(crate) const MAX_FILTER_CUTOFF: u16 = 127;
/// Maximum 14-bit pitch bend value.
pub(crate) const MAX_PITCH_BEND: u16 = 16383;

/// Filter Cutoff as a Control Change message: `[status, 0x4A, value]`.
/// `status` must already carry the channel nibble (`0xB0 | channel`).
/// Returns `None` when `value` exceeds 127.
pub(crate) fn filter_cutoff_bytes(status: u8, value: u16) -> Option<[u8; 3]> {
    if value > MAX_FILTER_CUTOFF {
        return None;
    }
    Some([status, 0x4A, value as u8])
}

/// Pitch Bend as `[status, low 7 bits, high 7 bits]`. `status` must
/// already carry the channel nibble (`0xE0 | channel`). Returns `None`
/// when `value` exceeds 16383.
pub(crate) fn pitch_bend_bytes(status: u8, value: u16) -> Option<[u8; 3]> {
    if value > MAX_PITCH_BEND {
        return None;
    }
    Some([status, (value & 0x7F) as u8, (value >> 7) as u8])
}
