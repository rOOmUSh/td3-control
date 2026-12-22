use crate::donner_pattern::{
    image_to_pattern, pattern_to_image, B1Cell, B1Image, DEFAULT_GATE_VALUE, FLAG_ACCENT,
    FLAG_RATCHET, FLAG_REST, FLAG_SLIDE, STEP_COUNT, TIE_TERMINAL_GATE_VALUE,
};
use crate::donner_protocol::DonnerError;
use crate::pattern::Pattern;
use crate::step::{Accent, Slide, Step, Time, Transpose};

fn note(index: u8, transpose: Transpose) -> Step {
    Step::new(index, transpose, Accent::Off, Slide::Off, Time::Normal)
}

fn timed(time: Time) -> Step {
    Step::new(0, Transpose::Normal, Accent::Off, Slide::Off, time)
}

fn pattern(active: u8, steps: [Step; 16]) -> Pattern {
    Pattern::new(false, active, steps).expect("test pattern is valid")
}

fn all_normal() -> [Step; 16] {
    let mut steps = [Step::default(); 16];
    for (i, step) in steps.iter_mut().enumerate() {
        *step = note((i % 13) as u8, Transpose::Normal);
    }
    steps
}

#[test]
fn normal_steps_encode_pitch_gate_and_length() {
    let image = pattern_to_image(&pattern(16, all_normal()), 0x78).unwrap();
    assert_eq!(image.seq_length, 15);
    assert_eq!(image.tempo, 0x78);
    assert_eq!(image.transpose, 0);
    assert_eq!(image.reserved, 0);
    for (i, cell) in image.cells.iter().enumerate() {
        assert_eq!(cell.note, 36 + (i % 13) as u8);
        assert_eq!(cell.value, DEFAULT_GATE_VALUE);
        assert_eq!(cell.ratchet, 0);
        assert_eq!(cell.flags, 0);
    }
}

#[test]
fn pitch_edges_follow_common_pitch_model() {
    let mut steps = [Step::default(); 16];
    steps[0] = note(0, Transpose::Down);
    steps[1] = note(11, Transpose::Down);
    steps[2] = note(0, Transpose::Normal);
    steps[3] = note(12, Transpose::Normal);
    steps[4] = note(0, Transpose::Up);
    steps[5] = note(12, Transpose::Up);
    let image = pattern_to_image(&pattern(6, steps), 0).unwrap();
    assert_eq!(image.cells[0].note, 24);
    assert_eq!(image.cells[1].note, 35);
    assert_eq!(image.cells[2].note, 36);
    assert_eq!(image.cells[3].note, 48);
    assert_eq!(image.cells[4].note, 48);
    assert_eq!(image.cells[5].note, 60);
}

#[test]
fn active_length_boundaries() {
    for active in [1_u8, 4, 15, 16] {
        let image = pattern_to_image(&pattern(active, all_normal()), 0).unwrap();
        assert_eq!(image.seq_length, active - 1);
        let back = image_to_pattern(&image).unwrap();
        assert_eq!(back.active_steps, active);
    }
}

#[test]
fn accent_and_slide_flags() {
    let mut steps = all_normal();
    steps[0].accent = Accent::On;
    steps[1].slide = Slide::On;
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    assert_eq!(image.cells[0].flags, FLAG_ACCENT);
    assert_eq!(image.cells[1].flags, FLAG_SLIDE);
    assert_eq!(image.cells[2].flags, 0);
    let back = image_to_pattern(&image).unwrap();
    assert_eq!(back.step[0].accent, Accent::On);
    assert_eq!(back.step[1].slide, Slide::On);
    assert_eq!(back.step[2].slide, Slide::Off);
}

