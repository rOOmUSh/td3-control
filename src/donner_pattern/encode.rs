use super::image::{B1Cell, B1Image, FLAG_ACCENT, FLAG_REST, FLAG_SLIDE, STEP_COUNT};
use crate::donner_protocol::DonnerError;
use crate::pattern::Pattern;
use crate::step::{Slide, Step, Time};

/// Gate value written for an ordinary sounding cell. Matches the value the
/// Donner Control Center stores for a default note.
pub const DEFAULT_GATE_VALUE: u8 = 4;
/// Gate value written for the last cell of a tie group. Matches the value
/// the Donner Control Center stores for a tied note end.
pub const TIE_TERMINAL_GATE_VALUE: u8 = 6;
/// Gate value written for a rest cell.
const REST_GATE_VALUE: u8 = 0;
/// Note byte carried by a rest before any sounding note exists.
const SILENT_NOTE: u8 = 36;
/// MIDI pitch of note index 0 at transpose Down: the same base the host
/// note path uses for this pattern model.
const MIDI_BASE_PITCH: u8 = 24;

/// Convert an application pattern to a B1 memory image.
///
/// Rules, applied within the active range:
/// - Normal cell: the pitch from the common pitch model, gate
///   `DEFAULT_GATE_VALUE`, accent flag from the step.
/// - Tie cells following a Normal cell extend it: every cell in the group
///   carries the same pitch; cells before the last carry the slide flag
///   (slide into the same pitch is the B1 tie); the last carries
///   `TIE_TERMINAL_GATE_VALUE`.
/// - The step slide flag is written on the last cell of its group.
/// - Rest, TieRest, and a Tie that does not follow a sounding group become
///   rest cells (rest flag, gate 0) carrying the previous pitch.
///
/// Cells beyond the active range are encoded one by one with the same
/// per-cell rule and no group logic.
/// Ratchet nibble and ratchet flag are always 0. `tempo` is stored as
/// given; transpose and reserved are 0. `pattern.triplet` is not
/// representable in the image and is ignored here.
pub fn pattern_to_image(pattern: &Pattern, tempo: u8) -> Result<B1Image, DonnerError> {
    pattern
        .validate()
        .map_err(|err| DonnerError::UnsupportedStep {
            step: 0,
            reason: err.to_string(),
        })?;
    let active = pattern.active_steps as usize;
    let mut cells = [B1Cell::default(); STEP_COUNT];
    let mut carried_note = SILENT_NOTE;
    let mut index = 0;

    while index < STEP_COUNT {
        let step = &pattern.step[index];
        let in_active = index < active;
        match step.time {
            Time::Normal => {
                let note = midi_pitch(step);
                let group_end = if in_active {
                    tie_group_end(pattern, index, active)
                } else {
                    index
                };
                for (offset, cell) in cells[index..=group_end].iter_mut().enumerate() {
                    let is_first = offset == 0;
                    let is_last = index + offset == group_end;
                    let mut flags = 0;
                    if is_first && step.accent.enabled() {
                        flags |= FLAG_ACCENT;
                    }
                    if !is_last || step.slide == Slide::On {
                        flags |= FLAG_SLIDE;
                    }
                    let value = if is_last && group_end > index {
                        TIE_TERMINAL_GATE_VALUE
                    } else {
                        DEFAULT_GATE_VALUE
                    };
                    *cell = B1Cell::new(note, value, 0, flags)?;
                }
                carried_note = note;
                index = group_end + 1;
            }
            Time::Tie | Time::Rest | Time::TieRest => {
                cells[index] = B1Cell::new(carried_note, REST_GATE_VALUE, 0, FLAG_REST)?;
                index += 1;
            }
        }
    }

    let seq_length = pattern.active_steps - 1;
    Ok(B1Image {
        cells,
        tempo: tempo & 0x7F,
        transpose: 0,
        seq_length,
        reserved: 0,
    })
}

/// MIDI pitch of a step in the common pitch model: base 24, plus the note
/// index, plus 0, 12, or 24 for transpose Down, Normal, Up. Range 24..=60.
pub(super) fn midi_pitch(step: &Step) -> u8 {
    MIDI_BASE_PITCH + step.note + step.transpose.pitch_base_offset()
}

fn tie_group_end(pattern: &Pattern, start: usize, active: usize) -> usize {
    let mut end = start;
    while end + 1 < active && pattern.step[end + 1].time == Time::Tie {
        end += 1;
    }
    end
}
