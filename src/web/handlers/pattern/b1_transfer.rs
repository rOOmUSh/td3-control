use std::time::Duration;

use crate::donner_pattern::{image_to_pattern, pattern_to_image, B1Image, PatternBody};
use crate::donner_protocol::{self, DonnerError, WriteOutcome};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;
use crate::pattern::Pattern;

/// Read one Donner B1 block and open it as an editable pattern.
///
/// The body is validated (length, header, checksum), decoded to cells,
/// and converted with the supported subset rules. A block holding ratchet,
/// unknown flags, unverified gates, or pitches outside the editable range
/// is reported as `Td3Error::Donner(DonnerError::UnsupportedStep)` naming
/// the first offending step; nothing is normalised away.
pub(crate) fn load_b1_pattern<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    timeout: Duration,
) -> Result<Pattern, Td3Error> {
    let body = donner_protocol::read_pattern_body(sender, rx, block, timeout)?;
    let body = PatternBody::parse(&body)?;
    let image = B1Image::from_body(&body)?;
    image_to_pattern(&image).map_err(Into::into)
}

/// Write a pattern to one Donner B1 block and prove it landed.
///
/// The destination block is read first so its stored tempo byte is
/// preserved; every other metadata byte is set by the codec. The write is
/// verified by acknowledgement and addressed readback. `Ok` means the
/// device holds the bytes; it says nothing about which slot the device
/// has selected for playback.
pub(crate) fn save_b1_pattern<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    pattern: &Pattern,
    timeout: Duration,
) -> Result<WriteOutcome, Td3Error> {
    let tempo = destination_tempo(sender, rx, block, timeout)?;
    let image = pattern_to_image(pattern, tempo)?;
    let body = image.to_body();
    donner_protocol::write_pattern_verified(sender, rx, block, &body, timeout)
}

/// Tempo byte currently stored in `block`, or the codec default when the
/// stored body does not decode.
fn destination_tempo<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    timeout: Duration,
) -> Result<u8, Td3Error> {
    const DEFAULT_TEMPO_BYTE: u8 = 120;
    let raw = donner_protocol::read_pattern_body(sender, rx, block, timeout)?;
    let tempo = PatternBody::parse(&raw)
        .and_then(|body| B1Image::from_body(&body))
        .map(|image| image.tempo)
        .unwrap_or(DEFAULT_TEMPO_BYTE);
    Ok(tempo & 0x7F)
}

/// Map a codec rejection to a client-facing message.
pub(crate) fn describe_unsupported(err: &Td3Error) -> Option<String> {
    match err {
        Td3Error::Donner(DonnerError::UnsupportedStep { .. })
        | Td3Error::Donner(DonnerError::InvalidActiveSteps { .. }) => Some(err.to_string()),
        _ => None,
    }
}
