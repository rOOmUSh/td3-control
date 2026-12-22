use crate::device_protocol::DeviceFamily;
use crate::web::clock::{
    pattern_wrap_pulses, pulse_offset_micros, ratio_pulse_offset_micros, ratio_tick_period_micros,
    ClockProfile, ClockRatio,
};

#[test]
fn td3_profile_keeps_six_and_eight_pulses_per_step() {
    assert_eq!(ClockProfile::td3(false).pulses_per_step(), 6);
    assert_eq!(ClockProfile::td3(true).pulses_per_step(), 8);
    assert_eq!(ClockProfile::td3(false).ratio(), ClockRatio::UNITY);
    assert_eq!(ClockProfile::td3(true).ratio(), ClockRatio::UNITY);
    for steps in 1..=16u8 {
        assert_eq!(
            ClockProfile::td3(false).wrap_pulses(steps),
            pattern_wrap_pulses(steps, false)
        );
        assert_eq!(
            ClockProfile::td3(true).wrap_pulses(steps),
            pattern_wrap_pulses(steps, true)
        );
    }
}

#[test]
fn b1_profile_uses_six_pulses_and_three_quarter_ratio_for_triplet() {
    assert_eq!(ClockProfile::b1(false).pulses_per_step(), 6);
    assert_eq!(ClockProfile::b1(true).pulses_per_step(), 6);
    assert_eq!(ClockProfile::b1(false).ratio(), ClockRatio::UNITY);
    assert_eq!(ClockProfile::b1(true).ratio(), ClockRatio::THREE_QUARTERS);
    assert_eq!(ClockProfile::b1(true).wrap_pulses(12), 72);
    assert_eq!(ClockProfile::b1(true).wrap_pulses(16), 96);
    assert_eq!(ClockProfile::b1(false).wrap_pulses(0), 6);
}

#[test]
fn profile_new_matches_family_constructors() {
    assert_eq!(
        ClockProfile::new(DeviceFamily::DonnerB1, true),
        ClockProfile::b1(true)
    );
    assert_eq!(ClockProfile::default(), ClockProfile::td3(false));
}

#[test]
fn unity_ratio_reproduces_pulse_offset_exactly() {
    for centibpm in [100u32, 6_000, 12_000, 12_345, 18_000, 24_000, 30_000] {
        for pulses in [0u64, 1, 6, 8, 96, 1_000, 123_456_789] {
            assert_eq!(
                ratio_pulse_offset_micros(pulses, centibpm, ClockRatio::UNITY),
                pulse_offset_micros(pulses, centibpm),
                "centibpm {centibpm} pulses {pulses}"
            );
        }
    }
}

#[test]
fn twelve_triplet_cells_at_120_take_two_seconds_on_b1() {
    // 12 cells * 6 pulses = 72 physical pulses at a wire tempo of 90 BPM.
    let micros = ratio_pulse_offset_micros(72, 12_000, ClockRatio::THREE_QUARTERS);
    assert_eq!(micros, 2_000_000);
    // 16 straight cells at 120 BPM: 96 pulses, also 2 seconds.
    assert_eq!(pulse_offset_micros(96, 12_000), 2_000_000);
}

#[test]
fn wire_period_at_three_quarters_is_four_thirds_of_logical_period() {
    // 120 BPM logical: 20833.33 us per pulse; wire 90 BPM: 27777.77 us.
    assert_eq!(ratio_tick_period_micros(12_000, ClockRatio::UNITY), 20_833);
    assert_eq!(
        ratio_tick_period_micros(12_000, ClockRatio::THREE_QUARTERS),
        27_777
    );
}

#[test]
fn fractional_bpm_is_not_rounded_before_the_ratio() {
    // 123.45 BPM logical -> 92.5875 BPM wire. One pulse lasts
    // 60_000_000 / (92.5875 * 24) = 27001.48 us, truncated to 27001.
    let one = ratio_pulse_offset_micros(1, 12_345, ClockRatio::THREE_QUARTERS);
    assert_eq!(one, 27_001);
    // Exact rational: p * 250_000_000 * 4 / (12_345 * 3).
    let p = 1_000u64;
    let expected = p * 250_000_000 * 4 / (12_345 * 3);
    assert_eq!(
        ratio_pulse_offset_micros(p, 12_345, ClockRatio::THREE_QUARTERS),
        expected
    );
}

#[test]
fn long_run_offset_does_not_accumulate_period_rounding() {
    // One hour of pulses at 123.45 BPM triplet. Summing the truncated
    // period would drift by more than one pulse; the anchor formula stays
    // within one microsecond of the rational value.
    let centibpm = 12_345u32;
    let pulses = 3_600u64 * 24 * 12_345 / 100 * 3 / 4;
    let exact_numerator = pulses as u128 * 250_000_000u128 * 4;
    let exact_denominator = centibpm as u128 * 3;
    let exact = (exact_numerator / exact_denominator) as u64;
    let actual = ratio_pulse_offset_micros(pulses, centibpm, ClockRatio::THREE_QUARTERS);
    assert!(actual.abs_diff(exact) <= 1, "actual {actual} exact {exact}");
    let summed = pulses * ratio_tick_period_micros(centibpm, ClockRatio::THREE_QUARTERS);
    assert!(
        exact - summed > 1_000,
        "summed periods drift: {}",
        exact - summed
    );
}

#[test]
fn ratio_offset_saturates_instead_of_overflowing() {
    let huge = ratio_pulse_offset_micros(u64::MAX, 1, ClockRatio::THREE_QUARTERS);
    assert_eq!(huge, u64::MAX / 3);
}
