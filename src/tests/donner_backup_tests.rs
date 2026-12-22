use std::collections::VecDeque;
use std::io::Read;
use std::sync::mpsc;
use std::time::Duration;

use super::donner_fixtures::*;
use crate::donner_backup::{
    build_b1_backup_zip, download_full_b1_bank, write_b1_backup_zip, B1BackupIdentity,
    B1BankSnapshot,
};
use crate::donner_protocol::parse_settings_response;
use crate::error::Td3Error;
use crate::midi_io::SysexSender;

const TIMEOUT: Duration = Duration::from_millis(200);

/// Answers settings reads and pattern reads by parsing the request.
struct FakeB1 {
    tx: mpsc::Sender<Vec<u8>>,
    fail_block: Option<u8>,
    sent: VecDeque<Vec<u8>>,
}

impl SysexSender for FakeB1 {
    fn send_bytes(&mut self, bytes: &[u8]) -> Result<(), Td3Error> {
        self.sent.push_back(bytes.to_vec());
        let reply = match bytes[8] {
            0x75 => Some(SETTINGS_RESPONSE.to_vec()),
            0x77 => {
                let block = bytes[10];
                if self.fail_block == Some(block) {
                    None
                } else {
                    Some(pattern_data_frame_for(block, &body_for_block(block)))
                }
            }
            _ => None,
        };
        if let Some(reply) = reply {
            self.tx
                .send(reply)
                .map_err(|e| Td3Error::Midi(format!("test channel: {e}")))?;
        }
        Ok(())
    }
}

/// Fixture body with the first note byte replaced by the block number so
/// every block is distinct and still checksums.
fn body_for_block(block: u8) -> [u8; 63] {
    let mut raw = pattern_00_parsed().raw_payload().unwrap();
    raw[0] = block;
    *crate::donner_pattern::PatternBody::from_raw(&raw).as_bytes()
}

fn fake(fail_block: Option<u8>) -> (FakeB1, mpsc::Receiver<Vec<u8>>) {
    let (tx, rx) = mpsc::channel();
    (
        FakeB1 {
            tx,
            fail_block,
            sent: VecDeque::new(),
        },
        rx,
    )
}

fn identity() -> B1BackupIdentity {
    B1BackupIdentity {
        firmware: "1.1.2".to_owned(),
        input_port: "DONNER B1 1".to_owned(),
        output_port: "DONNER B1 2".to_owned(),
    }
}

#[test]
fn full_bank_download_reads_settings_then_every_block_in_order() {
    let (mut sender, rx) = fake(None);
    let mut progress = Vec::new();
    let snapshot = download_full_b1_bank(&mut sender, &rx, TIMEOUT, |n| progress.push(n)).unwrap();
    assert_eq!(snapshot.bodies.len(), 128);
    assert_eq!(snapshot.settings.clock_source_byte(), 4);
    assert_eq!(progress.len(), 128);
    assert_eq!(progress.first(), Some(&1));
    assert_eq!(progress.last(), Some(&128));
    assert_eq!(sender.sent.len(), 129);
    assert_eq!(sender.sent[0], b1_frame(&[0x75]));
    for block in 0..128u8 {
        assert_eq!(
            sender.sent[1 + usize::from(block)],
            b1_frame(&[0x77, 0x00, block])
        );
        assert_eq!(snapshot.bodies[usize::from(block)], body_for_block(block));
    }
}

#[test]
fn full_bank_download_fails_on_a_silent_block() {
    let (mut sender, rx) = fake(Some(77));
    let err = download_full_b1_bank(&mut sender, &rx, TIMEOUT, |_| {}).unwrap_err();
    assert!(matches!(err, Td3Error::Timeout { .. }));
    assert_eq!(sender.sent.len(), 1 + 78);
}

#[test]
fn backup_zip_contains_manifest_settings_and_128_frames() {
    let (mut sender, rx) = fake(None);
    let snapshot = download_full_b1_bank(&mut sender, &rx, TIMEOUT, |_| {}).unwrap();
    let bytes = build_b1_backup_zip(&snapshot, &identity()).unwrap();

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 130);

    let mut manifest = String::new();
    archive
        .by_name("b1_manifest.json")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(json["device_family"], "b1");
    assert_eq!(json["firmware"], "1.1.2");
    assert_eq!(json["block_count"], 128);
    assert_eq!(json["complete"], true);
    assert_eq!(json["blocks"].as_array().unwrap().len(), 128);
    assert_eq!(json["blocks"][5]["slot"], 6);
    assert_eq!(json["blocks"][5]["codec_ok"], true);

    let mut settings = Vec::new();
    archive
        .by_name("settings.syx")
        .unwrap()
        .read_to_end(&mut settings)
        .unwrap();
    assert_eq!(settings.len(), 60);
    assert_eq!(
        parse_settings_response(&settings).unwrap(),
        snapshot.settings
    );

    let mut frame = Vec::new();
    archive
        .by_name("patterns/block_127.b1syx")
        .unwrap()
        .read_to_end(&mut frame)
        .unwrap();
    assert_eq!(frame.len(), 76);
    assert_eq!(frame[10], 127);
    assert_eq!(&frame[12..75], &snapshot.bodies[127]);
}

#[test]
fn backup_zip_rejects_incomplete_snapshot() {
    let snapshot = B1BankSnapshot {
        bodies: vec![pattern_00_body(); 127],
        settings: parse_settings_response(SETTINGS_RESPONSE).unwrap(),
    };
    let err = build_b1_backup_zip(&snapshot, &identity()).unwrap_err();
    assert!(matches!(err, Td3Error::BankBackupFailed(_)));
}

#[test]
fn backup_zip_archives_bodies_the_codec_rejects() {
    let mut bodies = vec![pattern_00_body(); 128];
    bodies[3][1] ^= 0x01;
    let snapshot = B1BankSnapshot {
        bodies,
        settings: parse_settings_response(SETTINGS_RESPONSE).unwrap(),
    };
    let bytes = build_b1_backup_zip(&snapshot, &identity()).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut manifest = String::new();
    archive
        .by_name("b1_manifest.json")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert_eq!(json["blocks"][3]["codec_ok"], false);
    assert_eq!(json["blocks"][2]["codec_ok"], true);
}

#[test]
fn backup_zip_is_written_with_hash_suffix() {
    let dir = std::env::temp_dir().join(format!(
        "td3_b1_backup_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let snapshot = B1BankSnapshot {
        bodies: vec![pattern_00_body(); 128],
        settings: parse_settings_response(SETTINGS_RESPONSE).unwrap(),
    };
    let result = write_b1_backup_zip(&dir, &snapshot, &identity()).unwrap();
    let name = result
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    assert!(name.starts_with("b1_bank_ui_backup_"), "{name}");
    assert!(name.ends_with(&format!("-{}.zip", &result.sha256_hex[..16])));
    assert!(result.path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
