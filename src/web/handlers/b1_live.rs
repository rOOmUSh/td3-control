//! Donner B1 LIVE preparation: verified scratch upload and clock source.
//!
//! LIVE playback on a B1 means the device sequencer plays its scratch
//! block under the application's MIDI clock. Before the clock thread takes
//! the output, this module writes the pattern image to the scratch block,
//! proves it by acknowledgement and readback, and switches the device to
//! USB clock when it is on any other source. Host-note (NO-LIVE) playback
//! needs Multi Trigger `Off Slide` so overlapping notes glide. The values
//! read at connect time are kept on the session so disconnect can restore
//! them.

use std::time::Duration;

use crate::donner_pattern::{pattern_to_image, B1Image, PatternBody};
use crate::donner_protocol::{self, ClockSourceValue, MultiTriggerValue, WriteOutcome};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;
use crate::midi_session::DeviceClockSource;
use crate::pattern::Pattern;
use crate::web::state::MidiSession;

/// Result of a successful LIVE preparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct B1LivePrepared {
    pub block: u8,
    pub outcome: WriteOutcome,
    /// True when the clock source was changed to USB by this call.
    pub clock_source_switched: bool,
}

/// Prepare the B1 for LIVE playback of `pattern` from `block`.
///
/// Sequence: read the block to keep its tempo byte, encode, verified
/// write, then ensure Clock Source is USB. Any failure leaves the transport
/// untouched; the caller must not start the clock.
///
/// `pattern.triplet` is rejected here: the B1 image has no triplet flag and
/// the triplet clock mapping is applied by the caller through the clock
/// profile, so this function only accepts what the memory image represents.
pub(crate) fn prepare_b1_live(
    session: &mut MidiSession,
    block: u8,
    pattern: &Pattern,
    timeout: Duration,
) -> Result<B1LivePrepared, Td3Error> {
    let image = {
        let out_conn = session
            .out_conn
            .as_mut()
            .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
        let tempo = stored_tempo(out_conn, &session.rx, block, timeout)?;
        pattern_to_image(pattern, tempo)?
    };
    let body = image.to_body();

    let out_conn = session
        .out_conn
        .as_mut()
        .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
    let outcome =
        donner_protocol::write_pattern_verified(out_conn, &session.rx, block, &body, timeout)?;

    let clock_source_switched = ensure_usb_clock(session, timeout)?;
    Ok(B1LivePrepared {
        block,
        outcome,
        clock_source_switched,
    })
}

/// Switch the B1 to USB clock unless it already is. Records the value the
/// device had at connect time so `restore_clock_source` can put it back.
pub(crate) fn ensure_usb_clock(
    session: &mut MidiSession,
    timeout: Duration,
) -> Result<bool, Td3Error> {
    if session.clock_source == DeviceClockSource::B1(ClockSourceValue::Usb as u8) {
        return Ok(false);
    }
    let out_conn = session
        .out_conn
        .as_mut()
        .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
    let settings =
        donner_protocol::set_clock_source(out_conn, &session.rx, ClockSourceValue::Usb, timeout)?;
    session.clock_source = DeviceClockSource::B1(settings.clock_source_byte());
    Ok(true)
}

/// Put the B1 into Multi Trigger `Off Slide` unless it already is, so a
/// Note On that overlaps a sounding note glides instead of retriggering.
/// Verified by acknowledgement and settings readback. Returns `Ok(false)`
/// when nothing was sent.
pub(crate) fn ensure_slide_multi_trigger(
    session: &mut MidiSession,
    timeout: Duration,
) -> Result<bool, Td3Error> {
    let Some(b1) = session.b1.as_ref() else {
        return Ok(false);
    };
    if b1.multi_trigger == MultiTriggerValue::OffSlide as u8 {
        return Ok(false);
    }
    let out_conn = session
        .out_conn
        .as_mut()
        .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
    let settings = donner_protocol::set_multi_trigger(
        out_conn,
        &session.rx,
        MultiTriggerValue::OffSlide,
        timeout,
    )?;
    if let Some(b1) = session.b1.as_mut() {
        b1.multi_trigger = settings.multi_trigger_byte();
    }
    Ok(true)
}

/// Restore the Multi Trigger value recorded at connect time when the
/// session changed it. Returns `Ok(false)` when nothing had to be restored.
pub(crate) fn restore_multi_trigger(
    session: &mut MidiSession,
    timeout: Duration,
) -> Result<bool, Td3Error> {
    let Some(b1) = session.b1.as_ref() else {
        return Ok(false);
    };
    let original = b1.initial_settings.multi_trigger_byte();
    if b1.multi_trigger == original {
        return Ok(false);
    }
    let Some(value) = MultiTriggerValue::from_byte(original) else {
        return Err(Td3Error::SysexResponse(format!(
            "cannot restore unmapped B1 multi trigger byte 0x{original:02x}"
        )));
    };
    let out_conn = session
        .out_conn
        .as_mut()
        .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
    let settings = donner_protocol::set_multi_trigger(out_conn, &session.rx, value, timeout)?;
    if let Some(b1) = session.b1.as_mut() {
        b1.multi_trigger = settings.multi_trigger_byte();
    }
    Ok(true)
}

/// Restore the clock source recorded at connect time when the session
/// changed it. Returns `Ok(false)` when nothing had to be restored.
pub(crate) fn restore_clock_source(
    session: &mut MidiSession,
    timeout: Duration,
) -> Result<bool, Td3Error> {
    let Some(b1) = session.b1.as_ref() else {
        return Ok(false);
    };
    let original = b1.initial_settings.clock_source_byte();
    if session.clock_source == DeviceClockSource::B1(original) {
        return Ok(false);
    }
    let Some(value) = ClockSourceValue::from_byte(original) else {
        return Err(Td3Error::SysexResponse(format!(
            "cannot restore unmapped B1 clock source byte 0x{original:02x}"
        )));
    };
    let out_conn = session
        .out_conn
        .as_mut()
        .ok_or_else(|| Td3Error::Midi("transport is running - stop it first".to_string()))?;
    let settings = donner_protocol::set_clock_source(out_conn, &session.rx, value, timeout)?;
    session.clock_source = DeviceClockSource::B1(settings.clock_source_byte());
    Ok(true)
}

fn stored_tempo<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    timeout: Duration,
) -> Result<u8, Td3Error> {
    const DEFAULT_TEMPO_BYTE: u8 = 120;
    let raw = donner_protocol::read_pattern_body(sender, rx, block, timeout)?;
    Ok(PatternBody::parse(&raw)
        .and_then(|body| B1Image::from_body(&body))
        .map(|image| image.tempo)
        .unwrap_or(DEFAULT_TEMPO_BYTE)
        & 0x7F)
}
