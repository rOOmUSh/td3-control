use super::*;
use crate::device_protocol::DeviceTarget;

// play-button across the Bank repaints back to its idle state.

pub(super) async fn play_item(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Query(query): Query<PlayItemQuery>,
) -> Result<Json<PlayItemResponse>, AppError> {
    let centibpm = query
        .resolve_centibpm()
        .unwrap_or_else(|| state.config.ui_config.ui_default_bpm.saturating_mul(100));
    if centibpm == 0 || centibpm > 30_000 {
        return Err(AppError::BadRequest(format!(
            "centi-BPM must be 1-30000 (0.01-300.00 BPM), got {}",
            centibpm
        )));
    }

    let bytes = state.library.store.pattern_bytes_for(&id).ok_or_else(|| {
        AppError::BadRequest(format!(
            "item '{}' has no cached pattern payload - re-ingest the source",
            id
        ))
    })?;
    if bytes.len() != 112 {
        return Err(AppError::BadRequest(format!(
            "item '{}' sidecar is {} bytes, expected 112",
            id,
            bytes.len()
        )));
    }

    let scratch = state.midi.scratch_target();

    // Stop any currently-running clock or host audition before we retarget
    // the scratch slot - otherwise the device could emit ticks for the old
    // pattern between our upload and the fresh MIDI Start below, and a host
    // audition would still own the output port.
    stop_clock(&state).await;
    stop_audition(&state).await;

    // Upload the bytes. The session guard is held only for the blocking
    // MIDI exchange, then dropped before we touch the clock (which also
    // locks the session to emit Start/tick bytes).
    let (clock_profile, active_steps) = {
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
                        &bytes,
                        timeout,
                    )
                })?;
                // The library sidecar is the raw TD-3 payload; its triplet
                // flag decides the device clock geometry.
                let pattern = sidecar_to_pattern(&bytes)?;
                (
                    crate::web::clock::ClockProfile::td3(pattern.triplet),
                    pattern.active_steps,
                )
            }
            DeviceTarget::DonnerB1 { block } => {
                // The sidecar is a TD-3 payload: decode it to the shared
                // pattern model first, then encode the B1 image from that.
                let pattern = sidecar_to_pattern(&bytes)?;
                tokio::task::block_in_place(|| {
                    crate::web::handlers::prepare_b1_live(session, block, &pattern, timeout)
                })?;
                (
                    crate::web::clock::ClockProfile::b1(pattern.triplet),
                    pattern.active_steps,
                )
            }
        }
    };
    crate::web::handlers::seed_timing_lane(&state, active_steps, clock_profile);

    // Spawn the dedicated-thread clock runner. Its thread emits MIDI
    // Start (0xFA) on the connection it took from the session, then
    // ticks until stopped. Byte-compatible with the legacy
    // `/api/transport/start` path produces.
    let started_at_epoch_ms = crate::web::handlers::current_epoch_millis_for_clock();
    let transport_id = crate::web::handlers::next_transport_id(&state);
    crate::web::handlers::start_clock_transport_with_profile(
        &state,
        centibpm,
        started_at_epoch_ms,
        transport_id,
        std::time::Duration::ZERO,
        clock_profile,
    )
    .await?;

    *state.playback.playing_item_id.lock().await = Some(id.clone());

    Ok(Json(PlayItemResponse {
        ok: true,
        item_id: id,
        bpm: centibpm / 100,
        centibpm,
    }))
}

/// Decode a 112-byte library sidecar (TD-3 payload without the three
/// address bytes) into the shared pattern model.
fn sidecar_to_pattern(bytes: &[u8]) -> Result<crate::pattern::Pattern, AppError> {
    let mut payload = Vec::with_capacity(3 + bytes.len());
    payload.extend_from_slice(&[0x78, 0x00, 0x00]);
    payload.extend_from_slice(bytes);
    crate::pattern::sysex_to_pattern(&payload)
        .map_err(|err| AppError::BadRequest(format!("library sidecar does not decode: {}", err)))
}

pub(super) async fn get_playing(State(state): State<Arc<AppState>>) -> Json<PlayingItemResponse> {
    let guard = state.playback.playing_item_id.lock().await;
    Json(PlayingItemResponse {
        item_id: guard.clone(),
    })
}
