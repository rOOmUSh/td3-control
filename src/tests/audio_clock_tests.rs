//! The boundary with the measuring tool, and the input name matching
//! that carries an older calibration forward.
//!
//! The measurement itself is not part of this build. What is tested here
//! is everything this application does with its result: reading the
//! tool's lines strictly enough that a partial or unfamiliar answer is
//! never mistaken for a measurement, and recognising the input a stored
//! calibration was taken on.

use crate::audio_clock::protocol::{parse, Line, PROTOCOL};
use crate::audio_clock::{
    finalize_measurement, same_input, uniquely_matching_input, AudioInput, ClockMeasurement,
};

fn measurement(line: &str) -> Option<crate::audio_clock::ClockMeasurement> {
    match parse(line) {
        Some(Line::Result(measurement)) => Some(*measurement),
        _ => None,
    }
}

// ── the version gate ─────────────────────────────────────────────────

#[test]
fn the_protocol_this_build_reads_is_pinned() {
    // A contract with a separate program. Changing this number without
    // changing the tool is what silently misparsed output looks like.
    assert_eq!(PROTOCOL, 1);
}

#[test]
fn a_version_line_is_read() {
    assert_eq!(parse("audio-clock 1"), Some(Line::Version(1)));
    assert_eq!(parse("audio-clock 7"), Some(Line::Version(7)));
}

#[test]
fn a_version_that_is_not_a_number_is_not_a_version() {
    assert_eq!(parse("audio-clock next"), None);
    assert_eq!(parse("audio-clock"), None);
}

// ── inputs ───────────────────────────────────────────────────────────

#[test]
fn an_input_line_keeps_the_whole_name() {
    // Device names carry spaces, slashes and brackets. Splitting on
    // anything but the first space would truncate them.
    assert_eq!(
        parse("input 1 Input 1/2 (Komplete Audio 6 WDM Audio)"),
        Some(Line::Input(AudioInput {
            id: 1,
            name: "Input 1/2 (Komplete Audio 6 WDM Audio)".to_string(),
        }))
    );
}

#[test]
fn an_input_without_a_name_is_refused() {
    assert_eq!(parse("input 3"), None);
    assert_eq!(parse("input 3 "), None);
    assert_eq!(parse("input three Line In"), None);
}

// ── progress ─────────────────────────────────────────────────────────

#[test]
fn progress_is_read_and_held_inside_its_range() {
    assert_eq!(parse("progress 0.42"), Some(Line::Progress(0.42)));
    assert_eq!(parse("progress 0"), Some(Line::Progress(0.0)));
    assert_eq!(parse("progress 1"), Some(Line::Progress(1.0)));
    // A bar cannot be drawn outside its own width.
    assert_eq!(parse("progress 1.7"), Some(Line::Progress(1.0)));
    assert_eq!(parse("progress -0.2"), Some(Line::Progress(0.0)));
}

#[test]
fn progress_that_is_not_a_number_is_ignored() {
    assert_eq!(parse("progress soon"), None);
    assert_eq!(parse("progress NaN"), None);
    assert_eq!(parse("progress inf"), None);
}

// ── results ──────────────────────────────────────────────────────────

#[test]
fn a_result_line_is_read_in_full() {
    let measured = measurement(
        "result ppm=50.7100 uncertainty=0.4300 reads=5999 scatter_ms=0.2900 spread_ppm=3.3000",
    )
    .expect("a complete result must be read");
    assert!((measured.device_ppm - 50.71).abs() < 1e-9);
    assert!((measured.uncertainty_ppm - 0.43).abs() < 1e-9);
    assert_eq!(measured.reads, 5999);
    assert!((measured.scatter_ms - 0.29).abs() < 1e-9);
    assert!((measured.piece_spread_ppm - 3.3).abs() < 1e-9);
}

#[test]
fn a_negative_correction_is_read() {
    let measured = measurement(
        "result ppm=-3.5500 uncertainty=0.0030 reads=8858 scatter_ms=0.0080 spread_ppm=0.1000",
    )
    .expect("an interface running slow is a result like any other");
    assert!(measured.device_ppm < 0.0);
}

#[test]
fn a_result_missing_any_field_is_refused() {
    // A missing uncertainty would be read as certainty, which is worse
    // than no measurement at all.
    for line in [
        "result uncertainty=0.43 reads=5999 scatter_ms=0.29 spread_ppm=3.3",
        "result ppm=50.71 reads=5999 scatter_ms=0.29 spread_ppm=3.3",
        "result ppm=50.71 uncertainty=0.43 scatter_ms=0.29 spread_ppm=3.3",
        "result ppm=50.71 uncertainty=0.43 reads=5999 spread_ppm=3.3",
        "result ppm=50.71 uncertainty=0.43 reads=5999 scatter_ms=0.29",
        "result",
    ] {
        assert!(
            measurement(line).is_none(),
            "an incomplete result must not be reported: {}",
            line
        );
    }
}

#[test]
fn a_result_with_impossible_numbers_is_refused() {
    assert!(measurement(
        "result ppm=NaN uncertainty=0.43 reads=5999 scatter_ms=0.29 spread_ppm=3.3"
    )
    .is_none());
    // An uncertainty below zero is not an uncertainty.
    assert!(measurement(
        "result ppm=50.71 uncertainty=-1 reads=5999 scatter_ms=0.29 spread_ppm=3.3"
    )
    .is_none());
    assert!(measurement(
        "result ppm=50.71 uncertainty=0.43 reads=-1 scatter_ms=0.29 spread_ppm=3.3"
    )
    .is_none());
    assert!(measurement(
        "result ppm=50.71 uncertainty=0.43 reads=0 scatter_ms=0.29 spread_ppm=3.3"
    )
    .is_none());
    assert!(measurement(
        "result ppm=50.71 uncertainty=0.43 reads=10 scatter_ms=0.29 spread_ppm=inf"
    )
    .is_none());
}

