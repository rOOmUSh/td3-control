//! The pulse log's decimation and its config.
//!
//! The log records when the LIVE clock handed each pulse to the port, so
//! a long run can be compared afterwards against what an audio clock was
//! doing and against what the hardware actually played. It is a
//! diagnostic, so what matters most is that it is off unless asked for
//! and that it cannot change what is sent.

use crate::app_env::AppEnv;
use crate::web::clock::pulse_log::records;

// ── which pulses are kept ────────────────────────────────────────────

#[test]
fn every_pulse_is_kept_when_asked_for_all() {
    for pulse in 0..100 {
        assert!(records(pulse, 1), "pulse {} must be kept", pulse);
    }
    // Zero is not a setting the config allows, but the function must not
    // divide by it if one ever arrives.
    assert!(records(7, 0));
}

#[test]
fn one_entry_per_beat_keeps_every_twenty_fourth() {
    // There are 24 pulses to a quarter note.
    let kept: Vec<u64> = (0..100).filter(|pulse| records(*pulse, 24)).collect();
    assert_eq!(kept, vec![0, 24, 48, 72, 96]);
}

#[test]
fn one_entry_per_bar_keeps_every_ninety_sixth() {
    let kept: Vec<u64> = (0..400).filter(|pulse| records(*pulse, 96)).collect();
    assert_eq!(kept, vec![0, 96, 192, 288, 384]);
}

#[test]
fn the_first_pulse_is_always_kept() {
    // A log that started at pulse 13 would have to be read against an
    // offset nobody recorded. Starting at zero means the musical
    // position of the first line is known.
    for every in [1u64, 6, 24, 96, 1000] {
        assert!(records(0, every), "every {}", every);
    }
}

// ── the setting ──────────────────────────────────────────────────────

#[test]
fn the_log_is_off_in_a_fresh_config() {
    // A diagnostic that writes a file on every run without being asked
    // would be a surprise, and on a long session a large one.
    let env = AppEnv::from_template().expect("the bundled template must load");
    assert!(!env.clock_pulse_log);
}

#[test]
fn a_beat_is_the_default_spacing() {
    let env = AppEnv::from_template().expect("the bundled template must load");
    assert_eq!(env.clock_pulse_log_every, 24);
}

#[test]
fn the_log_can_be_switched_on() {
    let template =
        crate::app_env::DEFAULT_TEMPLATE.replace("CLOCK_PULSE_LOG=0", "CLOCK_PULSE_LOG=1");
    let env = AppEnv::from_str(&template).expect("valid config");
    assert!(env.clock_pulse_log);
}

#[test]
fn the_spacing_is_configurable() {
    for (written, expected) in [("1", 1u64), ("6", 6), ("96", 96), ("10000", 10_000)] {
        let template = crate::app_env::DEFAULT_TEMPLATE.replace(
            "CLOCK_PULSE_LOG_EVERY=24",
            &format!("CLOCK_PULSE_LOG_EVERY={}", written),
        );
        let env = AppEnv::from_str(&template).expect("valid config");
        assert_eq!(env.clock_pulse_log_every, expected, "written {}", written);
    }
}

#[test]
fn an_absurd_spacing_is_brought_back_into_range() {
    // Loading is deliberately permissive so a hand-edited file still
    // starts. Zero would divide by zero and a million would record
    // nothing useful, so both are pulled to the ends of the range.
    for (written, expected) in [("0", 1u64), ("1000000", 10_000)] {
        let template = crate::app_env::DEFAULT_TEMPLATE.replace(
            "CLOCK_PULSE_LOG_EVERY=24",
            &format!("CLOCK_PULSE_LOG_EVERY={}", written),
        );
        let env = AppEnv::from_str(&template).expect("a hand-edited file still starts");
        assert_eq!(env.clock_pulse_log_every, expected, "written {}", written);
    }
}

#[test]
fn the_settings_page_holds_the_fields_to_the_same_rules() {
    // The web config UI validates through the same metadata, so what is
    // typed there is accepted or refused exactly as in the file.
    crate::env_metadata::validate_value("CLOCK_PULSE_LOG", "1").expect("on");
    crate::env_metadata::validate_value("CLOCK_PULSE_LOG", "0").expect("off");
    assert!(crate::env_metadata::validate_value("CLOCK_PULSE_LOG", "maybe").is_err());

    crate::env_metadata::validate_value("CLOCK_PULSE_LOG_EVERY", "24").expect("a beat");
    crate::env_metadata::validate_value("CLOCK_PULSE_LOG_EVERY", "1").expect("every pulse");
    assert!(crate::env_metadata::validate_value("CLOCK_PULSE_LOG_EVERY", "0").is_err());
    assert!(crate::env_metadata::validate_value("CLOCK_PULSE_LOG_EVERY", "10001").is_err());
}
