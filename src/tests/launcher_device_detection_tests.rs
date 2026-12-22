use crate::device_protocol::DeviceFamily;
use crate::launcher::midi_probe::PortListing;
use crate::launcher::startup_state::{detect_single_family, family_of_port, partner_port};

fn listing(inputs: &[&str], outputs: &[&str]) -> PortListing {
    PortListing {
        inputs: inputs.iter().map(|s| s.to_string()).collect(),
        outputs: outputs.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn family_of_port_reads_the_default_names_case_insensitively() {
    assert_eq!(family_of_port("DONNER B1"), Some(DeviceFamily::DonnerB1));
    assert_eq!(family_of_port("donner b1 2"), Some(DeviceFamily::DonnerB1));
    assert_eq!(family_of_port("TD-3"), Some(DeviceFamily::Td3));
    assert_eq!(family_of_port("TD-3-MO"), Some(DeviceFamily::Td3));
    assert_eq!(family_of_port("Komplete Audio 6 MIDI"), None);
}

#[test]
fn single_b1_is_detected_with_its_port_pair() {
    let ports = listing(
        &["Komplete Audio 6 MIDI", "DONNER B1"],
        &[
            "Microsoft GS Wavetable Synth",
            "Komplete Audio 6 MIDI",
            "DONNER B1",
        ],
    );
    assert_eq!(
        detect_single_family(&ports),
        Some((
            DeviceFamily::DonnerB1,
            "DONNER B1".to_string(),
            "DONNER B1".to_string()
        ))
    );
}

#[test]
fn single_td3_is_detected() {
    let ports = listing(&["TD-3-MO"], &["TD-3-MO", "Komplete Audio 6 MIDI"]);
    assert_eq!(
        detect_single_family(&ports),
        Some((
            DeviceFamily::Td3,
            "TD-3-MO".to_string(),
            "TD-3-MO".to_string()
        ))
    );
}

#[test]
fn two_families_or_no_family_leave_the_choice_to_the_user() {
    let both = listing(&["DONNER B1", "TD-3"], &["DONNER B1", "TD-3"]);
    assert_eq!(detect_single_family(&both), None);
    let none = listing(&["Komplete Audio 6 MIDI"], &["Komplete Audio 6 MIDI"]);
    assert_eq!(detect_single_family(&none), None);
}

#[test]
fn ambiguous_or_one_sided_ports_of_a_family_are_not_auto_selected() {
    let two_inputs = listing(&["TD-3", "TD-3 2"], &["TD-3"]);
    assert_eq!(detect_single_family(&two_inputs), None);
    let no_output = listing(&["DONNER B1"], &["Komplete Audio 6 MIDI"]);
    assert_eq!(detect_single_family(&no_output), None);
}

#[test]
fn partner_port_prefers_the_exact_name_then_the_family_match() {
    let outputs = vec![
        "Microsoft GS Wavetable Synth".to_string(),
        "DONNER B1".to_string(),
    ];
    assert_eq!(
        partner_port("DONNER B1", &outputs),
        Some("DONNER B1".to_string())
    );
    let outputs = vec![
        "USB TD-3 Out".to_string(),
        "Komplete Audio 6 MIDI".to_string(),
    ];
    assert_eq!(
        partner_port("USB TD-3 In", &outputs),
        Some("USB TD-3 Out".to_string())
    );
    let outputs = vec!["USB TD-3 Out A".to_string(), "USB TD-3 Out B".to_string()];
    assert_eq!(partner_port("USB TD-3 In", &outputs), None);
    assert_eq!(
        partner_port("Komplete Audio 6 MIDI", &["TD-3".to_string()]),
        None
    );
}
