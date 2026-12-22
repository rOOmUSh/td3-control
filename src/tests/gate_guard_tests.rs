//! The retrigger gap the audition gate reserves before the next step.
//!
//! A TD-3 will not retrigger its envelope until its gate has been low
//! for roughly 22 ms. When the schedule placed an ordinary Note Off on
//! the same offset as the following Note On, the device withheld that
//! Note On until the interval had passed, so every step attacked late by
//! the same amount while the pattern kept its length. The audition gate
//! is now capped so the Note Off always clears `MIN_NOTE_GAP_US` before
//! the next step boundary.
//!
//! The cap is wall clock, not a percentage: the same interval is a
//! larger share of a step at a faster tempo.

use crate::formats::mid::{
    build_timeline, build_timeline_with_gate, build_timeline_with_lanes, MidiExportOptions,
    MidiSlideMode, StepLanes, MIN_NOTE_GAP_US,
};
use crate::pattern::Pattern;
use crate::step::{Accent, Slide, Step, Time, Transpose};
use crate::web::clock::{prepare_schedule, prepare_schedule_with_gate};

const CHANNEL: u8 = 1;
const PPQN: u16 = 480;

fn options(bpm: u32) -> MidiExportOptions {
    MidiExportOptions {
        bpm,
        ppqn: PPQN,
        channel: CHANNEL,
        octave_offset: 0,
        accent_velocity: 110,
        normal_velocity: 78,
        slide_mode: MidiSlideMode::Td3,
        loop_count: 1,
    }
}

fn normal_c() -> Step {
    Step::new(0, Transpose::Normal, Accent::Off, Slide::Off, Time::Normal)
}

fn uniform_pattern(active_steps: u8, triplet: bool) -> Pattern {
    Pattern::new(triplet, active_steps, [normal_c(); 16]).expect("valid test pattern")
}

/// Microseconds per tick at `bpm` and the fixed test PPQN.
fn tick_us(bpm: u32) -> f64 {
    60_000_000.0 / (f64::from(bpm) * f64::from(PPQN))
}

/// Note Off ticks of `timeline`, in schedule order.
fn note_off_ticks(timeline: &[crate::formats::mid::TimedMidiEvent]) -> Vec<u32> {
    timeline
        .iter()
        .filter(|ev| ev.data.first().map(|b| b & 0xF0) == Some(0x80))
        .map(|ev| ev.tick)
        .collect()
}

/// Note On ticks of `timeline`, in schedule order.
fn note_on_ticks(timeline: &[crate::formats::mid::TimedMidiEvent]) -> Vec<u32> {
    timeline
        .iter()
        .filter(|ev| ev.data.first().map(|b| b & 0xF0) == Some(0x90))
        .map(|ev| ev.tick)
        .collect()
}

#[test]
fn full_gate_clears_the_retrigger_interval_before_the_next_step() {
    for bpm in [40, 80, 120, 180, 240, 300] {
        for triplet in [false, true] {
            let pattern = uniform_pattern(4, triplet);
            let timeline = build_timeline_with_gate(&pattern, "t", &options(bpm), 100).unwrap();
            let step_ticks = u32::from(PPQN) / if triplet { 3 } else { 4 };

            let offs = note_off_ticks(&timeline);
            let ons = note_on_ticks(&timeline);
            assert_eq!(offs.len(), 4);
            assert_eq!(ons.len(), 4);

            for (i, off) in offs.iter().enumerate() {
                let next_step_tick = (i as u32 + 1) * step_ticks;
                let gap_us = f64::from(next_step_tick - off) * tick_us(bpm);
                assert!(
                    gap_us >= f64::from(MIN_NOTE_GAP_US),
                    "bpm {} triplet {} step {}: gap {:.0} us is under the {} us interval",
                    bpm,
                    triplet,
                    i,
                    gap_us,
                    MIN_NOTE_GAP_US
                );
            }
        }
    }
}

