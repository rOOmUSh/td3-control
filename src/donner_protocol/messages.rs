use super::error::DonnerError;
use super::frame::{build_frame, parse_frame};
use crate::device_protocol::B1_BLOCK_COUNT;
use crate::donner_pattern::BODY_LEN;

/// Write response: `01 00 <command> <status>`.
pub const CMD_WRITE_RESPONSE: u8 = 0x01;
/// Firmware version request: `08 00`.
pub const CMD_VERSION_REQUEST: u8 = 0x08;
/// Firmware version response: `09 00 <major> <minor> <patch>`.
pub const CMD_VERSION_RESPONSE: u8 = 0x09;
/// Multi Trigger setting write: `14 <value> 00`.
pub const CMD_MULTI_TRIGGER: u8 = 0x14;
/// Clock Source setting write: `1B <value>`.
pub const CMD_CLOCK_SOURCE: u8 = 0x1B;
/// Settings read request: `75`.
pub const CMD_SETTINGS_READ: u8 = 0x75;
/// Settings response: `76 <50 data bytes>`.
pub const CMD_SETTINGS_RESPONSE: u8 = 0x76;
/// Pattern read request: `77 <bank> <block>`.
pub const CMD_PATTERN_READ: u8 = 0x77;
/// Pattern data, both directions: `78 <bank> <block> 34 <63-byte body>`.
pub const CMD_PATTERN_DATA: u8 = 0x78;
/// Pattern Data format byte.
pub const PATTERN_FORMAT: u8 = 0x34;
/// The only bank this integration addresses.
const BANK_ZERO: u8 = 0;

/// Firmware version parsed from the `09` response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareVersion {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
}

impl FirmwareVersion {
    /// Dotted text, for example `1.1.2`.
    pub fn as_text(&self) -> String {
        format!("{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parsed write acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteAck {
    pub command: u8,
    pub status: u8,
}

impl WriteAck {
    pub const fn is_ok(&self) -> bool {
        self.status == 0
    }
}

/// Parsed Pattern Data message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternDataMessage {
    pub bank: u8,
    pub block: u8,
    pub body: [u8; BODY_LEN],
}

/// Clock Source values accepted by setting `1B`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockSourceValue {
    Internal = 0,
    Din = 1,
    Usb = 2,
    Trig = 3,
    Automatic = 4,
}

impl ClockSourceValue {
    pub fn from_byte(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Internal),
            1 => Some(Self::Din),
            2 => Some(Self::Usb),
            3 => Some(Self::Trig),
            4 => Some(Self::Automatic),
            _ => None,
        }
    }

    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Internal => "int",
            Self::Din => "din",
            Self::Usb => "usb",
            Self::Trig => "trig",
            Self::Automatic => "auto",
        }
    }
}

pub fn version_request() -> Vec<u8> {
    build_frame(&[CMD_VERSION_REQUEST, 0x00])
}

pub fn settings_read_request() -> Vec<u8> {
    build_frame(&[CMD_SETTINGS_READ])
}

pub fn pattern_read_request(block: u8) -> Result<Vec<u8>, DonnerError> {
    validate_block(block)?;
    Ok(build_frame(&[CMD_PATTERN_READ, BANK_ZERO, block]))
}

pub fn pattern_data_frame(block: u8, body: &[u8; BODY_LEN]) -> Result<Vec<u8>, DonnerError> {
    validate_block(block)?;
    if let Some(value) = body.iter().find(|b| **b > 0x7F) {
        return Err(DonnerError::ValueOutOfRange {
            field: "pattern body byte",
            value: u16::from(*value),
            max: 0x7F,
        });
    }
    let mut payload = Vec::with_capacity(4 + BODY_LEN);
    payload.extend_from_slice(&[CMD_PATTERN_DATA, BANK_ZERO, block, PATTERN_FORMAT]);
    payload.extend_from_slice(body);
    Ok(build_frame(&payload))
}

