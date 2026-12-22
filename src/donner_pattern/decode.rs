use super::image::{
    B1Cell, B1Image, FLAG_ACCENT, FLAG_KNOWN, FLAG_RATCHET, FLAG_REST, FLAG_SLIDE, STEP_COUNT,
};
use crate::donner_protocol::DonnerError;
use crate::pattern::Pattern;
use crate::step::{Accent, Slide, Step, Time, Transpose};

/// Lowest MIDI pitch the pattern model represents (note 0, transpose Down).
const MIDI_BASE_PITCH: u8 = 24;
/// Highest MIDI pitch the pattern model represents (note 12, transpose Up).
const MIDI_TOP_PITCH: u8 = 60;
/// Highest gate value verified as a sounding note.
const MAX_VERIFIED_GATE: u8 = 8;

/// Convert a B1 memory image to an application pattern.
///
/// Rules, applied to every cell:
/// - a cell with the rest flag or gate 0 is a Rest
/// - a cell with the ratchet flag or a non-zero ratchet nibble is rejected
/// - a cell with a flag outside `FLAG_KNOWN` is rejected
/// - a sounding cell with gate 9..=15 is rejected
/// - a sounding cell whose previous cell sounds, carries the slide flag,
///   and has the same pitch is a Tie
/// - any other sounding cell is Normal; its pitch must lie in 24..=60
/// - the accent flag on a Normal cell sets Accent; on a Tie cell it is
///   folded into the group's Normal cell
/// - the slide flag on the last cell of a group sets Slide on the group's
///   Normal cell
///
/// The result has `triplet = false`; the image carries no such flag.
pub fn image_to_pattern(image: &B1Image) -> Result<Pattern, DonnerError> {
    let active_steps = image.active_steps()?;
    let mut steps = [Step::default(); STEP_COUNT];
    let mut group_start: Option<usize> = None;
    let mut carried: Option<(u8, Transpose)> = None;

    for (index, cell) in image.cells.iter().enumerate() {
        validate_cell(index, cell)?;
        let sounding = !cell.has(FLAG_REST) && cell.value != 0;
        if !sounding {
            let (note, transpose) = carried.unwrap_or((0, Transpose::Normal));
            steps[index] = Step::new(note, transpose, Accent::Off, Slide::Off, Time::Rest);
            group_start = None;
            continue;
        }

        let continues = group_start.is_some_and(|start| {
            let previous = &image.cells[index - 1];
            previous.has(FLAG_SLIDE) && previous.note == cell.note && start < index
        });
        if continues {
            let start = group_start.unwrap_or(index);
            let (note, transpose) = (steps[start].note, steps[start].transpose);
            steps[index] = Step::new(note, transpose, Accent::Off, Slide::Off, Time::Tie);
            if cell.has(FLAG_ACCENT) {
                steps[start].accent = Accent::On;
            }
            steps[start].slide = Slide::from_enabled(cell.has(FLAG_SLIDE));
            continue;
        }

        let (note, transpose) = pitch_to_step(index, cell.note)?;
        steps[index] = Step::new(
            note,
            transpose,
            Accent::from_enabled(cell.has(FLAG_ACCENT)),
            Slide::from_enabled(cell.has(FLAG_SLIDE)),
            Time::Normal,
        );
        carried = Some((note, transpose));
        group_start = Some(index);
    }

    Pattern::new(false, active_steps, steps).map_err(|err| DonnerError::UnsupportedStep {
        step: 0,
        reason: err.to_string(),
    })
}

fn validate_cell(index: usize, cell: &B1Cell) -> Result<(), DonnerError> {
    let step = index + 1;
    if cell.has(FLAG_RATCHET) || cell.ratchet != 0 {
        return Err(DonnerError::UnsupportedStep {
            step,
            reason: "ratchet is not supported by the editable pattern model".to_owned(),
        });
    }
    let unknown = cell.flags & !FLAG_KNOWN;
    if unknown != 0 {
        return Err(DonnerError::UnsupportedStep {
            step,
            reason: format!("unknown flag bits 0x{unknown:02x}"),
        });
    }
    let sounding = !cell.has(FLAG_REST) && cell.value != 0;
    if sounding && cell.value > MAX_VERIFIED_GATE {
        return Err(DonnerError::UnsupportedStep {
            step,
            reason: format!(
                "gate value {} is outside the verified range 1..=8",
                cell.value
            ),
        });
    }
    Ok(())
}

fn pitch_to_step(index: usize, midi: u8) -> Result<(u8, Transpose), DonnerError> {
    if !(MIDI_BASE_PITCH..=MIDI_TOP_PITCH).contains(&midi) {
        return Err(DonnerError::UnsupportedStep {
            step: index + 1,
            reason: format!(
                "MIDI note {} is outside the editable range {}..={}",
                midi, MIDI_BASE_PITCH, MIDI_TOP_PITCH
            ),
        });
    }
    let relative = midi - MIDI_BASE_PITCH;
    Ok(if relative < 12 {
        (relative, Transpose::Down)
    } else if relative < 24 {
        (relative - 12, Transpose::Normal)
    } else if relative < 36 {
        (relative - 24, Transpose::Up)
    } else {
        (12, Transpose::Up)
    })
}
