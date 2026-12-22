use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::Duration;

use super::donner_fixtures::*;
use crate::donner_pattern::PatternBody;
use crate::donner_protocol::{
    probe_b1, read_pattern_body, read_settings, set_clock_source, write_pattern_verified,
    ClockSourceValue, DonnerError, WriteOutcome,
};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;

const TIMEOUT: Duration = Duration::from_millis(200);

/// Sender that records every frame and replays scripted replies. Each
/// `send_bytes` pushes the next batch of replies onto the receive channel.
struct ScriptedB1 {
    tx: mpsc::Sender<Vec<u8>>,
    sent: Vec<Vec<u8>>,
    batches: VecDeque<Vec<Vec<u8>>>,
}

impl ScriptedB1 {
    fn new(batches: Vec<Vec<Vec<u8>>>) -> (Self, mpsc::Receiver<Vec<u8>>) {
        let (tx, rx) = mpsc::channel();
        (
            Self {
                tx,
                sent: Vec::new(),
                batches: batches.into(),
            },
            rx,
        )
    }
}

impl SysexSender for ScriptedB1 {
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), Td3Error> {
        self.sent.push(bytes.to_vec());
        if let Some(batch) = self.batches.pop_front() {
            for reply in batch {
                self.tx
                    .send(reply)
                    .map_err(|e| Td3Error::Midi(format!("test channel: {e}")))?;
            }
        }
        Ok(())
    }
}

#[test]
fn probe_sends_version_then_settings_and_reads_both() {
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![VERSION_RESPONSE_1_1_2.to_vec()],
        vec![SETTINGS_RESPONSE.to_vec()],
    ]);
    let info = probe_b1(&mut sender, &rx, TIMEOUT).unwrap();
    assert_eq!(info.firmware.as_text(), "1.1.2");
    assert_eq!(info.settings.clock_source_byte(), 4);
    assert_eq!(sender.sent.len(), 2);
    assert_eq!(sender.sent[0], b1_frame(&[0x08, 0x00]));
    assert_eq!(sender.sent[1], b1_frame(&[0x75]));
}

#[test]
fn probe_ignores_unrelated_traffic_before_the_reply() {
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![
            vec![0x90, 0x30, 0x64],
            vec![0xF8],
            vec![
                0xF0, 0x00, 0x20, 0x32, 0x00, 0x01, 0x0A, 0x09, 0x00, 0x01, 0x03, 0x07, 0xF7,
            ],
            PATTERN_WRITE_ACK_OK.to_vec(),
            VERSION_RESPONSE_1_1_2.to_vec(),
        ],
        vec![PATTERN_00_FRAME.to_vec(), SETTINGS_RESPONSE.to_vec()],
    ]);
    let info = probe_b1(&mut sender, &rx, TIMEOUT).unwrap();
    assert_eq!(info.firmware.as_text(), "1.1.2");
}

#[test]
fn probe_times_out_when_a_td3_answers() {
    let (mut sender, rx) = ScriptedB1::new(vec![vec![vec![
        0xF0, 0x00, 0x20, 0x32, 0x00, 0x01, 0x0A, 0x07, b'T', b'D', b'-', b'3', 0x00, 0xF7,
    ]]]);
    let err = probe_b1(&mut sender, &rx, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
    assert_eq!(sender.sent.len(), 1);
}

#[test]
fn probe_rejects_short_settings_reply_without_consuming_it() {
    let short = b1_frame(&[0x76, 0x00, 0x01]);
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![VERSION_RESPONSE_1_1_2.to_vec()],
        vec![short, SETTINGS_RESPONSE.to_vec()],
    ]);
    let info = probe_b1(&mut sender, &rx, TIMEOUT).unwrap();
    assert_eq!(info.settings.data().len(), 50);
}