#[test]
fn a_result_is_rejected_when_the_tool_exits_nonzero_after_printing_it() {
    let outcome = ClockMeasurement {
        device_ppm: 50.71,
        uncertainty_ppm: 0.43,
        reads: 5_999,
        scatter_ms: 0.29,
        piece_spread_ppm: 3.3,
    };
    let error = finalize_measurement(Some(Ok(outcome)), Ok((false, "exit code: 1".to_string())))
        .expect_err("a failed child cannot report success");
    assert!(error.contains("failed after reporting output"));
}

#[test]
fn a_spread_that_is_not_a_number_is_carried_through() {
    // That is how the tool says the run was too short to cut into
    // stretches. It is not a failure and the rest of the result stands.
    let measured =
        measurement("result ppm=50.71 uncertainty=12.0 reads=200 scatter_ms=0.29 spread_ppm=NaN")
            .expect("a short run still reports");
    assert!(measured.piece_spread_ppm.is_nan());
    assert!((measured.device_ppm - 50.71).abs() < 1e-9);
}

#[test]
fn fields_may_arrive_in_any_order_and_extra_ones_are_ignored() {
    // A newer tool saying more than this build asked for is not an
    // error.
    let measured = measurement(
        "result spread_ppm=3.3 reads=5999 ppm=50.71 temperature=41 scatter_ms=0.29 \
         uncertainty=0.43",
    )
    .expect("order is not part of the contract");
    assert_eq!(measured.reads, 5999);
}

// ── errors and noise ─────────────────────────────────────────────────

#[test]
fn an_error_line_is_carried_word_for_word() {
    // The tool's wording is what the user is shown, so it is passed
    // through rather than replaced with something vaguer.
    let message = "the rate was not steady across the run: cut into 2, one stretch sits 49.57 ppm \
                   from the rest";
    assert_eq!(
        parse(&format!("error {}", message)),
        Some(Line::Error(message.to_string()))
    );
}

#[test]
fn an_empty_error_is_not_an_error() {
    assert_eq!(parse("error"), None);
    assert_eq!(parse("error   "), None);
}

#[test]
fn anything_unrecognised_is_skipped_rather_than_guessed_at() {
    for line in ["", "   ", "measuring for 60 s", "100%", "warning something"] {
        assert_eq!(parse(line), None, "line was: {:?}", line);
    }
}

#[test]
fn trailing_line_endings_do_not_change_a_line() {
    assert_eq!(parse("progress 0.5\r\n"), Some(Line::Progress(0.5)));
    assert_eq!(parse("audio-clock 1\r"), Some(Line::Version(1)));
}

// ── carrying an older calibration forward ────────────────────────────

#[test]
fn a_name_stored_by_the_old_enumeration_still_matches() {
    // Inputs were once listed through an interface whose name field
    // stops at 31 characters. A calibration stored then must not read as
    // a changed interface now that the full name is available.
    assert!(same_input(
        "Input 1/2 (Komplete Audio 6 WDM",
        "Input 1/2 (Komplete Audio 6 WDM Audio)"
    ));
}

#[test]
fn an_identical_name_matches() {
    assert!(same_input("Line In (Realtek)", "Line In (Realtek)"));
    assert!(same_input(" Line In ", "Line In"));
}

#[test]
fn a_different_input_does_not_match() {
    assert!(!same_input(
        "Input 3/4 (Komplete Audio 6 WDM",
        "Input 1/2 (Komplete Audio 6 WDM Audio)"
    ));
    assert!(!same_input("Line In (High Definition Audio", "Microphone"));
}

#[test]
fn a_short_prefix_is_not_a_legacy_name_match() {
    assert!(!same_input(
        "Input",
        "Input 3/4 (Komplete Audio 6 WDM Audio)"
    ));
    assert!(!same_input(
        "Input 1",
        "Input 10 (Komplete Audio 6 WDM Audio)"
    ));
    assert!(!same_input(
        "Line In (High Definition Audio",
        "Line In (High Definition Audio Device)"
    ));
}

#[test]
fn an_ambiguous_legacy_prefix_selects_no_input() {
    let inputs = vec![
        AudioInput {
            id: 1,
            name: "Input 1/2 (Komplete Audio 6 WDM Audio)".to_string(),
        },
        AudioInput {
            id: 2,
            name: "Input 1/2 (Komplete Audio 6 WDM Loopback)".to_string(),
        },
    ];
    assert!(uniquely_matching_input(&inputs, "Input 1/2 (Komplete Audio 6 WDM").is_none());
}

#[test]
fn a_longer_stored_name_does_not_match_a_shorter_input() {
    // Only the stored name may be the truncated one.
    assert!(!same_input(
        "Input 1/2 (Komplete Audio 6 WDM Audio)",
        "Input 1/2 (Komplete"
    ));
}

#[test]
fn an_empty_stored_name_matches_nothing() {
    assert!(!same_input("", "Line In"));
    assert!(!same_input("   ", "Line In"));
}
