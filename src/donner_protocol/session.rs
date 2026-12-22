use std::time::Duration;

use super::exchange::exchange_b1;
use super::frame::parse_frame;
use super::messages::{
    parse_version_response, version_request, FirmwareVersion, CMD_VERSION_RESPONSE,
};
use super::messages::{settings_read_request, CMD_SETTINGS_RESPONSE};
use super::settings::{parse_settings_response, SettingsSnapshot, SETTINGS_DATA_LEN};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;

/// Result of the read-only Donner B1 probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B1DeviceInfo {
    pub firmware: FirmwareVersion,
    pub settings: SettingsSnapshot,
}

/// Identify a Donner B1 without changing any device state.
///
/// Sends the firmware version query and the settings read. Both replies are
/// validated by command byte and length. A device that answers neither
/// within `timeout` yields `Td3Error::Timeout`; a reply with the wrong shape
/// yields `Td3Error::Donner`.
pub fn probe_b1<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    timeout: Duration,
) -> Result<B1DeviceInfo, Td3Error> {
    let version_frame = exchange_b1(
        sender,
        rx,
        "B1 firmware version",
        &version_request(),
        timeout,
        |frame| frame_command(frame) == Some(CMD_VERSION_RESPONSE),
    )?;
    let firmware = parse_version_response(&version_frame)?;

    let settings_frame = exchange_b1(
        sender,
        rx,
        "B1 settings read",
        &settings_read_request(),
        timeout,
        |frame| {
            frame_command(frame) == Some(CMD_SETTINGS_RESPONSE)
                && parse_frame(frame).map(|p| p.len()) == Ok(1 + SETTINGS_DATA_LEN)
        },
    )?;
    let settings = parse_settings_response(&settings_frame)?;

    Ok(B1DeviceInfo { firmware, settings })
}

/// Command byte of a validated B1 frame, `None` for anything else.
pub(super) fn frame_command(frame: &[u8]) -> Option<u8> {
    parse_frame(frame)
        .ok()
        .and_then(|payload| payload.first().copied())
}
