use std::sync::mpsc::Receiver;
use std::time::Duration;

use crate::device_protocol::DeviceFamily;
use crate::donner_protocol::{self, ClockSourceValue, FirmwareVersion, SettingsSnapshot};
use crate::error::Td3Error;
use crate::midi_io;
use crate::td3_protocol::{self, SyncSource, SyncSourceFailurePolicy};

pub struct MidiSessionConfig<'a> {
    pub family: DeviceFamily,
    pub input_port_name: &'a str,
    pub output_port_name: &'a str,
    pub strict_name_match: bool,
    pub timeout: Duration,
    pub sync_source_policy: SyncSourceFailurePolicy,
}

/// Clock source of the connected device, as last read or set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceClockSource {
    Td3(SyncSource),
    /// Raw Clock Source byte from the B1 settings block.
    B1(u8),
}

impl DeviceClockSource {
    /// Wire identifier: `int`, `din`, `usb`, `trig`, `auto`, or the raw
    /// byte in hex for an unmapped B1 value.
    pub fn as_str(&self) -> String {
        match self {
            Self::Td3(source) => source.as_str().to_owned(),
            Self::B1(byte) => match ClockSourceValue::from_byte(*byte) {
                Some(value) => value.wire_name().to_owned(),
                None => format!("0x{byte:02x}"),
            },
        }
    }
}

/// Donner B1 state captured at connect time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B1SessionState {
    pub firmware: FirmwareVersion,
    /// Settings block as read by the probe, kept for restore comparisons.
    pub initial_settings: SettingsSnapshot,
    /// Multi Trigger byte as last read or set by this session.
    pub multi_trigger: u8,
}

/// Identity and clock state of an established device session.
pub struct DeviceSessionInfo {
    pub family: DeviceFamily,
    pub product_name: String,
    pub firmware_version: String,
    pub clock_source: DeviceClockSource,
    pub sync_source_error: Option<Td3Error>,
    pub b1: Option<B1SessionState>,
}

pub struct EstablishedMidiSession {
    pub out_conn: midir::MidiOutputConnection,
    pub rx: Receiver<Vec<u8>>,
    pub in_conn: midir::MidiInputConnection<()>,
    pub info: DeviceSessionInfo,
}

/// Open the configured ports and identify the device with the probe of the
/// configured family. A TD-3 session runs the TD-3 product, firmware, and
/// configuration queries; a B1 session runs the B1 firmware and settings
/// reads. Neither probe changes device state.
pub fn establish_midi_session(
    config: MidiSessionConfig<'_>,
) -> Result<EstablishedMidiSession, Td3Error> {
    let (mut out_conn, rx, in_conn) = midi_io::open_device_with_retry(
        config.output_port_name,
        config.input_port_name,
        config.strict_name_match,
        "td3-web",
        "",
    )?;

    let info = match config.family {
        DeviceFamily::Td3 => {
            let info = td3_protocol::establish_session(
                &mut out_conn,
                &rx,
                config.timeout,
                config.sync_source_policy,
            )?;
            DeviceSessionInfo {
                family: DeviceFamily::Td3,
                product_name: info.product_name,
                firmware_version: info.firmware_version,
                clock_source: DeviceClockSource::Td3(info.sync_source),
                sync_source_error: info.sync_source_error,
                b1: None,
            }
        }
        DeviceFamily::DonnerB1 => {
            let info = donner_protocol::probe_b1(&mut out_conn, &rx, config.timeout)?;
            DeviceSessionInfo {
                family: DeviceFamily::DonnerB1,
                product_name: DeviceFamily::DonnerB1.display_name().to_owned(),
                firmware_version: info.firmware.as_text(),
                clock_source: DeviceClockSource::B1(info.settings.clock_source_byte()),
                sync_source_error: None,
                b1: Some(B1SessionState {
                    firmware: info.firmware,
                    multi_trigger: info.settings.multi_trigger_byte(),
                    initial_settings: info.settings,
                }),
            }
        }
    };

    Ok(EstablishedMidiSession {
        out_conn,
        rx,
        in_conn,
        info,
    })
}