#[test]
fn note_on_ticks_are_the_same_at_every_gate() {
    let pattern = uniform_pattern(8, false);
    let baseline =
        note_on_ticks(&build_timeline_with_gate(&pattern, "t", &options(120), 1).unwrap());

    for gate in [10, 25, 50, 75, 80, 90, 95, 99, 100] {
        let timeline = build_timeline_with_gate(&pattern, "t", &options(120), gate).unwrap();
        assert_eq!(
            note_on_ticks(&timeline),
            baseline,
            "gate {} moved a Note On",
            gate
        );
    }
}

#[test]
fn the_ceiling_is_wall_clock_so_it_costs_more_of_a_step_when_faster() {
    let pattern = uniform_pattern(2, false);
    // 120 straight ticks per step. The interval is 25 ms, so it spans
    // 16 ticks at 80 BPM and 36 at 180.
    let cases = [(80u32, 104u32), (120, 96), (180, 84), (300, 60)];

    for (bpm, expected_ceiling_ticks) in cases {
        let timeline = build_timeline_with_gate(&pattern, "t", &options(bpm), 100).unwrap();
        assert_eq!(
            note_off_ticks(&timeline)[0],
            expected_ceiling_ticks,
            "bpm {}",
            bpm
        );
    }
}

#[test]
fn a_gate_under_the_ceiling_is_left_alone() {
    let pattern = uniform_pattern(2, false);
    // At 120 BPM the ceiling is 96 of 120 ticks, so anything at or below
    // 80 percent must keep its exact unrounded position.
    for (gate, expected_ticks) in [(1u32, 1u32), (25, 30), (50, 60), (75, 90), (80, 96)] {
        let timeline = build_timeline_with_gate(&pattern, "t", &options(120), gate).unwrap();
        assert_eq!(
            note_off_ticks(&timeline)[0],
            expected_ticks,
            "gate {}",
            gate
        );
    }
}

#[test]
fn a_step_shorter_than_the_interval_still_sounds_a_note() {
    // 300 BPM triplet is the shortest step the app accepts, and the
    // interval is well inside it. The guard must never produce a
    // zero-length or inverted note.
    let pattern = uniform_pattern(4, true);
    let timeline = build_timeline_with_gate(&pattern, "t", &options(300), 100).unwrap();
    let offs = note_off_ticks(&timeline);
    let ons = note_on_ticks(&timeline);

    assert_eq!(offs.len(), ons.len());
    for (on, off) in ons.iter().zip(offs.iter()) {
        assert!(off > on, "note off {} must follow note on {}", off, on);
    }
}

#[test]
fn per_step_lane_gates_are_capped_too() {
    let pattern = uniform_pattern(4, false);
    let mut gates = [50u32; 16];
    gates[0] = 100;
    gates[1] = 99;
    gates[2] = 80;
    gates[3] = 20;
    let lanes = StepLanes {
        gates: Some(gates),
        cutoffs: None,
    };
    let timeline = build_timeline_with_lanes(&pattern, "t", &options(120), 50, lanes).unwrap();

    // Ceiling is 96 ticks. Steps 0 and 1 are held to it, step 2 asks for
    // exactly the ceiling, step 3 is far below it.
    assert_eq!(note_off_ticks(&timeline), vec![96, 216, 336, 384]);
}

#[test]
fn the_last_step_releases_before_the_cycle_repeats() {
    let pattern = uniform_pattern(16, false);
    let schedule = prepare_schedule_with_gate(&pattern, 12_000, 100, CHANNEL).unwrap();
    let last_off = schedule
        .events
        .iter()
        .filter(|ev| ev.bytes[0] & 0xF0 == 0x80)
        .map(|ev| ev.offset_us)
        .max()
        .expect("pattern has note offs");

    assert!(
        last_off < schedule.cycle_period_us,
        "last note off at {} must precede the cycle period {}",
        last_off,
        schedule.cycle_period_us
    );
    assert!(
        schedule.cycle_period_us - last_off >= u64::from(MIN_NOTE_GAP_US),
        "the wrap to step zero must clear the retrigger interval"
    );
}

