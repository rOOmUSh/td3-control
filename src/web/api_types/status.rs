use serde::{Deserialize, Serialize};

use crate::web::device_capabilities::DeviceCapabilities;

// ---------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct StatusResponse {
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    pub playing: bool,
    /// Truncated integer BPM. Kept for wire compatibility with older
    /// clients; new clients should read `centibpm` for 0.01 precision.
    pub bpm: u32,
    /// Current tempo in centi-BPM (BPM x 100). Exposes the full
    /// fractional tempo the clock thread is running at.
    pub centibpm: u32,
    /// Wire identifier of the device's clock source: "int", "din", "usb",
    /// "trig", or "auto" (Donner B1 only). `None` when no MIDI session is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_source: Option<String>,
    /// True when the connected device accepts Filter Cutoff and Pitch
    /// Bend through `/api/device/*`. Absent when no session is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_controls: Option<bool>,
    /// Configured device family: "td3" or "b1". Present whether or not a
    /// session is open, because it is a startup setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_family: Option<String>,
    /// Capabilities of the connected device. Absent when no session is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<DeviceCapabilitiesDto>,
    /// Label of the configured scratch target for the configured family,
    /// for example "G1-P1A" or "B1-128".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scratch_target: Option<String>,
    /// Application version from the crate manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
}

/// Wire form of `DeviceCapabilities`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DeviceCapabilitiesDto {
    pub family: String,
    pub max_steps: u8,
    pub physical_slots: u16,
    pub ratchet: bool,
    pub program_change: bool,
    pub filter_cutoff: bool,
    pub pitch_bend: bool,
    pub pattern_write: bool,
    pub host_notes: bool,
    pub clock_playback: bool,
    pub native_triplet: bool,
}

impl From<&DeviceCapabilities> for DeviceCapabilitiesDto {
    fn from(caps: &DeviceCapabilities) -> Self {
        Self {
            family: caps.family.wire_name().to_string(),
            max_steps: caps.max_steps,
            physical_slots: caps.physical_slots,
            ratchet: caps.ratchet,
            program_change: caps.program_change,
            filter_cutoff: caps.filter_cutoff,
            pitch_bend: caps.pitch_bend,
            pattern_write: caps.pattern_write,
            host_notes: caps.host_notes,
            clock_playback: caps.clock_playback,
            native_triplet: caps.native_triplet,
        }
    }
}

#[derive(Deserialize)]
pub struct SetSyncSourceRequest {
    pub source: String,
}

#[derive(Serialize)]
pub struct SetSyncSourceResponse {
    pub source: String,
}

// ---------------------------------------------------------------------------
// Ports
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize)]
pub struct PortsResponse {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

// ---------------------------------------------------------------------------
// Connect / Disconnect
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct ConnectRequest {
    pub in_port: Option<String>,
    pub out_port: Option<String>,
}

#[derive(Serialize)]
pub struct ConnectResponse {
    pub product_name: String,
    pub firmware: String,
    /// True when the connected device accepts Filter Cutoff and Pitch
    /// Bend through `/api/device/*`.
    pub device_controls: bool,
    /// Device family that answered: "td3" or "b1".
    pub device_family: String,
    pub capabilities: DeviceCapabilitiesDto,
}

#[derive(Serialize, Deserialize)]
pub struct DisconnectResponse {
    pub disconnected: bool,
}
