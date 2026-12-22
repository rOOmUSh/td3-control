use super::*;
use crate::device_protocol::DeviceFamily;

/// Scratch target for the configured family. The TD-3 tuple fields are
/// always present so older clients keep working; `device_family`,
/// `b1_slot`, and `label` describe the target actually in use.
pub async fn scratch_pattern(State(state): State<MidiState>) -> Json<ScratchPatternResponse> {
    let s = &state.scratch;
    let side = if s.side == 0 { "A" } else { "B" };
    let family = state.runtime.device_family;
    let label = match family {
        DeviceFamily::Td3 => format!("G{}-P{}{}", s.patgroup + 1, s.slot + 1, side),
        DeviceFamily::DonnerB1 => state.scratch_target().label(),
    };
    Json(ScratchPatternResponse {
        patgroup: s.patgroup + 1,
        pattern: s.slot + 1,
        side: side.to_string(),
        label,
        device_family: family.wire_name().to_string(),
        b1_slot: u16::from(state.runtime.b1_scratch_block) + 1,
    })
}
