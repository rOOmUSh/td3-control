use super::error::DonnerError;
use super::frame::parse_frame;
use super::messages::CMD_SETTINGS_RESPONSE;

/// Number of data bytes in a `76` settings response.
pub const SETTINGS_DATA_LEN: usize = 50;
/// Offset of the Multi Trigger byte inside the settings data.
const MULTI_TRIGGER_OFFSET: usize = 5;
/// Offset of the Clock Source byte inside the settings data.
const CLOCK_SOURCE_OFFSET: usize = 6;

/// Opaque copy of the 50 settings data bytes returned by command `75`.
///
/// Only the Multi Trigger and Clock Source bytes have verified positions.
/// Every other byte is preserved as observed and never written back as a
/// block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsSnapshot {
    data: [u8; SETTINGS_DATA_LEN],
}

impl SettingsSnapshot {
    pub fn data(&self) -> &[u8; SETTINGS_DATA_LEN] {
        &self.data
    }

    /// Raw Clock Source byte at the verified offset.
    pub fn clock_source_byte(&self) -> u8 {
        self.data[CLOCK_SOURCE_OFFSET]
    }

    /// Raw Multi Trigger byte at the verified offset.
    pub fn multi_trigger_byte(&self) -> u8 {
        self.data[MULTI_TRIGGER_OFFSET]
    }
}

/// Parse a `76` settings response frame.
pub fn parse_settings_response(frame: &[u8]) -> Result<SettingsSnapshot, DonnerError> {
    let payload = parse_frame(frame)?;
    if payload[0] != CMD_SETTINGS_RESPONSE {
        return Err(DonnerError::WrongCommand {
            operation: "settings read",
            expected: CMD_SETTINGS_RESPONSE,
            actual: payload[0],
        });
    }
    let expected = 1 + SETTINGS_DATA_LEN;
    if payload.len() != expected {
        return Err(DonnerError::WrongPayloadLength {
            operation: "settings read",
            expected,
            actual: payload.len(),
        });
    }
    let mut data = [0_u8; SETTINGS_DATA_LEN];
    data.copy_from_slice(&payload[1..]);
    Ok(SettingsSnapshot { data })
}
