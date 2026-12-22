use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

use crate::web::api_types::{
    BpmRequest, TransportResponse, TransportWrapPulseRequest, TransportWrapPulseResponse,
};
use crate::web::clock::{
    pattern_wrap_pulses, pulse_deadline, pulse_offset_micros, queued_send_rejection,
    trimmed_pulse_offset_micros, wait_for_scheduled_start, ClockPulseTestHarness,
    ClockStartTestHarness,
};

#[test]
fn start_acknowledgement_waits_for_success() {
    let harness = ClockStartTestHarness::new(Duration::from_secs(1));
    let monitor = harness.monitor();
    let (result_tx, result_rx) = mpsc::channel();
    let waiter = thread::spawn(move || {
        let _ = result_tx.send(monitor.wait_for_start());
    });

    assert!(result_rx.recv_timeout(Duration::from_millis(20)).is_err());
    harness.mark_started();
    assert!(result_rx
        .recv_timeout(Duration::from_millis(200))
        .expect("start waiter should receive acknowledgement")
        .is_ok());
    waiter.join().expect("start waiter thread should finish");

    harness.mark_stopped();
    assert!(harness.monitor().wait_for_start().is_ok());
}

#[test]
fn start_acknowledgement_propagates_send_failure() {
    let harness = ClockStartTestHarness::new(Duration::from_secs(1));
    harness.mark_failed("MIDI Start send failed: test driver error");
    harness.mark_stopped();

    let error = harness
        .monitor()
        .wait_for_start()
        .expect_err("failed Start send must not acknowledge success");
    assert!(error.to_string().contains("test driver error"));
}

#[test]
fn start_acknowledgement_reports_stop_before_start() {
    let harness = ClockStartTestHarness::new(Duration::from_secs(1));
    harness.mark_stopped();

    let error = harness
        .monitor()
        .wait_for_start()
        .expect_err("stopped runner must not acknowledge success");
    assert!(error
        .to_string()
        .contains("stopped before MIDI Start was sent"));

    harness.mark_started();
    assert!(harness.monitor().wait_for_start().is_err());
}

#[test]
fn start_acknowledgement_timeout_is_bounded() {
    let harness = ClockStartTestHarness::new(Duration::from_millis(25));
    let started = Instant::now();

    let error = harness
        .monitor()
        .wait_for_start()
        .expect_err("missing acknowledgement must time out");
    let elapsed = started.elapsed();

    assert!(matches!(error, crate::error::Td3Error::Timeout { .. }));
    assert!(elapsed >= Duration::from_millis(20));
    assert!(elapsed < Duration::from_secs(1));
}

