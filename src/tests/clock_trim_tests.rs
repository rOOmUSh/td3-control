//! The playback rate correction: its arithmetic, its resolution, its
//! default, and the config plumbing that carries it.
//!
//! The arithmetic is exercised through `apply_ppb`, which takes the
//! correction as an argument. `apply` reads a process-wide value, and
//! writing that from a test would be visible to every other test running
//! in parallel, including the audition schedules that assert exact
//! microsecond offsets.

use crate::app_env::AppEnv;
use crate::clock_trim::{apply, apply_ppb, ppm_to_ppb, trim_ppb, MAX_TRIM_PPB};

/// One hour of microseconds. Long enough that flooring the result to a
/// whole microsecond costs under a thousandth of a ppm, so the tests
/// measure the arithmetic rather than that rounding.
const ONE_HOUR_US: u64 = 3_600_000_000;

#[test]
fn the_default_correction_is_none() {
    // Nothing installs a correction unless the config asks for one, so a
    // fresh build must emit the exact musical rate. A non-zero default
    // would silently retune every user's transport.
    assert_eq!(trim_ppb(), 0);
    assert_eq!(apply(ONE_HOUR_US), ONE_HOUR_US);
    assert_eq!(apply(1), 1);
}

#[test]
fn zero_leaves_the_interval_untouched() {
    for micros in [0u64, 1, 20_833, ONE_HOUR_US, u64::MAX] {
        assert_eq!(apply_ppb(micros, 0), micros, "micros {}", micros);
    }
}

#[test]
fn a_positive_correction_shortens_the_interval() {
    // Positive runs playback faster, so the same musical span occupies
    // less wall-clock time.
    let corrected = apply_ppb(ONE_HOUR_US, 100_000);
    assert!(corrected < ONE_HOUR_US);
    let applied = (ONE_HOUR_US as f64 / corrected as f64 - 1.0) * 1e6;
    assert!(
        (applied - 100.0).abs() < 0.001,
        "expected 100 ppm, applied {:.4}",
        applied
    );
}

#[test]
fn a_negative_correction_lengthens_the_interval() {
    let corrected = apply_ppb(ONE_HOUR_US, -100_000);
    assert!(corrected > ONE_HOUR_US);
    let applied = (ONE_HOUR_US as f64 / corrected as f64 - 1.0) * 1e6;
    assert!(
        (applied + 100.0).abs() < 0.001,
        "expected -100 ppm, applied {:.4}",
        applied
    );
}

#[test]
fn a_fraction_of_a_part_per_million_is_a_distinct_setting() {
    // The whole reason the correction is held in parts per billion. At
    // One ppm is 3.6 milliseconds per hour, so rounding a measured
    // 50.73 up to 51 would throw away most of what was measured.
    let a = apply_ppb(ONE_HOUR_US, ppm_to_ppb(50.73));
    let b = apply_ppb(ONE_HOUR_US, ppm_to_ppb(51.0));
    assert_ne!(a, b, "50.73 and 51 must not collapse to one interval");

    let applied = (ONE_HOUR_US as f64 / a as f64 - 1.0) * 1e6;
    assert!(
        (applied - 50.73).abs() < 0.001,
        "expected 50.73 ppm, applied {:.4}",
        applied
    );

    // A hundredth of a ppm stays distinguishable, which is finer than
    // any measurement fed to it.
    assert_ne!(ppm_to_ppb(50.73), ppm_to_ppb(50.74));
}

#[test]
fn parts_per_million_convert_to_whole_parts_per_billion() {
    assert_eq!(ppm_to_ppb(0.0), 0);
    assert_eq!(ppm_to_ppb(51.0), 51_000);
    assert_eq!(ppm_to_ppb(50.73), 50_730);
    assert_eq!(ppm_to_ppb(-23.03), -23_030);
    // Past a thousandth of a ppm there is nothing worth keeping, so it
    // rounds rather than carrying meaningless digits.
    assert_eq!(ppm_to_ppb(1.234_56), 1_235);
    // Out of range clamps, never wraps.
    assert_eq!(ppm_to_ppb(1e9), MAX_TRIM_PPB);
    assert_eq!(ppm_to_ppb(-1e9), -MAX_TRIM_PPB);
    assert_eq!(ppm_to_ppb(f64::NAN), 0);
}

