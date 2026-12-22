use super::error::DonnerError;

/// Fixed prefix of every Donner B1 SysEx frame: start, extended
/// manufacturer id `00 60 50`, model id `00 00 05`, protocol family `00`.
pub const B1_PREFIX: [u8; 8] = [0xF0, 0x00, 0x60, 0x50, 0x00, 0x00, 0x05, 0x00];
/// Length of `B1_PREFIX`.
pub const B1_SYSEX_PREFIX_LEN: usize = B1_PREFIX.len();
const SYSEX_END: u8 = 0xF7;

/// Build a full frame from the command byte and its data bytes.
///
/// Every byte of `payload` must be a 7-bit data byte. The builders in this
/// module only pass validated values.
pub fn build_frame(payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(B1_SYSEX_PREFIX_LEN + payload.len() + 1);
    frame.extend_from_slice(&B1_PREFIX);
    frame.extend_from_slice(payload);
    frame.push(SYSEX_END);
    frame
}

/// Validate a received frame and return the bytes between the prefix and
/// the terminator (command byte first).
///
/// Rejects anything that is not a complete B1 SysEx frame: wrong start or
/// end byte, foreign manufacturer or model id, unknown protocol family,
/// empty payload, or a payload byte with bit 7 set.
pub fn parse_frame(frame: &[u8]) -> Result<&[u8], DonnerError> {
    let minimum = B1_SYSEX_PREFIX_LEN + 2;
    if frame.len() < minimum {
        return Err(DonnerError::FrameTooShort {
            actual: frame.len(),
            minimum,
        });
    }
    let first = frame[0];
    let last = frame[frame.len() - 1];
    if first != 0xF0 || last != SYSEX_END {
        return Err(DonnerError::NotSysex { first, last });
    }
    if frame[..B1_SYSEX_PREFIX_LEN] != B1_PREFIX {
        return Err(DonnerError::WrongHeader);
    }
    let payload = &frame[B1_SYSEX_PREFIX_LEN..frame.len() - 1];
    if let Some((offset, value)) = payload.iter().enumerate().find(|(_, b)| **b > 0x7F) {
        return Err(DonnerError::NonDataByte {
            offset: B1_SYSEX_PREFIX_LEN + offset,
            value: *value,
        });
    }
    Ok(payload)
}

/// True when `frame` is a complete Donner B1 SysEx frame.
pub fn is_b1_frame(frame: &[u8]) -> bool {
    parse_frame(frame).is_ok()
}
