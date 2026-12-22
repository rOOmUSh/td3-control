use clap::Parser;

use crate::app_env::AppEnv;
use crate::config::{Cli, Command};
use crate::device_protocol::{DeviceFamily, DeviceTarget};
use crate::web::handlers::{resolve_target, AppError};

fn env_from(overrides: &str) -> Result<AppEnv, crate::error::Td3Error> {
    let template = crate::app_env::DEFAULT_TEMPLATE;
    let combined = format!("{}\n{}", template, overrides);
    let path = std::env::temp_dir().join(format!(
        "td3_family_cfg_{}_{}.env",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::write(&path, combined).unwrap();
    let result = AppEnv::load_or_create(&path).map(|(env, _)| env);
    let _ = std::fs::remove_file(&path);
    result
}

#[test]
fn template_defaults_to_td3_family_and_slot_128() {
    let env = AppEnv::from_template().unwrap();
    assert_eq!(env.midi_device_family, DeviceFamily::Td3);
    assert_eq!(env.ui_b1_scratch_slot, 128);
}

#[test]
fn legacy_env_without_family_keys_stays_td3() {
    let env = env_from("MIDI_PORT_SUBSTRING=\"TD-3\"\n").unwrap();
    assert_eq!(env.midi_device_family, DeviceFamily::Td3);
    assert_eq!(env.ui_b1_scratch_slot, 128);
}

#[test]
fn env_selects_b1_family_and_slot() {
    let env = env_from("MIDI_DEVICE_FAMILY=\"b1\"\nUI_B1_SCRATCH_SLOT=7\n").unwrap();
    assert_eq!(env.midi_device_family, DeviceFamily::DonnerB1);
    assert_eq!(env.ui_b1_scratch_slot, 7);
}

#[test]
fn env_rejects_unknown_family_and_out_of_range_slot() {
    assert!(env_from("MIDI_DEVICE_FAMILY=tb303\n").is_err());
    assert!(env_from("UI_B1_SCRATCH_SLOT=0\n").is_err());
    assert!(env_from("UI_B1_SCRATCH_SLOT=129\n").is_err());
}

#[test]
fn cli_accepts_device_family_and_b1_scratch_slot() {
    let cli = Cli::try_parse_from([
        "td3-control",
        "control",
        "--device-family",
        "b1",
        "--b1-scratch-slot",
        "5",
    ])
    .unwrap();
    match cli.command {
        Some(Command::Control(args)) => {
            assert_eq!(args.midi.device_family.as_deref(), Some("b1"));
            assert_eq!(args.b1_scratch_slot, Some(5));
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn cli_without_family_flag_leaves_family_unset() {
    let cli = Cli::try_parse_from(["td3-control", "control"]).unwrap();
    match cli.command {
        Some(Command::Control(args)) => {
            assert_eq!(args.midi.device_family, None);
            assert_eq!(args.b1_scratch_slot, None);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn td3_session_resolves_tuple_and_rejects_b1_slot() {
    let target = resolve_target(DeviceFamily::Td3, Some(1), Some(4), Some("B"), None).unwrap();
    assert_eq!(target, DeviceTarget::td3(0, 3, 1).unwrap());
    assert!(matches!(
        resolve_target(DeviceFamily::Td3, Some(1), Some(1), Some("A"), Some(3)),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        resolve_target(DeviceFamily::Td3, None, Some(1), Some("A"), None),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        resolve_target(DeviceFamily::Td3, Some(5), Some(1), Some("A"), None),
        Err(AppError::BadRequest(_))
    ));
}

#[test]
fn b1_session_resolves_slot_and_rejects_td3_tuple() {
    let target = resolve_target(DeviceFamily::DonnerB1, None, None, None, Some(128)).unwrap();
    assert_eq!(target, DeviceTarget::DonnerB1 { block: 127 });
    assert!(matches!(
        resolve_target(DeviceFamily::DonnerB1, Some(1), None, None, Some(1)),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        resolve_target(DeviceFamily::DonnerB1, None, None, None, None),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        resolve_target(DeviceFamily::DonnerB1, None, None, None, Some(0)),
        Err(AppError::BadRequest(_))
    ));
    assert!(matches!(
        resolve_target(DeviceFamily::DonnerB1, None, None, None, Some(129)),
        Err(AppError::BadRequest(_))
    ));
}
