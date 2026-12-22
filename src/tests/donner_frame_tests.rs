use super::donner_fixtures::*;
use crate::donner_protocol::{
    build_frame, clock_source_write, parse_frame, parse_pattern_data, parse_settings_response,
    parse_version_response, parse_write_ack, pattern_data_frame, pattern_read_request,
    settings_read_request, version_request, ClockSourceValue, DonnerError, B1_PREFIX,
};

#[test]
fn builders_match_documented_bytes() {
    assert_eq!(version_request(), b1_frame(&[0x08, 0x00]));
    assert_eq!(settings_read_request(), b1_frame(&[0x75]));
    assert_eq!(
        pattern_read_request(0x7F).unwrap(),
        b1_frame(&[0x77, 0x00, 0x7F])
    );
    assert_eq!(
        clock_source_write(ClockSourceValue::Usb),
        b1_frame(&[0x1B, 0x02])
    );
}

#[test]
fn pattern_data_frame_reproduces_fixture() {
    let frame = pattern_data_frame(0, &pattern_00_body()).unwrap();
    assert_eq!(frame.len(), 76);
    assert_eq!(frame.as_slice(), PATTERN_00_FRAME);
}

#[test]
fn pattern_request_and_data_reject_block_128() {
    assert!(matches!(
        pattern_read_request(128),
        Err(DonnerError::ValueOutOfRange { field: "block", .. })
    ));
    assert!(matches!(
        pattern_data_frame(128, &pattern_00_body()),
        Err(DonnerError::ValueOutOfRange { field: "block", .. })
    ));
}

#[test]
fn block_125_is_a_valid_address_not_a_forbidden_opcode() {
    let frame = pattern_read_request(0x7D).unwrap();
    assert_eq!(frame[10], 0x7D);
}

#[test]
fn parse_frame_returns_payload() {
    let payload = parse_frame(VERSION_RESPONSE_1_1_2).unwrap();
    assert_eq!(payload, &[0x09, 0x00, 0x01, 0x01, 0x02]);
}

#[test]
fn parse_frame_rejects_foreign_and_malformed_frames() {
    let td3 = [
        0xF0, 0x00, 0x20, 0x32, 0x00, 0x01, 0x0A, 0x07, b'T', b'D', b'-', b'3', 0x00, 0xF7,
    ];
    assert_eq!(parse_frame(&td3), Err(DonnerError::WrongHeader));

    let short = &B1_PREFIX[..];
    assert!(matches!(
        parse_frame(short),
        Err(DonnerError::FrameTooShort { .. })
    ));

    let mut no_end = VERSION_RESPONSE_1_1_2.to_vec();
    no_end.pop();
    no_end.push(0x00);
    assert!(matches!(
        parse_frame(&no_end),
        Err(DonnerError::NotSysex { .. })
    ));

    let mut high_bit = VERSION_RESPONSE_1_1_2.to_vec();
    high_bit[10] = 0x81;
    assert_eq!(
        parse_frame(&high_bit),
        Err(DonnerError::NonDataByte {
            offset: 10,
            value: 0x81
        })
    );

    let empty_payload = b1_frame(&[]);
    assert!(parse_frame(&empty_payload).is_err());

    let note_on = [0x90, 0x30, 0x64];
    assert!(parse_frame(&note_on).is_err());
}

#[test]
fn version_response_parses_1_1_2() {
    let version = parse_version_response(VERSION_RESPONSE_1_1_2).unwrap();
    assert_eq!(version.as_text(), "1.1.2");
}

#[test]
fn version_response_rejects_other_commands_and_short_payloads() {
    assert!(matches!(
        parse_version_response(SETTINGS_RESPONSE),
        Err(DonnerError::WrongCommand {
            expected: 0x09,
            actual: 0x76,
            ..
        })
    ));
    assert!(matches!(
        parse_version_response(&b1_frame(&[0x09, 0x00, 0x01])),
        Err(DonnerError::VersionTooShort { .. })
    ));
}

