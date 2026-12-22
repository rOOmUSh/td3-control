use super::donner_fixtures::*;
use crate::donner_pattern::{
    checksum, B1Cell, B1Image, PatternBody, BODY_LEN, FLAG_ACCENT, FLAG_RATCHET, FLAG_REST,
    FLAG_SLIDE, RAW_PAYLOAD_LEN,
};
use crate::donner_protocol::DonnerError;

/// Worked example from the protocol notes: note 36, gate 4, tempo 120,
/// transpose 0, seqLength 15 on every cell. Documented checksum 0x07.
fn worked_example_raw() -> [u8; RAW_PAYLOAD_LEN] {
    let mut raw = [0_u8; RAW_PAYLOAD_LEN];
    for cell in 0..16 {
        raw[cell * 3] = 0x24;
        raw[cell * 3 + 1] = 0x04;
        raw[cell * 3 + 2] = 0x00;
    }
    raw[48] = 0x78;
    raw[49] = 0x00;
    raw[50] = 0x0F;
    raw[51] = 0x00;
    raw
}

const WORKED_EXAMPLE_BODY: [u8; BODY_LEN] = [
    0x00, 0x07, 0x00, 0x00, 0x24, 0x04, 0x00, 0x24, 0x04, 0x00, 0x24, 0x00, 0x04, 0x00, 0x24, 0x04,
    0x00, 0x24, 0x04, 0x00, 0x00, 0x24, 0x04, 0x00, 0x24, 0x04, 0x00, 0x00, 0x24, 0x04, 0x00, 0x24,
    0x04, 0x00, 0x24, 0x00, 0x04, 0x00, 0x24, 0x04, 0x00, 0x24, 0x04, 0x00, 0x00, 0x24, 0x04, 0x00,
    0x24, 0x04, 0x00, 0x00, 0x24, 0x04, 0x00, 0x24, 0x04, 0x00, 0x78, 0x00, 0x00, 0x0F, 0x00,
];

#[test]
fn worked_example_encodes_to_documented_body() {
    let raw = worked_example_raw();
    assert_eq!(checksum(&raw), 0x07);
    let body = PatternBody::from_raw(&raw);
    assert_eq!(body.as_bytes(), &WORKED_EXAMPLE_BODY);
}

#[test]
fn worked_example_body_parses_back_to_raw() {
    let body = PatternBody::parse(&WORKED_EXAMPLE_BODY).unwrap();
    assert_eq!(body.raw_payload().unwrap(), worked_example_raw());
}

#[test]
fn fixture_body_round_trips_byte_exact() {
    let body = pattern_00_parsed();
    let raw = body.raw_payload().unwrap();
    let rebuilt = PatternBody::from_raw(&raw);
    assert_eq!(rebuilt.as_bytes(), body.as_bytes());
}

#[test]
fn fixture_image_decodes_expected_cells() {
    let image = pattern_00_image();
    assert_eq!(image.tempo, 0x78);
    assert_eq!(image.transpose, 0);
    assert_eq!(image.seq_length, 0x0F);
    assert_eq!(image.active_steps().unwrap(), 16);
    // Cells 0..=3 hold ratchet counts 1..=4 (raw nibble 0..=3, flag 0x02).
    assert_eq!(image.cells[0].note, 40);
    assert_eq!(image.cells[0].value, 4);
    assert_eq!(image.cells[0].ratchet, 0);
    assert_eq!(image.cells[0].flags, 0x02);
    assert_eq!(image.cells[3].ratchet, 3);
    // Cells 4..=11 hold gate values 1..=8 without flags.
    for (offset, cell) in image.cells[4..=11].iter().enumerate() {
        assert_eq!(cell.value, offset as u8 + 1);
        assert_eq!(cell.flags, 0);
    }
    assert_eq!(image.cells[12].flags, 0x01);
    assert_eq!(image.cells[14].ratchet, 3);
    assert_eq!(image.cells[15].note, 51);
    assert_eq!(image.cells[15].value, 4);
}

#[test]
fn image_raw_round_trip_preserves_every_byte() {
    let body = pattern_00_parsed();
    let raw = body.raw_payload().unwrap();
    let image = B1Image::from_raw(&raw).unwrap();
    assert_eq!(image.to_raw(), raw);
    assert_eq!(image.to_body().as_bytes(), body.as_bytes());
}

