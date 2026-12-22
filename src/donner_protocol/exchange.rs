use std::time::{Duration, Instant};

use super::frame::is_b1_frame;
use crate::error::Td3Error;
use crate::midi_io::{drain_stale, SysexSender};

/// Send one complete Donner B1 frame and wait for the first incoming frame
/// accepted by `matches`.
///
/// Behaviour:
/// - takes the process-wide MIDI exchange lock so no other request/response
///   pair overlaps this one
/// - drains every queued incoming message before sending
/// - ignores non-SysEx traffic, foreign SysEx, and B1 frames the matcher
///   rejects, without consuming any of them as the reply
/// - returns `Td3Error::Timeout { operation }` when `timeout` elapses
///
/// `request` must already be a complete `F0 .. F7` frame.
pub fn exchange_b1<S, F>(
    sender: &mut S,
    receiver: &std::sync::mpsc::Receiver<Vec<u8>>,
    operation: &str,
    request: &[u8],
    timeout: Duration,
    mut matches: F,
) -> Result<Vec<u8>, Td3Error>
where
    S: SysexSender + ?Sized,
    F: FnMut(&[u8]) -> bool,
{
    let _exchange_guard = crate::midi_exchange_lock::acquire(operation, timeout)?;
    let purged = drain_stale(receiver);
    if purged > 0 {
        log::debug!("Drained {} stale message(s) before {}", purged, operation);
    }

    log::debug!(">> Requesting {}, sysex = {:02x?}", operation, request);
    sender.send_bytes(request).map_err(|e| match e {
        Td3Error::Midi(msg) => Td3Error::Midi(format!("{} for {}", msg, operation)),
        other => other,
    })?;

    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Td3Error::Timeout {
                operation: operation.to_owned(),
            });
        }
        match receiver.recv_timeout(remaining) {
            Ok(incoming) => {
                if !is_b1_frame(&incoming) {
                    log::trace!(
                        "Skipping non-B1 message ({}b, first byte 0x{:02x})",
                        incoming.len(),
                        incoming.first().copied().unwrap_or(0)
                    );
                    continue;
                }
                if !matches(&incoming) {
                    log::debug!(
                        "Skipping B1 frame that does not answer {} ({}b)",
                        operation,
                        incoming.len()
                    );
                    continue;
                }
                log::debug!(
                    "<< Response for {} ({}b): {:02x?}",
                    operation,
                    incoming.len(),
                    incoming
                );
                return Ok(incoming);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                return Err(Td3Error::Timeout {
                    operation: operation.to_owned(),
                });
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Td3Error::SysexResponse(format!(
                    "receive channel closed while waiting for {}",
                    operation
                )));
            }
        }
    }
}
