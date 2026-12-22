use crate::donner_protocol::DonnerError;

/// Length of the Pattern Data body carried inside a `78` frame.
pub const BODY_LEN: usize = 63;
/// Length of the unpacked raw payload the body encodes.
pub const RAW_PAYLOAD_LEN: usize = 52;
/// Header, checksum low 7 bits, checksum high bit.
const BODY_HEADER_LEN: usize = 3;

/// Validated 63-byte Pattern Data body.
///
/// Layout: byte 0 header (always 0), byte 1 checksum bits 0..=6, byte 2
/// checksum bit 7, bytes 3..=62 the raw payload packed 7 bytes per 8.
/// Construction checks length, header, and checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternBody {
    bytes: [u8; BODY_LEN],
}

impl PatternBody {
    /// Validate and wrap 63 body bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DonnerError> {
        if bytes.len() != BODY_LEN {
            return Err(DonnerError::InvalidBodyLength {
                actual: bytes.len(),
            });
        }
        let mut body = [0_u8; BODY_LEN];
        body.copy_from_slice(bytes);
        let parsed = Self { bytes: body };
        parsed.validate()?;
        Ok(parsed)
    }

    /// Build a body from a raw payload: computes the checksum and packs.
    pub fn from_raw(raw: &[u8; RAW_PAYLOAD_LEN]) -> Self {
        let sum = checksum(raw);
        let mut bytes = [0_u8; BODY_LEN];
        bytes[0] = 0;
        bytes[1] = sum & 0x7F;
        bytes[2] = sum >> 7;
        bytes[BODY_HEADER_LEN..].copy_from_slice(&pack(raw));
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; BODY_LEN] {
        &self.bytes
    }

    /// Unpack the 52 raw payload bytes.
    pub fn raw_payload(&self) -> Result<[u8; RAW_PAYLOAD_LEN], DonnerError> {
        unpack(&self.bytes[BODY_HEADER_LEN..])
    }

    fn validate(&self) -> Result<(), DonnerError> {
        if self.bytes[0] != 0 {
            return Err(DonnerError::InvalidBodyHeader {
                value: self.bytes[0],
            });
        }
        if let Some(value) = self.bytes.iter().find(|b| **b > 0x7F) {
            return Err(DonnerError::ValueOutOfRange {
                field: "pattern body byte",
                value: u16::from(*value),
                max: 0x7F,
            });
        }
        let raw = self.raw_payload()?;
        let expected = checksum(&raw);
        let actual = self.bytes[1] | (self.bytes[2] << 7);
        if actual != expected {
            return Err(DonnerError::InvalidChecksum { expected, actual });
        }
        Ok(())
    }
}

/// Wrapping 8-bit sum of the raw payload.
pub fn checksum(raw: &[u8; RAW_PAYLOAD_LEN]) -> u8 {
    raw.iter().fold(0_u8, |sum, value| sum.wrapping_add(*value))
}

/// Pack 52 raw bytes into 60 data bytes: for every group of up to 7 raw
/// bytes emit one prefix byte holding their bit 7 values (bit i of the
/// prefix is bit 7 of raw byte i), then the 7 bytes masked to 7 bits.
fn pack(raw: &[u8; RAW_PAYLOAD_LEN]) -> [u8; BODY_LEN - BODY_HEADER_LEN] {
    let mut packed = [0_u8; BODY_LEN - BODY_HEADER_LEN];
    let mut cursor = 0;
    for chunk in raw.chunks(7) {
        let mut prefix = 0_u8;
        for (index, byte) in chunk.iter().enumerate() {
            prefix |= (byte >> 7) << index;
        }
        packed[cursor] = prefix;
        cursor += 1;
        for byte in chunk {
            packed[cursor] = byte & 0x7F;
            cursor += 1;
        }
    }
    packed
}

/// Reverse of `pack`. Rejects any length that does not unpack to exactly
/// 52 bytes.
fn unpack(packed: &[u8]) -> Result<[u8; RAW_PAYLOAD_LEN], DonnerError> {
    let mut raw = Vec::with_capacity(RAW_PAYLOAD_LEN);
    for chunk in packed.chunks(8) {
        let Some((&prefix, tail)) = chunk.split_first() else {
            continue;
        };
        for (index, byte) in tail.iter().enumerate() {
            raw.push(byte | (((prefix >> index) & 1) << 7));
        }
    }
    if raw.len() != RAW_PAYLOAD_LEN {
        return Err(DonnerError::InvalidRawPayloadLength { actual: raw.len() });
    }
    let mut result = [0_u8; RAW_PAYLOAD_LEN];
    result.copy_from_slice(&raw);
    Ok(result)
}
