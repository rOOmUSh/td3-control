//! Donner B1 native bank backup: all 128 pattern bodies plus the settings
//! response, archived byte for byte in a zip with a JSON manifest.
//!
//! Zip layout:
//! - `b1_manifest.json`: family, firmware, ports, capture time, per-block
//!   SHA-256 of the 63-byte body, whole-bank SHA-256, completion state
//! - `settings.syx`: the 60-byte settings response frame
//! - `patterns/block_NNN.b1syx`: one full 76-byte Pattern Data frame per
//!   block, `NNN` zero-based
//!
//! Bodies are stored as received. A body the codec rejects is still
//! archived; the manifest marks it with `codec_ok: false`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::bank::backup::{self, BackupResult};
use crate::device_protocol::B1_BLOCK_COUNT;
use crate::donner_pattern::{PatternBody, BODY_LEN};
use crate::donner_protocol::{self, SettingsSnapshot, SETTINGS_DATA_LEN};
use crate::error::Td3Error;
use crate::midi_io::SysexSender;

/// Everything read from the device for one backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B1BankSnapshot {
    pub bodies: Vec<[u8; BODY_LEN]>,
    pub settings: SettingsSnapshot,
}

/// Identity recorded alongside the bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct B1BackupIdentity {
    pub firmware: String,
    pub input_port: String,
    pub output_port: String,
}

/// Read every block of bank 0 and the settings block. Fails on the first
/// block that does not answer; a partial bank is never returned.
pub fn download_full_b1_bank<S: SysexSender + ?Sized>(
    sender: &mut S,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
    timeout: Duration,
    mut progress: impl FnMut(u16),
) -> Result<B1BankSnapshot, Td3Error> {
    let settings = donner_protocol::read_settings(sender, rx, timeout)?;
    let mut bodies = Vec::with_capacity(usize::from(B1_BLOCK_COUNT));
    for block in 0..B1_BLOCK_COUNT {
        let body = donner_protocol::read_pattern_body(sender, rx, block as u8, timeout)?;
        bodies.push(body);
        progress(block + 1);
    }
    Ok(B1BankSnapshot { bodies, settings })
}

/// Build the zip bytes for a snapshot.
pub fn build_b1_backup_zip(
    snapshot: &B1BankSnapshot,
    identity: &B1BackupIdentity,
) -> Result<Vec<u8>, Td3Error> {
    use std::io::{Cursor, Write};
    use zip::write::{SimpleFileOptions, ZipWriter};
    use zip::CompressionMethod;

    if snapshot.bodies.len() != usize::from(B1_BLOCK_COUNT) {
        return Err(Td3Error::BankBackupFailed(format!(
            "B1 backup needs {} bodies, got {}",
            B1_BLOCK_COUNT,
            snapshot.bodies.len()
        )));
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let fail = |e: zip::result::ZipError| Td3Error::BankBackupFailed(format!("zip: {e}"));
        let io_fail = |e: std::io::Error| Td3Error::BankBackupFailed(format!("zip write: {e}"));

        zip.start_file("b1_manifest.json", options).map_err(fail)?;
        zip.write_all(manifest_json(snapshot, identity).as_bytes())
            .map_err(io_fail)?;

        zip.start_file("settings.syx", options).map_err(fail)?;
        zip.write_all(&settings_frame(&snapshot.settings))
            .map_err(io_fail)?;

        for (block, body) in snapshot.bodies.iter().enumerate() {
            let frame = donner_protocol::pattern_data_frame(block as u8, body)?;
            zip.start_file(format!("patterns/block_{block:03}.b1syx"), options)
                .map_err(fail)?;
            zip.write_all(&frame).map_err(io_fail)?;
        }
        zip.finish().map_err(fail)?;
    }
    Ok(cursor.into_inner())
}

/// Persist a snapshot as `b1_bank_ui_backup_<TS>-<hash>.zip` in `dir`.
pub fn write_b1_backup_zip(
    dir: &Path,
    snapshot: &B1BankSnapshot,
    identity: &B1BackupIdentity,
) -> Result<BackupResult, Td3Error> {
    let bytes = build_b1_backup_zip(snapshot, identity)?;
    backup::write_named_backup_zip(dir, "b1_bank_ui_backup", &bytes)
}

fn manifest_json(snapshot: &B1BankSnapshot, identity: &B1BackupIdentity) -> String {
    let mut all = Vec::with_capacity(usize::from(B1_BLOCK_COUNT) * BODY_LEN);
    let blocks: Vec<serde_json::Value> = snapshot
        .bodies
        .iter()
        .enumerate()
        .map(|(block, body)| {
            all.extend_from_slice(body);
            serde_json::json!({
                "block": block,
                "slot": block + 1,
                "sha256": backup::sha256_hex(body),
                "codec_ok": PatternBody::parse(body).is_ok(),
            })
        })
        .collect();
    let manifest = serde_json::json!({
        "format": "td3-control-b1-bank-backup",
        "format_version": 1,
        "device_family": "b1",
        "product_name": "Donner B1",
        "firmware": identity.firmware,
        "input_port": identity.input_port,
        "output_port": identity.output_port,
        "captured_at_utc": backup::timestamp_utc(std::time::SystemTime::now()),
        "bank": 0,
        "block_count": B1_BLOCK_COUNT,
        "body_len": BODY_LEN,
        "bank_sha256": backup::sha256_hex(&all),
        "settings_sha256": backup::sha256_hex(snapshot.settings.data()),
        "complete": true,
        "blocks": blocks,
    });
    serde_json::to_string_pretty(&manifest).unwrap_or_else(|_| "{}".to_owned())
}

fn settings_frame(settings: &SettingsSnapshot) -> Vec<u8> {
    let mut payload = Vec::with_capacity(1 + SETTINGS_DATA_LEN);
    payload.push(donner_protocol::CMD_SETTINGS_RESPONSE);
    payload.extend_from_slice(settings.data());
    donner_protocol::build_frame(&payload)
}

/// Resolve the backup directory from config, defaulting to the working
/// directory like the TD-3 path.
pub fn resolve_backup_dir(configured: &Option<String>) -> Result<PathBuf, Td3Error> {
    match configured {
        Some(p) => Ok(PathBuf::from(p)),
        None => std::env::current_dir()
            .map_err(|e| Td3Error::CliError(format!("cannot resolve CWD for backup-dir: {}", e))),
    }
}
