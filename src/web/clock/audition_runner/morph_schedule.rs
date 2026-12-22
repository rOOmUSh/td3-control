//! Morph-aware host-audition schedule builder.
//!
//! Amount 0 rebuilds the straight schedule byte-and-offset equivalent
//! to `prepare_schedule_with_gate` and attaches stable event
//! identities. Amounts 1 through 99 use the rational warp builder in
//! `morph_intermediate`. Amount 100 projects the endpoint, converts it
//! to an ephemeral 12-active-step triplet pattern, and delegates MIDI
//! construction to the existing gate-aware triplet timeline builder.

use std::collections::BTreeMap;

use crate::error::Td3Error;
use crate::formats::mid::{build_timeline_with_lanes, StepLanes, ORDER_SLIDE_NOTE_OFF};
use crate::pattern::Pattern;
use crate::triplet_morph::{
    endpoint_as_ephemeral_pattern, normalize_source, plan_triplet_morph, MorphAmount, MorphEventId,
    MorphEventRole, TripletMorphPlan,
};

use super::morph_intermediate::{build_intermediate_schedule, IntermediateScheduleOptions};
use super::schedule::{
    audition_options, tick_offset_us_with_trim, untrimmed_tick_offset_us, AuditionSchedule,
    ScheduledMidi, AUDITION_PPQN,
};

/// Build the audition schedule for `pattern` at a morph `amount`.
///
/// The canonical pattern is never mutated: its `triplet` flag and BPM
/// are unchanged, and only the isolated ephemeral endpoint pattern has
/// `triplet = true`. Cycle period is exactly four beats for every
/// amount. Returns the schedule plus the deterministic plan used to
/// derive it.
#[cfg(test)]
pub(crate) fn prepare_morph_schedule(
    pattern: &Pattern,
    centibpm: u32,
    gate_percent: u32,
    amount: MorphAmount,
    channel: u8,
) -> Result<(AuditionSchedule, TripletMorphPlan), Td3Error> {
    prepare_morph_schedule_with_trim_ppb(
        pattern,
        centibpm,
        gate_percent,
        amount,
        channel,
        crate::clock_trim::trim_ppb(),
    )
}

#[cfg(test)]
pub(crate) fn prepare_morph_schedule_with_trim_ppb(
    pattern: &Pattern,
    centibpm: u32,
    gate_percent: u32,
    amount: MorphAmount,
    channel: u8,
    trim_ppb: i32,
) -> Result<(AuditionSchedule, TripletMorphPlan), Td3Error> {
    prepare_morph_schedule_with_lanes_at_trim(
        pattern,
        centibpm,
        gate_percent,
        StepLanes::default(),
        amount,
        channel,
        trim_ppb,
    )
}

/// `prepare_morph_schedule` with per-step lanes, indexed by source step.
/// At amount 0 every cell is its own source step. Between 1 and 99 the
/// warped builder moves each lane value with its cell and drops the
/// values of retired cells. At the endpoint the lanes are remapped onto
/// the derived cells through the same provenance the note events use.
pub(crate) fn prepare_morph_schedule_with_lanes(
    pattern: &Pattern,
    centibpm: u32,
    gate_percent: u32,
    lanes: StepLanes,
    amount: MorphAmount,
    channel: u8,
) -> Result<(AuditionSchedule, TripletMorphPlan), Td3Error> {
    prepare_morph_schedule_with_lanes_at_trim(
        pattern,
        centibpm,
        gate_percent,
        lanes,
        amount,
        channel,
        crate::clock_trim::trim_ppb(),
    )
}

fn prepare_morph_schedule_with_lanes_at_trim(
    pattern: &Pattern,
    centibpm: u32,
    gate_percent: u32,
    lanes: StepLanes,
    amount: MorphAmount,
    channel: u8,
    trim_ppb: i32,
) -> Result<(AuditionSchedule, TripletMorphPlan), Td3Error> {
    let phrase = normalize_source(pattern)?;
    let plan = plan_triplet_morph(pattern)?;

    if amount.is_zero() {
        let mut provenance = [None; 16];
        for (cell, slot) in provenance.iter_mut().enumerate().take(phrase.active_steps) {
            *slot = Some(cell as u8);
        }
        let schedule = schedule_with_provenance_ids(
            pattern,
            centibpm,
            gate_percent,
            lanes,
            channel,
            &provenance,
            trim_ppb,
        )?;
        return Ok((schedule, plan));
    }

    if amount.is_endpoint() {
        let derived = crate::triplet_morph::project_endpoint(pattern, &phrase, &plan)?;
        let ephemeral = endpoint_as_ephemeral_pattern(&derived)?;
        let mut provenance = [None; 16];
        for (slot, cell) in provenance.iter_mut().zip(derived.cells.iter()) {
            *slot = Some(cell.source_step as u8);
        }
        let schedule = schedule_with_provenance_ids(
            &ephemeral,
            centibpm,
            gate_percent,
            remap_lanes_to_cells(lanes, &provenance, gate_percent),
            channel,
            &provenance,
            trim_ppb,
        )?;
        return Ok((schedule, plan));
    }

    let schedule = build_intermediate_schedule(
        &phrase,
        &plan,
        lanes,
        IntermediateScheduleOptions {
            centibpm,
            gate_percent,
            amount,
            channel,
            trim_ppb,
        },
    )?;
    Ok((schedule, plan))
}

