use super::*;
use crate::device_protocol::DeviceTarget;

pub async fn pattern_load(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PatternRequest>,
) -> Result<Json<PatternLoadResponse>, AppError> {
    let mut session_guard = state.midi.session.lock().await;
    let mut clock_guard = state.playback.clock.lock().await;
    let session = session_guard
        .as_mut()
        .ok_or(AppError::BadRequest("not connected".into()))?;
    let target = resolve_target(
        session.family,
        req.patgroup,
        req.pattern,
        req.side.as_deref(),
        req.b1_slot,
    )?;

    let timeout = state.midi.runtime.timeout;
    let pattern = match target {
        DeviceTarget::Td3(address) => {
            let (_raw, pattern) = tokio::task::block_in_place(|| {
                with_sender(session, clock_guard.as_mut(), |sender, rx| {
                    td3_protocol::download_pattern(
                        sender,
                        rx,
                        address.patgroup,
                        address.slot,
                        address.side,
                        timeout,
                    )
                })
            })?;
            pattern
        }
        DeviceTarget::DonnerB1 { block } => tokio::task::block_in_place(|| {
            with_sender(session, clock_guard.as_mut(), |sender, rx| {
                super::b1_transfer::load_b1_pattern(sender, rx, block, timeout)
            })
        })
        .map_err(unsupported_or_midi)?,
    };

    Ok(Json(PatternLoadResponse {
        address: target.label(),
        pattern: pattern_to_web(&pattern),
    }))
}

pub async fn pattern_save(
    State(state): State<Arc<AppState>>,
    payload: Result<Json<PatternSaveRequest>, JsonRejection>,
) -> Result<Json<PatternSaveResponse>, AppError> {
    let req = json_payload(payload, "pattern save")?;
    let pattern = web_to_pattern(&req.data)?;

    let mut session_guard = state.midi.session.lock().await;
    let mut clock_guard = state.playback.clock.lock().await;
    let session = session_guard
        .as_mut()
        .ok_or(AppError::BadRequest("not connected".into()))?;
    let target = resolve_target(
        session.family,
        req.patgroup,
        req.pattern,
        req.side.as_deref(),
        req.b1_slot,
    )?;

    let timeout = state.midi.runtime.timeout;
    match target {
        DeviceTarget::Td3(address) => {
            tokio::task::block_in_place(|| {
                with_sender(session, clock_guard.as_mut(), |sender, rx| {
                    td3_protocol::upload_pattern(
                        sender,
                        rx,
                        &pattern,
                        address.patgroup,
                        address.slot,
                        address.side,
                        timeout,
                    )
                })
            })?;
        }
        DeviceTarget::DonnerB1 { block } => {
            tokio::task::block_in_place(|| {
                with_sender(session, clock_guard.as_mut(), |sender, rx| {
                    super::b1_transfer::save_b1_pattern(sender, rx, block, &pattern, timeout)
                })
            })
            .map_err(unsupported_or_midi)?;
        }
    }

    drop(session_guard);
    drop(clock_guard);

    *state.playback.playing_item_id.lock().await = None;

    Ok(Json(PatternSaveResponse {
        address: target.label(),
        saved: true,
    }))
}

/// Codec rejections are client errors (the slot content or the pattern is
/// outside the editable subset); everything else is a device error.
fn unsupported_or_midi(err: Td3Error) -> AppError {
    match super::b1_transfer::describe_unsupported(&err) {
        Some(message) => AppError::Coded {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "unsupported_pattern_content",
            message,
        },
        None => AppError::Midi(err),
    }
}