#[test]
fn the_correction_scales_the_whole_span_not_each_step() {
    // The correction applies to a span measured from a fixed anchor, so
    // it must not depend on how that span is subdivided. Rounding a step
    // at a time and summing is what the truncation bug did.
    const STEP_US: u64 = 20_833;
    const STEPS: u64 = 2_880;
    let ppb = ppm_to_ppb(52.0);
    let whole = apply_ppb(STEP_US * STEPS, ppb);
    let summed = apply_ppb(STEP_US, ppb) * STEPS;
    assert!(
        whole.abs_diff(summed) > STEPS / 2,
        "per-step rounding should differ measurably from the whole span, \
         otherwise this test proves nothing: {} vs {}",
        whole,
        summed
    );
    let exact = (STEP_US * STEPS) as f64 * 1_000_000_000.0 / 1_000_052_000.0;
    assert!(
        (whole as f64 - exact).abs() < 1.0,
        "whole span {} is not within a microsecond of {:.1}",
        whole,
        exact
    );
}

#[test]
fn extreme_corrections_stay_finite() {
    // A correction can only ever be clamped to the config bound, but the
    // arithmetic must not overflow or divide by zero even so.
    for ppb in [MAX_TRIM_PPB, -MAX_TRIM_PPB, i32::MAX, i32::MIN] {
        let corrected = apply_ppb(ONE_HOUR_US, ppb);
        assert!(corrected > 0, "ppb {} produced {}", ppb, corrected);
    }
    assert!(apply_ppb(u64::MAX, -MAX_TRIM_PPB) > 0);
}

#[test]
fn the_config_default_carries_no_correction() {
    // The shipped template must not retune anyone's transport, and the
    // device field must start empty so a stored trim is never reported
    // as measured on hardware it was not measured on.
    let env = AppEnv::from_template().expect("the bundled template must load");
    assert_eq!(env.clock_trim_ppb, 0);
    assert!(env.clock_trim_device.is_empty());
}

#[test]
fn a_fractional_setting_survives_the_config() {
    let template = crate::app_env::DEFAULT_TEMPLATE
        .replace("CLOCK_TRIM_PPM=0", "CLOCK_TRIM_PPM=50.73")
        .replace("CLOCK_TRIM_DEVICE=\"\"", "CLOCK_TRIM_DEVICE=\"Komplete\"");
    let env = AppEnv::from_str(&template).expect("valid config");
    assert_eq!(env.clock_trim_ppb, 50_730);
    assert_eq!(env.clock_trim_device, "Komplete");
}

#[test]
fn a_whole_number_setting_still_reads_as_before() {
    // Settings written before fractions were accepted must keep working.
    for (written, expected) in [("51", 51_000), ("-3", -3_000), ("0", 0)] {
        let template = crate::app_env::DEFAULT_TEMPLATE
            .replace("CLOCK_TRIM_PPM=0", &format!("CLOCK_TRIM_PPM={}", written));
        let env = AppEnv::from_str(&template).expect("valid config");
        assert_eq!(env.clock_trim_ppb, expected, "written {}", written);
    }
}

#[test]
fn a_correction_outside_the_bound_is_rejected_at_load() {
    for written in ["5000", "-5000", "1000.5"] {
        let template = crate::app_env::DEFAULT_TEMPLATE
            .replace("CLOCK_TRIM_PPM=0", &format!("CLOCK_TRIM_PPM={}", written));
        let error = AppEnv::from_str(&template)
            .expect_err("a correction past the bound is a typo, not a measurement");
        assert!(
            error.to_string().contains("CLOCK_TRIM_PPM"),
            "the error must name the key: {}",
            error
        );
    }
}

#[test]
fn a_correction_that_is_not_a_number_is_rejected() {
    let template =
        crate::app_env::DEFAULT_TEMPLATE.replace("CLOCK_TRIM_PPM=0", "CLOCK_TRIM_PPM=fast");
    let error = AppEnv::from_str(&template).expect_err("text is not a correction");
    assert!(error.to_string().contains("CLOCK_TRIM_PPM"));
}

#[test]
fn the_settings_page_holds_the_field_to_the_same_rule() {
    // The web config UI validates through the same metadata, so a value
    // typed there must be accepted or refused exactly as one in the file.
    crate::env_metadata::validate_value("CLOCK_TRIM_PPM", "50.73")
        .expect("a fraction is the point of the field");
    crate::env_metadata::validate_value("CLOCK_TRIM_PPM", "-23.03").expect("negatives too");
    crate::env_metadata::validate_value("CLOCK_TRIM_PPM", "0").expect("plain zero");
    assert!(crate::env_metadata::validate_value("CLOCK_TRIM_PPM", "5000").is_err());
    assert!(crate::env_metadata::validate_value("CLOCK_TRIM_PPM", "fast").is_err());
}
