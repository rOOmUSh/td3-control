use crate::device_protocol::DeviceFamily;
use crate::launcher::child_args::{build_control_args, LauncherDeviceChoice, LauncherMidiChoice};

#[test]
fn child_args_include_scratch_and_web_port_for_env_default_midi() {
    let args = build_control_args(
        &LauncherDeviceChoice::td3("G2-P3B"),
        &LauncherMidiChoice::EnvDefault,
        4040,
    );

    assert_eq!(
        args,
        vec!["control", "--scratch-pattern", "G2-P3B", "--port", "4040",]
    );
}

#[test]
fn child_args_include_exact_midi_pair_and_strict_flag() {
    let args = build_control_args(
        &LauncherDeviceChoice::td3("G1-P1A"),
        &LauncherMidiChoice::exact_pair("TD-3 MIDI In", "TD-3 MIDI Out"),
        3030,
    );

    assert_eq!(
        args,
        vec![
            "control",
            "--scratch-pattern",
            "G1-P1A",
            "--port",
            "3030",
            "--midi-in",
            "TD-3 MIDI In",
            "--midi-out",
            "TD-3 MIDI Out",
            "--strict-device-name",
        ]
    );
}

#[test]
fn child_args_keep_midi_names_with_spaces_as_single_values() {
    let args = build_control_args(
        &LauncherDeviceChoice::td3("G4-P8B"),
        &LauncherMidiChoice::exact_pair("USB TD-3 MO Input 1", "USB TD-3 MO Output 1"),
        5050,
    );

    assert_eq!(
        args.iter()
            .filter(|arg| arg.as_str() == "USB TD-3 MO Input 1")
            .count(),
        1
    );
    assert_eq!(
        args.iter()
            .filter(|arg| arg.as_str() == "USB TD-3 MO Output 1")
            .count(),
        1
    );
}

#[test]
fn child_args_add_family_and_b1_slot_for_donner_b1() {
    let device = LauncherDeviceChoice {
        family: DeviceFamily::DonnerB1,
        scratch: "G1-P1A".to_string(),
        b1_slot: 42,
    };
    let args = build_control_args(
        &device,
        &LauncherMidiChoice::exact_pair("DONNER B1 1", "DONNER B1 2"),
        3030,
    );

    assert_eq!(
        args,
        vec![
            "control",
            "--scratch-pattern",
            "G1-P1A",
            "--port",
            "3030",
            "--device-family",
            "b1",
            "--b1-scratch-slot",
            "42",
            "--midi-in",
            "DONNER B1 1",
            "--midi-out",
            "DONNER B1 2",
            "--strict-device-name",
        ]
    );
    assert_eq!(device.scratch_label(), "B1-042");
}