#[test]
fn schedule_events_stay_ordered_by_offset() {
    let pattern = uniform_pattern(16, false);
    for gate in [1, 50, 100] {
        let schedule = prepare_schedule_with_gate(&pattern, 12_000, gate, CHANNEL).unwrap();
        assert!(
            schedule
                .events
                .windows(2)
                .all(|w| w[0].offset_us <= w[1].offset_us),
            "gate {} produced out-of-order events",
            gate
        );
    }
}

#[test]
fn midi_export_keeps_its_uncapped_half_step_gate() {
    // The exported file drives a host, not the device, so the legacy
    // gate must not move. At 300 BPM a half step is 25 ms, the interval
    // itself, which is the tightest the export path can ever be.
    for bpm in [40, 120, 300] {
        for triplet in [false, true] {
            let pattern = uniform_pattern(4, triplet);
            let timeline = build_timeline(&pattern, "t", &options(bpm)).unwrap();
            let step_ticks = u32::from(PPQN) / if triplet { 3 } else { 4 };
            assert_eq!(
                note_off_ticks(&timeline)[0],
                step_ticks / 2,
                "bpm {} triplet {}",
                bpm,
                triplet
            );
        }
    }
}

#[test]
fn the_gate_50_audition_shortcut_never_undercuts_the_interval() {
    // `prepare_schedule_with_gate` routes gate 50 to the legacy timeline.
    // That path is uncapped, so it has to be shown that a half step is
    // never shorter than the interval at any accepted tempo.
    for centibpm in [2_000u32, 12_000, 18_000, 30_000] {
        for triplet in [false, true] {
            let pattern = uniform_pattern(4, triplet);
            let gated = prepare_schedule_with_gate(&pattern, centibpm, 50, CHANNEL).unwrap();
            let legacy = prepare_schedule(&pattern, centibpm, CHANNEL).unwrap();
            assert_eq!(gated, legacy, "centibpm {} triplet {}", centibpm, triplet);

            let step_us = if triplet {
                60_000_000u64 * 100 / (u64::from(centibpm) * 3)
            } else {
                60_000_000u64 * 100 / (u64::from(centibpm) * 4)
            };
            let first_off = gated
                .events
                .iter()
                .find(|ev| ev.bytes[0] & 0xF0 == 0x80)
                .expect("a note off")
                .offset_us;
            assert!(
                step_us - first_off >= u64::from(MIN_NOTE_GAP_US),
                "centibpm {} triplet {}: half-step gap {} is under {}",
                centibpm,
                triplet,
                step_us - first_off,
                MIN_NOTE_GAP_US
            );
        }
    }
}

#[test]
fn slide_timing_is_untouched_by_the_guard() {
    // A slide is deliberately legato: the next Note On overlaps the held
    // note by an eighth of a step and the device glides instead of
    // retriggering, so no gate-low interval applies.
    let mut steps = [normal_c(); 16];
    steps[0] = Step::new(0, Transpose::Normal, Accent::On, Slide::On, Time::Normal);
    steps[1] = Step::new(4, Transpose::Normal, Accent::Off, Slide::Off, Time::Normal);
    let pattern = Pattern::new(false, 2, steps).unwrap();

    for gate in [25, 50, 100] {
        let timeline = build_timeline_with_gate(&pattern, "t", &options(120), gate).unwrap();
        let slide_off = timeline
            .iter()
            .filter(|ev| ev.data.first().map(|b| b & 0xF0) == Some(0x80))
            .map(|ev| ev.tick)
            .min()
            .expect("a note off");
        // Step ticks 120, so the connected slide releases the old note at
        // 120 + 120/8 regardless of gate.
        assert_eq!(slide_off, 135, "gate {}", gate);
    }
}