#[test]
fn scheduled_start_wait_stops_promptly() {
    let stop = Arc::new(AtomicBool::new(false));
    let waiter_stop = Arc::clone(&stop);
    let started = Instant::now();
    let waiter = thread::spawn(move || {
        wait_for_scheduled_start(Instant::now() + Duration::from_secs(1), &waiter_stop)
    });

    thread::sleep(Duration::from_millis(20));
    stop.store(true, Ordering::Release);

    assert!(!waiter
        .join()
        .expect("scheduled start waiter thread should finish"));
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[test]
fn queued_sends_are_rejected_after_stop_or_abandon() {
    let stop = AtomicBool::new(false);
    let abandon = AtomicBool::new(false);
    assert_eq!(queued_send_rejection(&stop, &abandon), None);

    stop.store(true, Ordering::Release);
    assert_eq!(
        queued_send_rejection(&stop, &abandon),
        Some("clock transport stopped before queued send")
    );

    abandon.store(true, Ordering::Release);
    assert_eq!(
        queued_send_rejection(&stop, &abandon),
        Some("clock transport was abandoned after a MIDI timeout")
    );
}

#[test]
fn wrap_pulse_count_matches_normal_and_triplet_steps() {
    assert_eq!(pattern_wrap_pulses(16, false), 96);
    assert_eq!(pattern_wrap_pulses(16, true), 128);
    assert_eq!(pattern_wrap_pulses(1, false), 6);
}

#[test]
fn tempo_revision_applies_after_a_successful_monotonic_pulse() {
    let mut harness = ClockPulseTestHarness::new(12_000);
    let initial = harness.publish_pulse(1_000_000);
    assert_eq!(initial.pulse_index, 0);
    assert_eq!(initial.centibpm, 12_000);
    assert_eq!(initial.tempo_revision, 0);

    let revision = harness.set_centibpm(14_000);
    let applied = harness.publish_pulse(1_020_000);
    assert_eq!(applied.pulse_index, 1);
    assert_eq!(applied.centibpm, 14_000);
    assert_eq!(applied.tempo_revision, revision);

    let following = harness.publish_pulse(1_038_000);
    assert_eq!(following.pulse_index, 2);
    assert_eq!(following.tempo_revision, revision);
}

#[test]
fn rapid_tempo_requests_report_the_latest_applied_revision() {
    let mut harness = ClockPulseTestHarness::new(12_000);
    harness.publish_pulse(2_000_000);
    let first_revision = harness.set_centibpm(14_000);
    let latest_revision = harness.set_centibpm(16_000);
    assert!(latest_revision > first_revision);

    let monitor = harness.monitor();
    let applied = harness.publish_pulse(2_020_000);
    let observed = monitor
        .wait_for_tempo_revision(first_revision)
        .expect("latest tempo should satisfy an older revision waiter");
    assert_eq!(applied.centibpm, 16_000);
    assert_eq!(observed.tempo_revision, latest_revision);
    assert_eq!(observed.centibpm, 16_000);
}

#[test]
fn pulse_wait_returns_the_exact_boundary_snapshot() {
    let mut harness = ClockPulseTestHarness::new(12_000);
    let monitor = harness.monitor();
    let waiter = thread::spawn(move || monitor.wait_for_pulse(6));

    for pulse in 0..=6 {
        let snapshot = harness.publish_pulse(3_000_000 + pulse * 20_000);
        assert_eq!(snapshot.pulse_index, pulse);
    }

    let reached = waiter
        .join()
        .expect("pulse waiter thread should finish")
        .expect("pulse target should be reached");
    assert_eq!(reached.pulse_index, 6);
    assert_eq!(reached.epoch_micros, 3_120_000);
}

#[test]
fn expired_pulse_target_is_not_reported_as_the_latest_pulse() {
    let mut harness = ClockPulseTestHarness::new(12_000);
    let monitor = harness.monitor();

    for pulse in 0..=4_096 {
        harness.publish_pulse(4_000_000 + pulse * 20_000);
    }

    assert!(monitor.wait_for_pulse(0).is_none());
    assert_eq!(
        monitor
            .latest_running_pulse()
            .expect("running monitor should retain its latest pulse")
            .pulse_index,
        4_096
    );
}

#[test]
fn stopping_releases_pending_pulse_and_tempo_waiters() {
    let harness = ClockPulseTestHarness::new(12_000);
    let pulse_monitor = harness.monitor();
    let tempo_monitor = harness.monitor();
    let revision = harness.set_centibpm(14_000);
    let pulse_waiter = thread::spawn(move || pulse_monitor.wait_for_pulse(96));
    let tempo_waiter = thread::spawn(move || tempo_monitor.wait_for_tempo_revision(revision));

    harness.stop();

    assert!(pulse_waiter
        .join()
        .expect("pulse waiter thread should finish")
        .is_none());
    assert!(tempo_waiter
        .join()
        .expect("tempo waiter thread should finish")
        .is_none());
}

#[test]
fn changed_tempo_schedules_a_full_period_after_the_previous_tick() {
    // A tempo change re-anchors on the tick just sent, so the next pulse
    // lands one complete new period later rather than a compressed one.
    // Stated against the scheduled period rather than a literal, so the
    // property holds whatever rate trim is in force.
    let sent = Instant::now() + Duration::from_millis(21);
    let changed = pulse_deadline(sent, 7, 8, 25_000);
    let one_period = Duration::from_micros(trimmed_pulse_offset_micros(1, 25_000));

    assert_eq!(changed, sent + one_period);
    assert!(changed > sent);
    // centibpm 25_000 is 250_000_000 / 25_000 = 10_000 us untrimmed.
    assert_eq!(pulse_offset_micros(1, 25_000), 10_000);
}

#[test]
fn stable_tempo_deadlines_stay_locked_to_the_anchor() {
    // Every deadline is measured from the anchor, so only the distance
    // from the anchor pulse matters, not where in the run it sits.
    // Stated without literals so the property holds under any rate trim;
    // the exact untrimmed arithmetic is asserted separately.
    let anchor = Instant::now();

    assert_eq!(
        pulse_deadline(anchor, 100, 105, 12_500),
        pulse_deadline(anchor, 0, 5, 12_500),
        "an anchor set partway through measures from its own pulse"
    );
    assert_eq!(
        pulse_deadline(anchor, 7, 7, 12_500),
        anchor,
        "the anchor pulse fires at the anchor"
    );
    assert!(pulse_deadline(anchor, 0, 5, 12_500) > pulse_deadline(anchor, 0, 1, 12_500));

    // centibpm 12_500 is exactly 20_000 us per pulse untrimmed.
    assert_eq!(pulse_offset_micros(1, 12_500), 20_000);
    assert_eq!(pulse_offset_micros(5, 12_500), 100_000);
}

#[test]
fn the_clock_trim_scales_the_grid_without_touching_the_musical_value() {
    // The trim exists because the host clock and the audio interface
    // that records it are separate oscillators. It shifts the emitted
    // rate only; anything reasoning about pattern timing keeps the exact
    // musical value. Passes whether the trim is set or zero.
    let pulses = 48_000; // ten minutes at 120 BPM
    let musical = pulse_offset_micros(pulses, 12_000) as f64;
    let emitted = trimmed_pulse_offset_micros(pulses, 12_000) as f64;
    let applied_ppm = (musical / emitted - 1.0) * 1e6;

    assert!(
        (applied_ppm - crate::clock_trim::trim_ppm()).abs() < 0.5,
        "trim applied {:.2} ppm, configured {} ppm",
        applied_ppm,
        crate::clock_trim::trim_ppm()
    );
    assert_eq!(
        pulse_offset_micros(48, 12_000),
        1_000_000,
        "the musical value stays exact regardless of the trim"
    );
}

#[test]
fn a_fractional_pulse_period_does_not_accumulate() {
    // 120 BPM is 20833.333 us per pulse. Stepping a deadline by the
    // truncated 20833 loses 0.333 us every tick, which is 16 ppm and
    // grows without bound. Deriving each deadline from the anchor keeps
    // the whole span within a microsecond of exact however long it runs.
    const CENTIBPM: u32 = 12_000;
    // 24 pulses per quarter, 120 quarters per minute, 60 minutes.
    const ONE_HOUR_PULSES: u64 = 24 * 120 * 60;

    for pulses in [1u64, 24, 2_880, ONE_HOUR_PULSES] {
        let exact_us = pulses as f64 * 250_000_000.0 / f64::from(CENTIBPM);
        let offset_us = pulse_offset_micros(pulses, CENTIBPM) as f64;
        assert!(
            exact_us - offset_us < 1.0,
            "{} pulses drifted {:.3} us from exact",
            pulses,
            exact_us - offset_us
        );
    }

    // The hour is exact here, and the old stepping would have lost 57.6
    // ms of it.
    assert_eq!(
        pulse_offset_micros(ONE_HOUR_PULSES, CENTIBPM),
        3_600_000_000,
        "one hour at 120 BPM is exactly 3600 s"
    );
    let stepped_us = 20_833u64 * ONE_HOUR_PULSES;
    assert_eq!(
        pulse_offset_micros(ONE_HOUR_PULSES, CENTIBPM) - stepped_us,
        57_600,
        "the truncated period would have run 57.6 ms fast over an hour"
    );
}

#[test]
fn pulse_offset_is_exact_at_every_tempo_the_app_accepts() {
    // The truncation this replaced was tempo dependent, reaching 64 ppm
    // at 180 and 240 BPM while vanishing at 100, 125, 160 and 200. The
    // anchored offset holds sub-microsecond across the whole range.
    for centibpm in [
        2_000u32, 11_000, 12_000, 13_000, 17_400, 18_000, 24_000, 30_000,
    ] {
        let pulses: u64 = 24 * 60 * 10; // ten minutes of quarters at 24 ppqn
        let exact_us = pulses as f64 * 250_000_000.0 / f64::from(centibpm);
        let offset_us = pulse_offset_micros(pulses, centibpm) as f64;
        assert!(
            exact_us - offset_us < 1.0,
            "centibpm {} drifted {:.3} us",
            centibpm,
            exact_us - offset_us
        );
    }
}

#[test]
fn transport_response_serializes_applied_tempo_fields_as_camel_case() {
    let response = TransportResponse {
        ok: true,
        started_at_epoch_ms: 100,
        transport_id: 7,
        ppqn: 24,
        centibpm: Some(14_037),
        tempo_revision: Some(3),
        effective_pulse_index: Some(42),
        effective_at_epoch_micros: Some(123_456_789),
        server_epoch_micros: Some(123_456_999),
    };
    let json = serde_json::to_value(response).expect("transport response should serialize");

    assert_eq!(json["centibpm"], 14_037);
    assert_eq!(json["tempoRevision"], 3);
    assert_eq!(json["effectivePulseIndex"], 42);
    assert_eq!(json["effectiveAtEpochMicros"], 123_456_789u64);
    assert_eq!(json["serverEpochMicros"], 123_456_999u64);
}

#[test]
fn transport_start_accepts_browser_target_epoch_field() {
    let camel: BpmRequest =
        serde_json::from_str(r#"{"centibpm":12000,"targetEpochMicros":123456789}"#)
            .expect("browser transport request should deserialize");
    assert_eq!(camel.target_epoch_micros, Some(123_456_789));

    let legacy: BpmRequest =
        serde_json::from_str(r#"{"centibpm":12000,"target_epoch_micros":987654321}"#)
            .expect("legacy transport request should deserialize");
    assert_eq!(legacy.target_epoch_micros, Some(987_654_321));
}

#[test]
fn wrap_pulse_wire_fields_are_optional_and_camel_case() {
    let legacy: TransportWrapPulseRequest = serde_json::from_str(
        r#"{"transportId":7,"anchorEpochMs":100,"wrapIndex":2,"activeSteps":16,"triplet":false}"#,
    )
    .expect("legacy wrap request should deserialize");
    assert_eq!(legacy.anchor_pulse_index, None);

    let pulse: TransportWrapPulseRequest = serde_json::from_str(
        r#"{"transportId":7,"anchorEpochMs":100,"anchorPulseIndex":96,"wrapIndex":2,"activeSteps":16,"triplet":false}"#,
    )
    .expect("pulse wrap request should deserialize");
    assert_eq!(pulse.anchor_pulse_index, Some(96));

    let response = TransportWrapPulseResponse {
        ok: true,
        exact_boundary: Some(true),
        transport_id: 7,
        wrap_index: 3,
        wrap_epoch_ms: 200,
        wrap_epoch_micros: Some(200_123),
        server_epoch_ms: 201,
        ppqn: 24,
        pulse_index: Some(192),
    };
    let json = serde_json::to_value(response).expect("wrap response should serialize");
    assert_eq!(json["pulseIndex"], 192);
    assert_eq!(json["wrapEpochMicros"], 200_123);
    assert_eq!(json["exactBoundary"], true);
}