#[test]
fn write_ack_parses_ok_and_error_statuses() {
    let ok = parse_write_ack(PATTERN_WRITE_ACK_OK).unwrap();
    assert_eq!(ok.command, 0x78);
    assert!(ok.is_ok());
    let err = parse_write_ack(PATTERN_WRITE_ACK_ERROR).unwrap();
    assert_eq!(err.status, 0x07);
    assert!(!err.is_ok());
    let clock = parse_write_ack(CLOCK_SOURCE_ACK_OK).unwrap();
    assert_eq!(clock.command, 0x1B);
}

#[test]
fn write_ack_rejects_wrong_shape() {
    assert!(matches!(
        parse_write_ack(&b1_frame(&[0x01, 0x00, 0x78])),
        Err(DonnerError::WrongPayloadLength { expected: 4, .. })
    ));
    assert!(matches!(
        parse_write_ack(PATTERN_00_FRAME),
        Err(DonnerError::WrongCommand { expected: 0x01, .. })
    ));
}

#[test]
fn pattern_data_parses_fixture() {
    let message = parse_pattern_data(PATTERN_00_FRAME).unwrap();
    assert_eq!(message.bank, 0);
    assert_eq!(message.block, 0);
    assert_eq!(message.body, pattern_00_body());
}

#[test]
fn pattern_data_rejects_wrong_length_format_and_bank() {
    let mut truncated = PATTERN_00_FRAME.to_vec();
    truncated.remove(20);
    assert!(matches!(
        parse_pattern_data(&truncated),
        Err(DonnerError::WrongPayloadLength { .. })
    ));

    let mut oversized = PATTERN_00_FRAME.to_vec();
    oversized.insert(20, 0x00);
    assert!(matches!(
        parse_pattern_data(&oversized),
        Err(DonnerError::WrongPayloadLength { .. })
    ));

    let mut wrong_format = PATTERN_00_FRAME.to_vec();
    wrong_format[11] = 0x33;
    assert_eq!(
        parse_pattern_data(&wrong_format),
        Err(DonnerError::WrongPatternFormat { actual: 0x33 })
    );

    let mut wrong_bank = PATTERN_00_FRAME.to_vec();
    wrong_bank[9] = 0x01;
    assert!(matches!(
        parse_pattern_data(&wrong_bank),
        Err(DonnerError::ValueOutOfRange { field: "bank", .. })
    ));
}

#[test]
fn settings_response_parses_and_exposes_clock_source() {
    let settings = parse_settings_response(SETTINGS_RESPONSE).unwrap();
    assert_eq!(settings.data().len(), 50);
    assert_eq!(settings.clock_source_byte(), 4);
    assert_eq!(settings.data()[0], 0x00);
    assert_eq!(settings.data()[3], 0x01);
}

#[test]
fn settings_response_rejects_wrong_length() {
    let short = b1_frame(&[0x76, 0x00]);
    assert!(matches!(
        parse_settings_response(&short),
        Err(DonnerError::WrongPayloadLength { expected: 51, .. })
    ));
}

#[test]
fn build_frame_wraps_prefix_and_terminator() {
    let frame = build_frame(&[0x75]);
    assert_eq!(&frame[..8], &B1_PREFIX);
    assert_eq!(frame[8], 0x75);
    assert_eq!(*frame.last().unwrap(), 0xF7);
}

#[test]
fn multi_trigger_write_matches_captured_bytes_and_settings_expose_the_byte() {
    use crate::donner_protocol::{multi_trigger_write, MultiTriggerValue};
    assert_eq!(
        multi_trigger_write(MultiTriggerValue::OffSlide),
        b1_frame(&[0x14, 0x00, 0x00])
    );
    assert_eq!(
        multi_trigger_write(MultiTriggerValue::OffLegato),
        b1_frame(&[0x14, 0x02, 0x00])
    );
    assert_eq!(MultiTriggerValue::from_byte(1), Some(MultiTriggerValue::On));
    assert_eq!(MultiTriggerValue::from_byte(3), None);
    // Settings captured on 2026-09-07 with Multi Trigger On.
    let settings = parse_settings_response(SETTINGS_RESPONSE).unwrap();
    assert_eq!(settings.multi_trigger_byte(), 1);
}