#[test]
fn opaque_bytes_survive_raw_round_trip() {
    let mut raw = worked_example_raw();
    raw[2] = 0x70;
    raw[5] = FLAG_RATCHET | FLAG_ACCENT | FLAG_SLIDE | FLAG_REST;
    raw[4] = 0x3A;
    raw[49] = 0xFF;
    raw[51] = 0x05;
    let body = PatternBody::from_raw(&raw);
    let parsed = PatternBody::parse(body.as_bytes()).unwrap();
    assert_eq!(parsed.raw_payload().unwrap(), raw);
    let image = B1Image::from_raw(&raw).unwrap();
    assert_eq!(image.cells[1].ratchet, 0x03);
    assert_eq!(image.cells[1].value, 0x0A);
    assert_eq!(image.transpose, 0xFF);
    assert_eq!(image.to_raw(), raw);
}

#[test]
fn high_bits_pack_into_prefix_bytes() {
    let mut raw = [0_u8; RAW_PAYLOAD_LEN];
    raw[0] = 0x80;
    raw[6] = 0x81;
    raw[7] = 0xFF;
    let body = PatternBody::from_raw(&raw);
    let bytes = body.as_bytes();
    assert_eq!(bytes[3], 0b0100_0001);
    assert_eq!(bytes[4], 0x00);
    assert_eq!(bytes[10], 0x01);
    assert_eq!(bytes[11], 0b0000_0001);
    assert_eq!(bytes[12], 0x7F);
    assert!(bytes.iter().all(|b| *b <= 0x7F));
}

#[test]
fn body_rejects_wrong_length() {
    assert_eq!(
        PatternBody::parse(&WORKED_EXAMPLE_BODY[..62]),
        Err(DonnerError::InvalidBodyLength { actual: 62 })
    );
    let mut long = WORKED_EXAMPLE_BODY.to_vec();
    long.push(0);
    assert_eq!(
        PatternBody::parse(&long),
        Err(DonnerError::InvalidBodyLength { actual: 64 })
    );
}

#[test]
fn body_rejects_bad_header_and_checksum() {
    let mut header = WORKED_EXAMPLE_BODY;
    header[0] = 0x01;
    assert_eq!(
        PatternBody::parse(&header),
        Err(DonnerError::InvalidBodyHeader { value: 1 })
    );
    let mut sum = WORKED_EXAMPLE_BODY;
    sum[1] ^= 0x01;
    assert!(matches!(
        PatternBody::parse(&sum),
        Err(DonnerError::InvalidChecksum { .. })
    ));
    let mut data = WORKED_EXAMPLE_BODY;
    data[13] ^= 0x01;
    assert!(matches!(
        PatternBody::parse(&data),
        Err(DonnerError::InvalidChecksum { .. })
    ));
}

#[test]
fn body_rejects_non_data_bytes() {
    let mut body = WORKED_EXAMPLE_BODY;
    body[20] = 0x80;
    assert!(matches!(
        PatternBody::parse(&body),
        Err(DonnerError::ValueOutOfRange { .. })
    ));
}

#[test]
fn cell_constructor_validates_ranges() {
    assert!(B1Cell::new(127, 15, 15, 127).is_ok());
    assert!(matches!(
        B1Cell::new(128, 0, 0, 0),
        Err(DonnerError::ValueOutOfRange { field: "note", .. })
    ));
    assert!(matches!(
        B1Cell::new(0, 16, 0, 0),
        Err(DonnerError::ValueOutOfRange { field: "value", .. })
    ));
    assert!(matches!(
        B1Cell::new(0, 0, 16, 0),
        Err(DonnerError::ValueOutOfRange {
            field: "ratchet",
            ..
        })
    ));
    assert!(matches!(
        B1Cell::new(0, 0, 0, 128),
        Err(DonnerError::ValueOutOfRange { field: "flags", .. })
    ));
}

#[test]
fn seq_length_16_or_more_is_rejected_as_active_steps() {
    let mut image = pattern_00_image();
    image.seq_length = 16;
    assert_eq!(
        image.active_steps(),
        Err(DonnerError::InvalidActiveSteps { value: 17 })
    );
    image.seq_length = 0;
    assert_eq!(image.active_steps(), Ok(1));
}
