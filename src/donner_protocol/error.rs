use thiserror::Error;

/// Structured Donner B1 protocol and codec failures.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
pub enum DonnerError {
    #[error("Donner B1 frame too short: {actual} bytes (minimum {minimum})")]
    FrameTooShort { actual: usize, minimum: usize },

    #[error(
        "Donner B1 frame is not a SysEx message (first byte 0x{first:02x}, last byte 0x{last:02x})"
    )]
    NotSysex { first: u8, last: u8 },

    #[error("Donner B1 frame has a foreign manufacturer or model header")]
    WrongHeader,

    #[error("Donner B1 frame contains a non-data byte 0x{value:02x} at offset {offset}")]
    NonDataByte { offset: usize, value: u8 },

    #[error("Donner B1 {operation} response has wrong command 0x{actual:02x} (expected 0x{expected:02x})")]
    WrongCommand {
        operation: &'static str,
        expected: u8,
        actual: u8,
    },

    #[error("Donner B1 {operation} response has {actual} payload bytes (expected {expected})")]
    WrongPayloadLength {
        operation: &'static str,
        expected: usize,
        actual: usize,
    },

    #[error("Donner B1 Pattern Data has format byte 0x{actual:02x} (expected 0x34)")]
    WrongPatternFormat { actual: u8 },

    #[error("Donner B1 pattern body must be 63 bytes, got {actual}")]
    InvalidBodyLength { actual: usize },

    #[error("Donner B1 pattern body header byte must be 0, got 0x{value:02x}")]
    InvalidBodyHeader { value: u8 },

    #[error(
        "Donner B1 pattern body checksum mismatch: expected 0x{expected:02x}, got 0x{actual:02x}"
    )]
    InvalidChecksum { expected: u8, actual: u8 },

    #[error("Donner B1 unpacked payload must be 52 bytes, got {actual}")]
    InvalidRawPayloadLength { actual: usize },

    #[error("Donner B1 {field} value {value} exceeds maximum {max}")]
    ValueOutOfRange {
        field: &'static str,
        value: u16,
        max: u16,
    },

    #[error("Donner B1 write rejected: command 0x{command:02x} returned status 0x{status:02x}")]
    WriteRejected { command: u8, status: u8 },

    #[error("Donner B1 readback of block {block} did not match the written body ({differing_bytes} byte(s) differ, first at offset {first_offset})")]
    ReadbackMismatch {
        block: u8,
        differing_bytes: usize,
        first_offset: usize,
    },

    #[error("Donner B1 pattern step {step}: {reason}")]
    UnsupportedStep { step: usize, reason: String },

    #[error("Donner B1 active steps {value} out of range 1..=16")]
    InvalidActiveSteps { value: u8 },

    #[error("Donner B1 firmware response too short: {actual} version bytes")]
    VersionTooShort { actual: usize },
}