#[test]
fn tie_group_encodes_as_slide_chain_with_terminal_gate() {
    let mut steps = all_normal();
    steps[4] = note(7, Transpose::Normal);
    steps[4].accent = Accent::On;
    steps[5] = timed(Time::Tie);
    steps[6] = timed(Time::Tie);
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    assert_eq!(image.cells[4].note, 43);
    assert_eq!(image.cells[4].flags, FLAG_ACCENT | FLAG_SLIDE);
    assert_eq!(image.cells[4].value, DEFAULT_GATE_VALUE);
    assert_eq!(image.cells[5].note, 43);
    assert_eq!(image.cells[5].flags, FLAG_SLIDE);
    assert_eq!(image.cells[6].note, 43);
    assert_eq!(image.cells[6].flags, 0);
    assert_eq!(image.cells[6].value, TIE_TERMINAL_GATE_VALUE);
    assert_eq!(image.cells[7].flags, 0);

    let back = image_to_pattern(&image).unwrap();
    assert_eq!(back.step[4].time, Time::Normal);
    assert_eq!(back.step[4].accent, Accent::On);
    assert_eq!(back.step[4].slide, Slide::Off);
    assert_eq!(back.step[5].time, Time::Tie);
    assert_eq!(back.step[6].time, Time::Tie);
    assert_eq!(back.step[7].time, Time::Normal);
}

#[test]
fn slide_on_tied_group_lands_on_last_cell() {
    let mut steps = all_normal();
    steps[0].slide = Slide::On;
    steps[1] = timed(Time::Tie);
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    assert_eq!(image.cells[0].flags, FLAG_SLIDE);
    assert_eq!(image.cells[1].flags, FLAG_SLIDE);
    let back = image_to_pattern(&image).unwrap();
    assert_eq!(back.step[0].slide, Slide::On);
    assert_eq!(back.step[1].time, Time::Tie);
}

#[test]
fn tie_group_at_end_of_active_range_stops_at_wrap() {
    let mut steps = all_normal();
    steps[15] = timed(Time::Tie);
    steps[0] = timed(Time::Tie);
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    assert_eq!(image.cells[14].flags, FLAG_SLIDE);
    assert_eq!(image.cells[15].value, TIE_TERMINAL_GATE_VALUE);
    assert_eq!(image.cells[15].flags, 0);
    assert_eq!(image.cells[0].flags, FLAG_REST);
    assert_eq!(image.cells[0].value, 0);
}

#[test]
fn tie_does_not_extend_past_active_length() {
    let mut steps = all_normal();
    steps[4] = timed(Time::Tie);
    let image = pattern_to_image(&pattern(4, steps), 0).unwrap();
    assert_eq!(image.cells[3].flags, 0);
    assert_eq!(image.cells[3].value, DEFAULT_GATE_VALUE);
    assert_eq!(image.cells[4].flags, FLAG_REST);
}

#[test]
fn rests_tie_rests_and_orphan_ties_become_rest_cells() {
    let mut steps = all_normal();
    steps[2] = timed(Time::Rest);
    steps[3] = timed(Time::TieRest);
    steps[4] = timed(Time::Tie);
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    for i in 2..=4 {
        assert_eq!(image.cells[i].flags, FLAG_REST, "cell {i}");
        assert_eq!(image.cells[i].value, 0, "cell {i}");
        assert_eq!(image.cells[i].note, 37, "cell {i} carries prior pitch");
    }
    let back = image_to_pattern(&image).unwrap();
    for i in 2..=4 {
        assert_eq!(back.step[i].time, Time::Rest);
    }
}

#[test]
fn leading_rest_carries_a_valid_silent_pitch() {
    let mut steps = all_normal();
    steps[0] = timed(Time::Rest);
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    assert_eq!(image.cells[0].flags, FLAG_REST);
    assert!(image.cells[0].note <= 127);
    assert!(image_to_pattern(&image).is_ok());
}

#[test]
fn inactive_cells_are_encoded_without_group_logic() {
    let mut steps = all_normal();
    steps[12] = timed(Time::Tie);
    steps[13].accent = Accent::On;
    let image = pattern_to_image(&pattern(8, steps), 0).unwrap();
    assert_eq!(image.seq_length, 7);
    assert_eq!(image.cells[12].flags, FLAG_REST);
    assert_eq!(image.cells[13].flags, FLAG_ACCENT);
    assert_eq!(image.cells[13].note, 36);
}

