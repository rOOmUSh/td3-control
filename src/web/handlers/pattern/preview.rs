use super::*;
use crate::device_protocol::DeviceTarget;

pub async fn pattern_play_preview(
    State(state): State<Arc<AppState>>,
    payload: Result<Json<PatternPlayPreviewRequest>, JsonRejection>,
) -> Result<Json<PatternPlayPreviewResponse>, AppError> {
    let req = json_payload(payload, "pattern play preview")?;
    let centibpm = req
        .resolve_centibpm()
        .unwrap_or_else(|| state.config.ui_config.ui_default_bpm.saturating_mul(100));
    if centibpm == 0 || centibpm > 30_000 {
        return Err(AppError::BadRequest(format!(
            "centi-BPM must be 1-30000 (0.01-300.00 BPM), got {}",
            centibpm
        )));
    }

    let pattern = web_to_pattern(&req.pattern)?;
    let scratch = state.midi.scratch_target();

    stop_clock(&state).await;
    stop_audition(&state).await;

    let clock_profile = {
        let mut guard = state.midi.session.lock().await;
        let session = guard
            .as_mut()
            .ok_or(AppError::BadRequest("not connected".into()))?;
        scratch
            .require_family(session.family)
            .map_err(|e| AppError::BadRequest(e.to_string()))?;
        let timeout = state.midi.runtime.timeout;
        match scratch {
            DeviceTarget::Td3(address) => {
                let sysex = crate::pattern::pattern_to_sysex(&pattern, 0, 0, 0)?;
                if sysex.len() < 3 || sysex[3..].len() != 112 {
                    return Err(AppError::Midi(Td3Error::Other(
                        "unexpected sysex length from pattern_to_sysex".into(),
                    )));
                }
                let payload = &sysex[3..];
                let slot_addr = address.slot + (address.side << 3);
                let out_conn = session.out_conn.as_mut().ok_or(AppError::BadRequest(
                    "transport is running - stop it first".into(),
                ))?;
                let rx = &session.rx;
                tokio::task::block_in_place(|| {
                    td3_protocol::upload_raw_payload(
                        out_conn,
                        rx,
                        address.patgroup,
                        slot_addr,
                        payload,
                        timeout,
                    )
                })?;
                clock::ClockProfile::td3(pattern.triplet)
            }
            DeviceTarget::DonnerB1 { block } => {
                tokio::task::block_in_place(|| {
                    super::super::b1_live::prepare_b1_live(session, block, &pattern, timeout)
                })?;
                clock::ClockProfile::b1(pattern.triplet)
            }
        }
    };

    seed_timing_lane(&state, pattern.active_steps, clock_profile);
    let started_at_epoch_ms = current_epoch_millis();
    let transport_id = next_transport_id(&state);
    start_clock_transport_with_profile(
        &state,
        centibpm,
        started_at_epoch_ms,
        transport_id,
        Duration::ZERO,
        clock_profile,
    )
    .await?;

    *state.playback.playing_item_id.lock().await = None;

    Ok(Json(PatternPlayPreviewResponse {
        ok: true,
        bpm: centibpm / 100,
        centibpm,
    }))
}
