use super::body::{PatternBody, RAW_PAYLOAD_LEN};
use crate::donner_protocol::DonnerError;

/// Cells stored in every B1 pattern.
pub const STEP_COUNT: usize = 16;
const CELL_STRIDE: usize = 3;
const METADATA_OFFSET: usize = STEP_COUNT * CELL_STRIDE;

/// Slide into the next cell.
pub const FLAG_SLIDE: u8 = 0x01;
/// Ratchet enabled; the count lives in the high nibble of the value byte.
pub const FLAG_RATCHET: u8 = 0x02;
/// Accent.
pub const FLAG_ACCENT: u8 = 0x04;
/// Rest.
pub const FLAG_REST: u8 = 0x08;
/// Union of the flag bits with a verified meaning.
pub const FLAG_KNOWN: u8 = FLAG_SLIDE | FLAG_RATCHET | FLAG_ACCENT | FLAG_REST;

/// One raw B1 cell: three payload bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct B1Cell {
    /// MIDI note number, 0..=127.
    pub note: u8,
    /// Gate value, low nibble of byte 1, 0..=15.
    pub value: u8,
    /// Raw ratchet nibble, high nibble of byte 1, 0..=15.
    pub ratchet: u8,
    /// Flag byte, 0..=127.
    pub flags: u8,
}

impl B1Cell {
    pub fn new(note: u8, value: u8, ratchet: u8, flags: u8) -> Result<Self, DonnerError> {
        check("note", note, 0x7F)?;
        check("value", value, 0x0F)?;
        check("ratchet", ratchet, 0x0F)?;
        check("flags", flags, 0x7F)?;
        Ok(Self {
            note,
            value,
            ratchet,
            flags,
        })
    }

    pub const fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// Typed view of the 52-byte raw payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B1Image {
    pub cells: [B1Cell; STEP_COUNT],
    /// One-byte tempo as stored by the device.
    pub tempo: u8,
    /// Transpose byte as stored by the device.
    pub transpose: u8,
    /// Zero-based active length; `0x0F` means 16 active cells.
    pub seq_length: u8,
    /// Reserved byte, observed 0.
    pub reserved: u8,
}

impl B1Image {
    /// Decode from a validated body.
    pub fn from_body(body: &PatternBody) -> Result<Self, DonnerError> {
        let raw = body.raw_payload()?;
        Self::from_raw(&raw)
    }

    /// Decode from a raw payload.
    pub fn from_raw(raw: &[u8; RAW_PAYLOAD_LEN]) -> Result<Self, DonnerError> {
        let mut cells = [B1Cell::default(); STEP_COUNT];
        for (index, cell) in cells.iter_mut().enumerate() {
            let offset = index * CELL_STRIDE;
            *cell = B1Cell::new(
                raw[offset],
                raw[offset + 1] & 0x0F,
                raw[offset + 1] >> 4,
                raw[offset + 2],
            )?;
        }
        Ok(Self {
            cells,
            tempo: raw[METADATA_OFFSET],
            transpose: raw[METADATA_OFFSET + 1],
            seq_length: raw[METADATA_OFFSET + 2],
            reserved: raw[METADATA_OFFSET + 3],
        })
    }

    /// Encode to the raw payload.
    pub fn to_raw(&self) -> [u8; RAW_PAYLOAD_LEN] {
        let mut raw = [0_u8; RAW_PAYLOAD_LEN];
        for (index, cell) in self.cells.iter().enumerate() {
            let offset = index * CELL_STRIDE;
            raw[offset] = cell.note;
            raw[offset + 1] = (cell.ratchet << 4) | cell.value;
            raw[offset + 2] = cell.flags;
        }
        raw[METADATA_OFFSET] = self.tempo;
        raw[METADATA_OFFSET + 1] = self.transpose;
        raw[METADATA_OFFSET + 2] = self.seq_length;
        raw[METADATA_OFFSET + 3] = self.reserved;
        raw
    }

    /// Encode to a checksummed body.
    pub fn to_body(&self) -> PatternBody {
        PatternBody::from_raw(&self.to_raw())
    }

    /// Active cell count 1..=16 derived from `seq_length`.
    pub fn active_steps(&self) -> Result<u8, DonnerError> {
        if self.seq_length as usize >= STEP_COUNT {
            return Err(DonnerError::InvalidActiveSteps {
                value: self.seq_length.saturating_add(1),
            });
        }
        Ok(self.seq_length + 1)
    }
}

fn check(field: &'static str, value: u8, max: u8) -> Result<(), DonnerError> {
    if value <= max {
        Ok(())
    } else {
        Err(DonnerError::ValueOutOfRange {
            field,
            value: u16::from(value),
            max: u16::from(max),
        })
    }
}
