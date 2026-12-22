use super::session::CliDeviceSession;
use crate::config::Config;
use crate::device_protocol::DeviceFamily;
use crate::error::Td3Error;

/// Open a MIDI session, read the whole device bank, and write a backup zip
/// to `config.control.backup_dir` (or CWD if unset).
///
/// TD-3: all 64 slots as a `BackupKind::PreUi` bank zip. Donner B1: all
/// 128 bodies plus the settings block as a native B1 zip.
///
/// Called from `main::run` before the scratch-pattern confirmation prompt so
/// the warning box's promise ("a full device bank backup will be created
/// before any writes occur") is fulfilled on disk, not just in the browser's
/// IndexedDB. Ports are opened and closed inside this function so the web
/// server can reopen them afterwards without fighting midir's single-open
/// restriction on Windows.
pub fn run_control_backup_session(
    config: &Config,
) -> Result<crate::bank::backup::BackupResult, Td3Error> {
    let backup_dir_path = crate::donner_backup::resolve_backup_dir(&config.control.backup_dir)?;
    crate::bank::backup::ensure_backup_dir(&backup_dir_path)?;

    let mut session = CliDeviceSession::open(config)?;

    let result = match session.family() {
        DeviceFamily::Td3 => {
            eprintln!("Pre-UI-session backup: reading all 64 device slots...");
            let mut device = session.bank_device();
            let bank = crate::bank::import::download_full_bank(&mut device)?;
            crate::bank::backup::write_backup_zip(
                &backup_dir_path,
                &bank,
                crate::bank::backup::BackupKind::PreUi,
                &config.midi_export_options(),
            )?
        }
        DeviceFamily::DonnerB1 => {
            eprintln!("Pre-UI-session backup: reading all 128 Donner B1 slots and settings...");
            let firmware = session.firmware().to_owned();
            let timeout = session.timeout();
            let (output, inbox) = session.exchange_parts();
            let snapshot =
                crate::donner_backup::download_full_b1_bank(output, inbox, timeout, |done| {
                    if done % 16 == 0 {
                        eprintln!("  read {}/128 slots", done);
                    }
                })?;
            let identity = crate::donner_backup::B1BackupIdentity {
                firmware,
                input_port: config.midi.input_port_name.clone(),
                output_port: config.midi.output_port_name.clone(),
            };
            crate::donner_backup::write_b1_backup_zip(&backup_dir_path, &snapshot, &identity)?
        }
    };
    eprintln!(
        "Pre-UI-session backup written: {} (SHA-256 {}…)",
        result.path.display(),
        &result.sha256_hex[..16]
    );

    // `session` drops here, releasing the MIDI ports for the web server
    // to reopen.
    Ok(result)
}

/// Attempt the pre-UI bank backup, returning `Ok(None)` if no device is
/// connected so the web UI can still come up in offline mode.
///
/// `PortNotFound` is the only error mapped to "offline". Every other
/// failure still aborts so startup does not fake success on a half-broken
/// device.
pub fn try_pre_ui_backup(
    config: &Config,
) -> Result<Option<crate::bank::backup::BackupResult>, Td3Error> {
    match run_control_backup_session(config) {
        Ok(result) => Ok(Some(result)),
        Err(Td3Error::PortNotFound { .. }) => Ok(None),
        Err(other) => Err(other),
    }
}

/// Open a short-lived MIDI session and set the TD-3 sequencer clock source
/// to MIDI USB. Logs the outcome and never propagates a failure.
///
/// A Donner B1 session leaves the clock source untouched: LIVE playback
/// switches it explicitly when it starts and restores it afterwards.
pub fn force_usb_sync(config: &Config) {
    if config.midi.device_family != DeviceFamily::Td3 {
        eprintln!("Clock source left unchanged for the Donner B1 (set at LIVE start).");
        return;
    }
    match try_force_usb_sync(config) {
        Ok(()) => eprintln!("Sync source set to USB."),
        Err(err) => eprintln!("Could not force USB sync (continuing anyway): {}", err),
    }
}

fn try_force_usb_sync(config: &Config) -> Result<(), Td3Error> {
    let mut session = CliDeviceSession::open(config)?;
    session.set_sync_source(crate::td3_protocol::SyncSource::MidiUsb)
}