#[test]
fn triplet_flag_is_not_stored_in_the_image() {
    let straight = pattern_to_image(&Pattern::new(false, 12, all_normal()).unwrap(), 0).unwrap();
    let triplet = pattern_to_image(&Pattern::new(true, 12, all_normal()).unwrap(), 0).unwrap();
    assert_eq!(straight, triplet);
    assert!(!image_to_pattern(&triplet).unwrap().triplet);
}

#[test]
fn new_images_never_carry_ratchet() {
    let mut steps = all_normal();
    steps[3] = timed(Time::Tie);
    steps[5] = timed(Time::Rest);
    steps[6].slide = Slide::On;
    let image = pattern_to_image(&pattern(16, steps), 0).unwrap();
    for cell in &image.cells {
        assert_eq!(cell.ratchet, 0);
        assert_eq!(cell.flags & FLAG_RATCHET, 0);
    }
}

#[test]
fn tempo_byte_is_masked_to_seven_bits() {
    let image = pattern_to_image(&pattern(16, all_normal()), 0xFF).unwrap();
    assert_eq!(image.tempo, 0x7F);
}

#[test]
fn semantic_round_trip_preserves_supported_subset() {
    let mut steps = all_normal();
    steps[0].accent = Accent::On;
    steps[1] = timed(Time::Tie);
    steps[2] = timed(Time::Rest);
    steps[3] = note(5, Transpose::Up);
    steps[3].slide = Slide::On;
    steps[4] = note(2, Transpose::Down);
    steps[5] = timed(Time::Tie);
    steps[6] = timed(Time::Tie);
    steps[7] = timed(Time::Rest);
    steps[8] = note(12, Transpose::Up);
    steps[8].accent = Accent::On;
    steps[8].slide = Slide::On;
    steps[9] = note(12, Transpose::Up);
    let source = pattern(12, steps);
    let image = pattern_to_image(&source, 0x60).unwrap();
    let back = image_to_pattern(&image).unwrap();
    assert_eq!(back.active_steps, 12);
    for i in (0..12).filter(|i| *i != 9) {
        let expect_time = match steps[i].time {
            Time::TieRest => Time::Rest,
            other => other,
        };
        assert_eq!(back.step[i].time, expect_time, "time at step {i}");
        if steps[i].time == Time::Normal {
            assert_eq!(back.step[i].note, steps[i].note, "note at step {i}");
            assert_eq!(
                back.step[i].transpose, steps[i].transpose,
                "transpose at step {i}"
            );
            assert_eq!(back.step[i].accent, steps[i].accent, "accent at step {i}");
            if i != 8 {
                assert_eq!(back.step[i].slide, steps[i].slide, "slide at step {i}");
            }
        }
    }
    // Slide into the same pitch is indistinguishable from a tie in memory.
    assert_eq!(back.step[9].time, Time::Tie);
}

fn image_from(cells: [B1Cell; STEP_COUNT], seq_length: u8) -> B1Image {
    B1Image {
        cells,
        tempo: 0x78,
        transpose: 0,
        seq_length,
        reserved: 0,
    }
}

fn plain_cells() -> [B1Cell; STEP_COUNT] {
    let mut cells = [B1Cell::default(); STEP_COUNT];
    for (i, cell) in cells.iter_mut().enumerate() {
        *cell = B1Cell::new(36 + i as u8, 4, 0, 0).unwrap();
    }
    cells
}

#[test]
fn decode_rejects_ratchet_cells() {
    let mut cells = plain_cells();
    cells[2].flags = FLAG_RATCHET;
    let err = image_to_pattern(&image_from(cells, 15)).unwrap_err();
    assert!(matches!(err, DonnerError::UnsupportedStep { step: 3, .. }));

    let mut cells = plain_cells();
    cells[5].ratchet = 2;
    let err = image_to_pattern(&image_from(cells, 15)).unwrap_err();
    assert!(matches!(err, DonnerError::UnsupportedStep { step: 6, .. }));
}