#[test]
fn read_pattern_only_accepts_the_requested_block() {
    let body = pattern_00_body();
    let other = pattern_data_frame_for(3, &body);
    let wanted = pattern_data_frame_for(5, &body);
    let (mut sender, rx) = ScriptedB1::new(vec![vec![other, wanted]]);
    let read = read_pattern_body(&mut sender, &rx, 5, TIMEOUT).unwrap();
    assert_eq!(read, body);
    assert_eq!(sender.sent[0], b1_frame(&[0x77, 0x00, 0x05]));
}

#[test]
fn read_pattern_rejects_block_128_before_sending() {
    let (mut sender, rx) = ScriptedB1::new(vec![]);
    let err = read_pattern_body(&mut sender, &rx, 128, TIMEOUT).unwrap_err();
    assert!(matches!(
        err,
        Td3Error::Donner(DonnerError::ValueOutOfRange { .. })
    ));
    assert!(sender.sent.is_empty());
}

#[test]
fn verified_write_requires_ack_and_matching_readback() {
    let body = pattern_00_parsed();
    let readback = pattern_data_frame_for(9, body.as_bytes());
    let (mut sender, rx) =
        ScriptedB1::new(vec![vec![PATTERN_WRITE_ACK_OK.to_vec()], vec![readback]]);
    let outcome = write_pattern_verified(&mut sender, &rx, 9, &body, TIMEOUT).unwrap();
    assert_eq!(outcome, WriteOutcome::Verified);
    assert_eq!(sender.sent.len(), 2);
    assert_eq!(sender.sent[0], pattern_data_frame_for(9, body.as_bytes()));
    assert_eq!(sender.sent[1], b1_frame(&[0x77, 0x00, 0x09]));
}

#[test]
fn verified_write_fails_on_error_ack_without_readback() {
    let body = pattern_00_parsed();
    let (mut sender, rx) = ScriptedB1::new(vec![vec![PATTERN_WRITE_ACK_ERROR.to_vec()]]);
    let err = write_pattern_verified(&mut sender, &rx, 0, &body, TIMEOUT).unwrap_err();
    assert!(matches!(
        err,
        Td3Error::Donner(DonnerError::WriteRejected {
            command: 0x78,
            status: 0x07
        })
    ));
    assert_eq!(sender.sent.len(), 1);
}

#[test]
fn verified_write_times_out_when_ack_is_missing() {
    let body = pattern_00_parsed();
    let (mut sender, rx) = ScriptedB1::new(vec![vec![]]);
    let err = write_pattern_verified(&mut sender, &rx, 0, &body, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
    assert_eq!(sender.sent.len(), 1);
}

#[test]
fn verified_write_ignores_ack_for_another_command() {
    let body = pattern_00_parsed();
    let readback = pattern_data_frame_for(0, body.as_bytes());
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![CLOCK_SOURCE_ACK_OK.to_vec(), PATTERN_WRITE_ACK_OK.to_vec()],
        vec![readback],
    ]);
    assert_eq!(
        write_pattern_verified(&mut sender, &rx, 0, &body, TIMEOUT).unwrap(),
        WriteOutcome::Verified
    );
}

#[test]
fn verified_write_reports_readback_mismatch() {
    let body = pattern_00_parsed();
    let mut altered = pattern_00_body();
    altered[5] ^= 0x01;
    altered[6] ^= 0x01;
    let readback = pattern_data_frame_for(0, &altered);
    let (mut sender, rx) =
        ScriptedB1::new(vec![vec![PATTERN_WRITE_ACK_OK.to_vec()], vec![readback]]);
    let err = write_pattern_verified(&mut sender, &rx, 0, &body, TIMEOUT).unwrap_err();
    assert_eq!(
        err.to_string(),
        DonnerError::ReadbackMismatch {
            block: 0,
            differing_bytes: 2,
            first_offset: 5
        }
        .to_string()
    );
}