/// Re-index source-step lanes onto derived cells: cell `i` takes the
/// value of the source step that `provenance[i]` names. A cell with no
/// source keeps the pattern gate and the cutoff centre.
fn remap_lanes_to_cells(
    lanes: StepLanes,
    provenance: &[Option<u8>; 16],
    gate_percent: u32,
) -> StepLanes {
    let mut out = StepLanes::default();
    if let Some(gates) = lanes.gates {
        let mut cells = [gate_percent; 16];
        for (cell, source) in provenance.iter().enumerate() {
            if let Some(step) = source {
                cells[cell] = gates
                    .get(usize::from(*step))
                    .copied()
                    .unwrap_or(gate_percent);
            }
        }
        out.gates = Some(cells);
    }
    if let Some(cutoffs) = lanes.cutoffs {
        let mut cells = [64u8; 16];
        for (cell, source) in provenance.iter().enumerate() {
            if let Some(step) = source {
                cells[cell] = cutoffs.get(usize::from(*step)).copied().unwrap_or(64);
            }
        }
        out.cutoffs = Some(cells);
    }
    out
}

/// Rebuild the legacy timeline pipeline for `pattern` and attach a
/// stable `MorphEventId` to every channel-voice event. The event bytes,
/// offsets, and ordering are identical to
/// `prepare_schedule_with_gate` because the same timeline builder,
/// filter, stable sort key, and offset conversion are used.
///
/// `provenance` maps a cell index of `pattern` to the owning canonical
/// source step. Note Off identity follows the sounding pitch back to
/// the attack that started it, so equal-pitch connected slides resolve
/// to the first attack of the chain.
fn schedule_with_provenance_ids(
    pattern: &Pattern,
    centibpm: u32,
    gate_percent: u32,
    lanes: StepLanes,
    channel: u8,
    provenance: &[Option<u8>; 16],
    trim_ppb: i32,
) -> Result<AuditionSchedule, Td3Error> {
    let options = audition_options(centibpm, channel);
    let timeline = build_timeline_with_lanes(pattern, "audition", &options, gate_percent, lanes)?;

    let mut events: Vec<(u32, u8, Vec<u8>)> = timeline
        .into_iter()
        .filter(|ev| {
            matches!(
                ev.data.first().map(|b| b & 0xF0),
                Some(0x80) | Some(0x90) | Some(0xB0)
            )
        })
        .map(|ev| (ev.tick, ev.order, ev.data))
        .collect();
    events.sort_by_key(|(tick, order, _)| (*tick, *order));

    let divisor: u32 = if pattern.triplet { 3 } else { 4 };
    let step_ticks = AUDITION_PPQN as u32 / divisor;
    let pattern_ticks = (pattern.active_steps as u32).max(1) * step_ticks;
    let untrimmed_cycle_us = untrimmed_tick_offset_us(pattern_ticks, centibpm, AUDITION_PPQN);
    let cycle_period_exact = crate::clock_trim::corrected_micros_ppb(untrimmed_cycle_us, trim_ppb);
    let cycle_period_us = cycle_period_exact.micros();

    let mut sounding: BTreeMap<u8, u8> = BTreeMap::new();
    let mut scheduled: Vec<ScheduledMidi> = Vec::with_capacity(events.len());
    for (tick, order, bytes) in events {
        let event_id = event_identity(tick, order, &bytes, step_ticks, provenance, &mut sounding)?;
        scheduled.push(ScheduledMidi {
            offset_us: tick_offset_us_with_trim(tick, centibpm, AUDITION_PPQN, trim_ppb),
            bytes,
            event_id: Some(event_id),
        });
    }

    Ok(AuditionSchedule {
        events: scheduled,
        cycle_period_us,
        cycle_period_exact,
        channel,
    })
}

fn event_identity(
    tick: u32,
    order: u8,
    bytes: &[u8],
    step_ticks: u32,
    provenance: &[Option<u8>; 16],
    sounding: &mut BTreeMap<u8, u8>,
) -> Result<MorphEventId, Td3Error> {
    let (Some(&status), Some(&note)) = (bytes.first(), bytes.get(1)) else {
        return Err(Td3Error::Midi(
            "morph identity: truncated channel-voice event".to_string(),
        ));
    };
    let velocity = bytes.get(2).copied().unwrap_or(0);
    let is_note_on = (status & 0xF0) == 0x90 && velocity > 0;

    if (status & 0xF0) == 0xB0 {
        let cell = (tick / step_ticks.max(1)) as usize;
        let source_step = provenance.get(cell).copied().flatten().ok_or_else(|| {
            Td3Error::Midi(format!(
                "morph identity: control change in unmapped cell {}",
                cell
            ))
        })?;
        return Ok(MorphEventId {
            source_step,
            role: MorphEventRole::ControlChange,
        });
    }

    if is_note_on {
        let cell = (tick / step_ticks.max(1)) as usize;
        let source_step = provenance.get(cell).copied().flatten().ok_or_else(|| {
            Td3Error::Midi(format!("morph identity: note on in unmapped cell {}", cell))
        })?;
        sounding.insert(note, source_step);
        return Ok(MorphEventId {
            source_step,
            role: MorphEventRole::NoteOn,
        });
    }

    let source_step = sounding.remove(&note).ok_or_else(|| {
        Td3Error::Midi(format!(
            "morph identity: note off for pitch {} with no sounding owner",
            note
        ))
    })?;
    let role = if order == ORDER_SLIDE_NOTE_OFF {
        MorphEventRole::SlideTailNoteOff
    } else {
        MorphEventRole::NoteOff
    };
    Ok(MorphEventId { source_step, role })
}