pub fn clock_source_write(value: ClockSourceValue) -> Vec<u8> {
    build_frame(&[CMD_CLOCK_SOURCE, value as u8])
}

/// Multi Trigger values accepted by setting `14`.
///
/// `OffSlide`: a Note On that overlaps a sounding note glides to the new
/// pitch without retriggering the envelope. `On`: every Note On retriggers
/// and jumps. `OffLegato`: an overlapping Note On jumps without retrigger.
/// Measured on firmware 1.1.2 with overlaps of 5, 30 and 120 ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiTriggerValue {
    OffSlide = 0,
    On = 1,
    OffLegato = 2,
}

impl MultiTriggerValue {
    pub fn from_byte(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::OffSlide),
            1 => Some(Self::On),
            2 => Some(Self::OffLegato),
            _ => None,
        }
    }
}

pub fn multi_trigger_write(value: MultiTriggerValue) -> Vec<u8> {
    build_frame(&[CMD_MULTI_TRIGGER, value as u8, 0x00])
}

/// Parse a `09` firmware response. Any other frame is an error.
pub fn parse_version_response(frame: &[u8]) -> Result<FirmwareVersion, DonnerError> {
    let payload = parse_frame(frame)?;
    expect_command("firmware version", CMD_VERSION_RESPONSE, payload[0])?;
    if payload.len() < 5 {
        return Err(DonnerError::VersionTooShort {
            actual: payload.len().saturating_sub(2),
        });
    }
    Ok(FirmwareVersion {
        major: payload[2],
        minor: payload[3],
        patch: payload[4],
    })
}

/// Parse a `01` write response. Any other frame is an error.
pub fn parse_write_ack(frame: &[u8]) -> Result<WriteAck, DonnerError> {
    let payload = parse_frame(frame)?;
    expect_command("write acknowledgement", CMD_WRITE_RESPONSE, payload[0])?;
    if payload.len() != 4 {
        return Err(DonnerError::WrongPayloadLength {
            operation: "write acknowledgement",
            expected: 4,
            actual: payload.len(),
        });
    }
    Ok(WriteAck {
        command: payload[2],
        status: payload[3],
    })
}

/// Parse a `78` Pattern Data frame. Validates bank, block, format byte, and
/// exact body length. The body checksum is validated separately by the
/// codec so a raw backup can still archive a body the codec rejects.
pub fn parse_pattern_data(frame: &[u8]) -> Result<PatternDataMessage, DonnerError> {
    let payload = parse_frame(frame)?;
    expect_command("pattern data", CMD_PATTERN_DATA, payload[0])?;
    let expected = 4 + BODY_LEN;
    if payload.len() != expected {
        return Err(DonnerError::WrongPayloadLength {
            operation: "pattern data",
            expected,
            actual: payload.len(),
        });
    }
    let bank = payload[1];
    let block = payload[2];
    if bank != BANK_ZERO {
        return Err(DonnerError::ValueOutOfRange {
            field: "bank",
            value: u16::from(bank),
            max: 0,
        });
    }
    validate_block(block)?;
    if payload[3] != PATTERN_FORMAT {
        return Err(DonnerError::WrongPatternFormat { actual: payload[3] });
    }
    let mut body = [0_u8; BODY_LEN];
    body.copy_from_slice(&payload[4..]);
    Ok(PatternDataMessage { bank, block, body })
}

fn validate_block(block: u8) -> Result<(), DonnerError> {
    if u16::from(block) >= B1_BLOCK_COUNT {
        return Err(DonnerError::ValueOutOfRange {
            field: "block",
            value: u16::from(block),
            max: B1_BLOCK_COUNT - 1,
        });
    }
    Ok(())
}

fn expect_command(operation: &'static str, expected: u8, actual: u8) -> Result<(), DonnerError> {
    if actual == expected {
        Ok(())
    } else {
        Err(DonnerError::WrongCommand {
            operation,
            expected,
            actual,
        })
    }
}