#[test]
fn decode_rejects_unknown_flags_and_unverified_gates() {
    let mut cells = plain_cells();
    cells[0].flags = 0x10;
    assert!(matches!(
        image_to_pattern(&image_from(cells, 15)),
        Err(DonnerError::UnsupportedStep { step: 1, .. })
    ));
    let mut cells = plain_cells();
    cells[7].value = 9;
    assert!(matches!(
        image_to_pattern(&image_from(cells, 15)),
        Err(DonnerError::UnsupportedStep { step: 8, .. })
    ));
}

#[test]
fn decode_rejects_pitch_outside_editable_range() {
    let mut cells = plain_cells();
    cells[0].note = 23;
    assert!(matches!(
        image_to_pattern(&image_from(cells, 15)),
        Err(DonnerError::UnsupportedStep { step: 1, .. })
    ));
    let mut cells = plain_cells();
    cells[1].note = 61;
    assert!(matches!(
        image_to_pattern(&image_from(cells, 15)),
        Err(DonnerError::UnsupportedStep { step: 2, .. })
    ));
    let mut cells = plain_cells();
    cells[1].note = 61;
    cells[1].flags = FLAG_REST;
    cells[1].value = 0;
    assert!(image_to_pattern(&image_from(cells, 15)).is_ok());
}

#[test]
fn decode_rejects_seq_length_beyond_16() {
    let err = image_to_pattern(&image_from(plain_cells(), 16)).unwrap_err();
    assert_eq!(err, DonnerError::InvalidActiveSteps { value: 17 });
}

#[test]
fn decode_treats_gate_zero_as_rest_and_reads_slide_chain_as_tie() {
    let mut cells = plain_cells();
    cells[0].value = 0;
    cells[3].flags = FLAG_SLIDE;
    cells[4].note = cells[3].note;
    cells[4].value = 6;
    cells[4].flags = FLAG_ACCENT;
    let back = image_to_pattern(&image_from(cells, 15)).unwrap();
    assert_eq!(back.step[0].time, Time::Rest);
    assert_eq!(back.step[3].time, Time::Normal);
    assert_eq!(back.step[3].accent, Accent::On);
    assert_eq!(back.step[3].slide, Slide::Off);
    assert_eq!(back.step[4].time, Time::Tie);
}

#[test]
fn decode_slide_into_different_pitch_is_a_slide_not_a_tie() {
    let mut cells = plain_cells();
    cells[3].flags = FLAG_SLIDE;
    let back = image_to_pattern(&image_from(cells, 15)).unwrap();
    assert_eq!(back.step[3].slide, Slide::On);
    assert_eq!(back.step[4].time, Time::Normal);
}

#[test]
fn upper_c_collapses_onto_the_same_pitch_at_the_next_transpose() {
    // The image stores only the MIDI pitch. C^ at Down (36) and C at
    // Normal (36) are one byte, as are C^ at Normal and C at Up (48).
    // Decode returns the lower note index; C^ at Up (60) is unique.
    let mut steps = [Step::default(); 16];
    steps[0] = note(12, Transpose::Down);
    steps[1] = note(12, Transpose::Normal);
    steps[2] = note(12, Transpose::Up);
    let image = pattern_to_image(&pattern(3, steps), 0).unwrap();
    assert_eq!(image.cells[0].note, 36);
    assert_eq!(image.cells[1].note, 48);
    assert_eq!(image.cells[2].note, 60);
    let back = image_to_pattern(&image).unwrap();
    assert_eq!(
        (back.step[0].note, back.step[0].transpose),
        (0, Transpose::Normal)
    );
    assert_eq!(
        (back.step[1].note, back.step[1].transpose),
        (0, Transpose::Up)
    );
    assert_eq!(
        (back.step[2].note, back.step[2].transpose),
        (12, Transpose::Up)
    );
}