#[test]
fn verified_write_ignores_readback_from_another_block() {
    let body = pattern_00_parsed();
    let wrong = pattern_data_frame_for(1, body.as_bytes());
    let (mut sender, rx) = ScriptedB1::new(vec![vec![PATTERN_WRITE_ACK_OK.to_vec()], vec![wrong]]);
    let err = write_pattern_verified(&mut sender, &rx, 0, &body, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
}

#[test]
fn verified_write_rejects_invalid_body_before_sending() {
    let raw = [0_u8; 52];
    let body = PatternBody::from_raw(&raw);
    let (mut sender, rx) = ScriptedB1::new(vec![]);
    let err = write_pattern_verified(&mut sender, &rx, 200, &body, TIMEOUT).unwrap_err();
    assert!(matches!(
        err,
        Td3Error::Donner(DonnerError::ValueOutOfRange { .. })
    ));
    assert!(sender.sent.is_empty());
}

#[test]
fn set_clock_source_requires_ack_and_readback_confirmation() {
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![CLOCK_SOURCE_ACK_OK.to_vec()],
        vec![settings_response_with_clock(2)],
    ]);
    let settings = set_clock_source(&mut sender, &rx, ClockSourceValue::Usb, TIMEOUT).unwrap();
    assert_eq!(settings.clock_source_byte(), 2);
    assert_eq!(sender.sent[0], b1_frame(&[0x1B, 0x02]));
    assert_eq!(sender.sent[1], b1_frame(&[0x75]));
}

#[test]
fn set_clock_source_fails_when_readback_disagrees() {
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![CLOCK_SOURCE_ACK_OK.to_vec()],
        vec![settings_response_with_clock(4)],
    ]);
    let err = set_clock_source(&mut sender, &rx, ClockSourceValue::Usb, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::SysexResponse(_)));
}

#[test]
fn set_clock_source_ignores_pattern_ack() {
    let (mut sender, rx) = ScriptedB1::new(vec![vec![PATTERN_WRITE_ACK_OK.to_vec()], vec![]]);
    let err = set_clock_source(&mut sender, &rx, ClockSourceValue::Usb, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
}

#[test]
fn read_settings_returns_snapshot() {
    let (mut sender, rx) = ScriptedB1::new(vec![vec![SETTINGS_RESPONSE.to_vec()]]);
    let settings = read_settings(&mut sender, &rx, TIMEOUT).unwrap();
    assert_eq!(settings.data(), &SETTINGS_RESPONSE[9..59]);
}

fn settings_response_with_multi_trigger(value: u8) -> Vec<u8> {
    let mut frame = SETTINGS_RESPONSE.to_vec();
    frame[9 + 5] = value;
    frame
}

#[test]
fn set_multi_trigger_requires_ack_and_readback_confirmation() {
    use crate::donner_protocol::{set_multi_trigger, MultiTriggerValue};
    let ack = b1_frame(&[0x01, 0x00, 0x14, 0x00]);
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![ack],
        vec![settings_response_with_multi_trigger(0)],
    ]);
    let settings =
        set_multi_trigger(&mut sender, &rx, MultiTriggerValue::OffSlide, TIMEOUT).unwrap();
    assert_eq!(settings.multi_trigger_byte(), 0);
    assert_eq!(sender.sent[0], b1_frame(&[0x14, 0x00, 0x00]));
    assert_eq!(sender.sent[1], b1_frame(&[0x75]));
}

#[test]
fn set_multi_trigger_fails_when_readback_disagrees_or_ack_is_for_clock() {
    use crate::donner_protocol::{set_multi_trigger, MultiTriggerValue};
    let ack = b1_frame(&[0x01, 0x00, 0x14, 0x00]);
    let (mut sender, rx) = ScriptedB1::new(vec![
        vec![ack],
        vec![settings_response_with_multi_trigger(1)],
    ]);
    let err =
        set_multi_trigger(&mut sender, &rx, MultiTriggerValue::OffSlide, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::SysexResponse(_)));

    let (mut sender, rx) = ScriptedB1::new(vec![vec![CLOCK_SOURCE_ACK_OK.to_vec()], vec![]]);
    let err =
        set_multi_trigger(&mut sender, &rx, MultiTriggerValue::OffSlide, TIMEOUT).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
}
