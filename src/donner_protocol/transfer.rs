use std::time::Duration;

use super::error::DonnerError;
use super::exchange::exchange_b1;
use super::frame::parse_frame;
use super::messages::{
    clock_source_write, multi_trigger_write, parse_pattern_data, parse_write_ack,
    pattern_data_frame, pattern_read_request, settings_read_request, ClockSourceValue,
    MultiTriggerValue, CMD_CLOCK_SOURCE, CMD_MULTI_TRIGGER, CMD_PATTERN_DATA,
    CMD_SETTINGS_RESPONSE, CMD_WRITE_RESPONSE,
};
use super::session::frame_command;
use super::settings::{parse_settings_response, SettingsSnapshot, SETTINGS_DATA_LEN};
use crate::donner_pattern::{PatternBody, BODY_LEN};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;

/// Pause between a write acknowledgement and the readback request. The
/// device answered a readback sent immediately after the acknowledgement
/// with silence in live tests; 100 ms is the measured working delay.
const READBACK_SETTLE: Duration = Duration::from_millis(100);

/// Stages reached by a verified pattern write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// Acknowledged with status 0 and the readback body equals the sent body.
    Verified,
}

/// Read one pattern body from bank 0. Only a Pattern Data reply carrying the
/// requested block is accepted; replies for other blocks are ignored.
/// The returned body is validated for length only, so a slot holding data
/// the codec rejects can still be archived byte for byte.
pub fn read_pattern_body<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    timeout: Duration,
) -> Result<[u8; BODY_LEN], Td3Error> {
    let request = pattern_read_request(block)?;
    let operation = format!("B1 read block {}", block);
    let frame = exchange_b1(sender, rx, &operation, &request, timeout, |frame| {
        parse_pattern_data(frame).is_ok_and(|message| message.block == block)
    })?;
    let message = parse_pattern_data(&frame)?;
    Ok(message.body)
}

/// Write a pattern body to bank 0 and prove it landed.
///
/// Sequence: send Pattern Data, wait for the `01 00 78 <status>`
/// acknowledgement, require status 0, pause `READBACK_SETTLE`, read the same
/// block back, compare all 63 body bytes. Any deviation is an error and the
/// device state after a failed step is reported as unknown by the caller.
pub fn write_pattern_verified<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    block: u8,
    body: &PatternBody,
    timeout: Duration,
) -> Result<WriteOutcome, Td3Error> {
    let frame = pattern_data_frame(block, body.as_bytes())?;
    let operation = format!("B1 write block {}", block);
    let ack_frame = exchange_b1(sender, rx, &operation, &frame, timeout, |frame| {
        parse_write_ack(frame).is_ok_and(|ack| ack.command == CMD_PATTERN_DATA)
    })?;
    let ack = parse_write_ack(&ack_frame)?;
    if !ack.is_ok() {
        return Err(DonnerError::WriteRejected {
            command: ack.command,
            status: ack.status,
        }
        .into());
    }

    std::thread::sleep(READBACK_SETTLE);
    let readback = read_pattern_body(sender, rx, block, timeout)?;
    let sent = body.as_bytes();
    let differing: Vec<usize> = sent
        .iter()
        .zip(readback.iter())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(offset, _)| offset)
        .collect();
    if let Some(first_offset) = differing.first().copied() {
        return Err(DonnerError::ReadbackMismatch {
            block,
            differing_bytes: differing.len(),
            first_offset,
        }
        .into());
    }
    Ok(WriteOutcome::Verified)
}

/// Read the opaque settings block.
pub fn read_settings<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    timeout: Duration,
) -> Result<SettingsSnapshot, Td3Error> {
    let frame = exchange_b1(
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
    Ok(parse_settings_response(&frame)?)
}

/// Set Multi Trigger and require the matching acknowledgement, then
/// confirm the new value by reading the settings block back.
pub fn set_multi_trigger<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    value: MultiTriggerValue,
    timeout: Duration,
) -> Result<SettingsSnapshot, Td3Error> {
    let ack_frame = exchange_b1(
        sender,
        rx,
        "B1 set multi trigger",
        &multi_trigger_write(value),
        timeout,
        |frame| {
            parse_write_ack(frame).is_ok_and(|ack| ack.command == CMD_MULTI_TRIGGER)
                && frame_command(frame) == Some(CMD_WRITE_RESPONSE)
        },
    )?;
    let ack = parse_write_ack(&ack_frame)?;
    if !ack.is_ok() {
        return Err(DonnerError::WriteRejected {
            command: ack.command,
            status: ack.status,
        }
        .into());
    }
    let settings = read_settings(sender, rx, timeout)?;
    if settings.multi_trigger_byte() != value as u8 {
        return Err(Td3Error::SysexResponse(format!(
            "B1 multi trigger readback is {} after setting {}",
            settings.multi_trigger_byte(),
            value as u8
        )));
    }
    Ok(settings)
}

/// Set the Clock Source and require the matching acknowledgement, then
/// confirm the new value by reading the settings block back.
pub fn set_clock_source<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    value: ClockSourceValue,
    timeout: Duration,
) -> Result<SettingsSnapshot, Td3Error> {
    let ack_frame = exchange_b1(
        sender,
        rx,
        "B1 set clock source",
        &clock_source_write(value),
        timeout,
        |frame| {
            parse_write_ack(frame).is_ok_and(|ack| ack.command == CMD_CLOCK_SOURCE)
                && frame_command(frame) == Some(CMD_WRITE_RESPONSE)
        },
    )?;
    let ack = parse_write_ack(&ack_frame)?;
    if !ack.is_ok() {
        return Err(DonnerError::WriteRejected {
            command: ack.command,
            status: ack.status,
        }
        .into());
    }
    let settings = read_settings(sender, rx, timeout)?;
    if settings.clock_source_byte() != value as u8 {
        return Err(Td3Error::SysexResponse(format!(
            "B1 clock source readback is {} after setting {}",
            settings.clock_source_byte(),
            value as u8
        )));
    }
    Ok(settings)
}
