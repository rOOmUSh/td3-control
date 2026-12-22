use super::*;
use crate::device_protocol::DeviceFamily;
use crate::donner_protocol::ClockSourceValue;

// ---------------------------------------------------------------------------
// GET /api/status
// ---------------------------------------------------------------------------

pub async fn status(
    State(midi): State<MidiState>,
    State(playback): State<PlaybackState>,
    State(config): State<ConfigState>,
) -> Json<StatusResponse> {
    let session_guard = midi.session.lock().await;
    let clock_guard = playback.clock.lock().await;

    let identity = session_guard.as_ref().map(|s| {
        (
            s.product_name.clone(),
            s.firmware_version.clone(),
            s.clock_source.as_str(),
            s.capabilities,
        )
    });
    let (playing, centibpm) = match clock_guard.as_ref() {
        Some(c) => (c.playing, c.centibpm),
        None => (false, config.ui_config.ui_default_bpm.saturating_mul(100)),
    };
    let bpm = centibpm / 100;

    Json(StatusResponse {
        connected: identity.is_some(),
        product_name: identity.as_ref().map(|i| i.0.clone()),
        firmware: identity.as_ref().map(|i| i.1.clone()),
        playing,
        bpm,
        centibpm,
        sync_source: identity.as_ref().map(|i| i.2.clone()),
        device_controls: identity.as_ref().map(|i| i.3.device_controls()),
        device_family: Some(midi.runtime.device_family.wire_name().to_string()),
        capabilities: identity.as_ref().map(|i| DeviceCapabilitiesDto::from(&i.3)),
        scratch_target: Some(midi.scratch_target().label()),
        app_version: Some(env!("CARGO_PKG_VERSION").to_string()),
    })
}

// ---------------------------------------------------------------------------
// GET /api/ports
// ---------------------------------------------------------------------------

pub async fn ports() -> Result<Json<PortsResponse>, AppError> {
    let (inputs, outputs) = tokio::task::block_in_place(|| -> Result<_, Td3Error> {
        let ports = crate::midi_ports::list_port_names()?;
        Ok((ports.inputs, ports.outputs))
    })?;

    Ok(Json(PortsResponse { inputs, outputs }))
}

// ---------------------------------------------------------------------------
// POST /api/midi/connect
// ---------------------------------------------------------------------------

pub async fn connect(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ConnectRequest>,
) -> Result<Json<ConnectResponse>, AppError> {
    let _lifecycle = state.playback.midi_owner_lifecycle.lock().await;
    if state.playback.midi_cleanup_pending.load(Ordering::Acquire) != 0 {
        return Err(AppError::Conflict(
            "MIDI cleanup is still running after a timeout; reconnect when cleanup finishes"
                .to_string(),
        ));
    }
    let mut guard = state.midi.session.lock().await;

    // If already connected, return existing session info instead of an error
    if let Some(session) = guard.as_ref() {
        return Ok(Json(connect_response(session)));
    }

    // Manual connect follows TD3_CONFIG.env: the env-derived port substring
    // is the fallback when the request omits one, and the strict-name flag
    // and device family are env-driven so a single source of truth governs
    // auto-connect and manual connect.
    let in_port_name = req
        .in_port
        .clone()
        .unwrap_or_else(|| state.midi.runtime.input_port_name.clone());
    let out_port_name = req
        .out_port
        .clone()
        .unwrap_or_else(|| state.midi.runtime.output_port_name.clone());
    let strict = state.midi.runtime.strict_name_match;
    let probe_timeout = state.midi.runtime.timeout;
    let family = state.midi.runtime.device_family;

    let established = tokio::task::block_in_place(|| {
        establish_midi_session(MidiSessionConfig {
            family,
            input_port_name: &in_port_name,
            output_port_name: &out_port_name,
            strict_name_match: strict,
            timeout: probe_timeout,
            sync_source_policy: td3_protocol::SyncSourceFailurePolicy::DefaultToUsb,
        })
    })?;

    if let Some(err) = &established.info.sync_source_error {
        log::warn!("read sync source failed, defaulting to USB: {}", err);
    }

    let session = MidiSession::from_established(state.midi.next_session_generation(), established);
    let response = connect_response(&session);
    *guard = Some(session);

    Ok(Json(response))
}

fn connect_response(session: &MidiSession) -> ConnectResponse {
    ConnectResponse {
        product_name: session.product_name.clone(),
        firmware: session.firmware_version.clone(),
        device_controls: session.capabilities.device_controls(),
        device_family: session.family.wire_name().to_string(),
        capabilities: DeviceCapabilitiesDto::from(&session.capabilities),
    }
}

// ---------------------------------------------------------------------------
// POST /api/midi/disconnect
// ---------------------------------------------------------------------------

pub async fn disconnect(State(state): State<Arc<AppState>>) -> Json<DisconnectResponse> {
    // Stop the clock first so its dedicated thread releases its own
    // MIDI output handle before we drop the main session. Otherwise
    // disconnect leaves the port half-owned and a subsequent reconnect
    // can fail with "port already in use" on some drivers.
    let was_connected = disconnect_midi_session(&state).await;
    Json(DisconnectResponse {
        disconnected: was_connected,
    })
}

// ---------------------------------------------------------------------------
// POST /api/midi/sync-source
// ---------------------------------------------------------------------------

pub async fn set_sync_source(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SetSyncSourceRequest>,
) -> Result<Json<SetSyncSourceResponse>, AppError> {
    let mut session_guard = state.midi.session.lock().await;
    let mut clock_guard = state.playback.clock.lock().await;
    let session = session_guard
        .as_mut()
        .ok_or(AppError::BadRequest("not connected".into()))?;
    let timeout = state.midi.runtime.timeout;

    let applied = match session.family {
        DeviceFamily::Td3 => {
            let target = td3_protocol::SyncSource::from_str(&req.source).map_err(|_| {
                AppError::BadRequest(format!("invalid sync source '{}'", req.source))
            })?;
            tokio::task::block_in_place(|| {
                with_sender(session, clock_guard.as_mut(), |sender, rx| {
                    td3_protocol::set_sync_source(sender, rx, target, timeout)
                })
            })?;
            DeviceClockSource::Td3(target)
        }
        DeviceFamily::DonnerB1 => {
            let target = b1_clock_source_from_str(&req.source).ok_or_else(|| {
                AppError::BadRequest(format!("invalid sync source '{}'", req.source))
            })?;
            let settings = tokio::task::block_in_place(|| {
                with_sender(session, clock_guard.as_mut(), |sender, rx| {
                    crate::donner_protocol::set_clock_source(sender, rx, target, timeout)
                })
            })?;
            DeviceClockSource::B1(settings.clock_source_byte())
        }
    };

    session.clock_source = applied;
    Ok(Json(SetSyncSourceResponse {
        source: applied.as_str(),
    }))
}

fn b1_clock_source_from_str(value: &str) -> Option<ClockSourceValue> {
    match value {
        "int" => Some(ClockSourceValue::Internal),
        "din" => Some(ClockSourceValue::Din),
        "usb" => Some(ClockSourceValue::Usb),
        "trig" => Some(ClockSourceValue::Trig),
        "auto" => Some(ClockSourceValue::Automatic),
        _ => None,
    }
}
