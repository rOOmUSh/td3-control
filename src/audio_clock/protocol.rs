//! The line format the measuring tool speaks.
//!
//! A contract with a separate program, so it is parsed strictly and
//! tested on its own. Anything unrecognised is ignored rather than
//! guessed at, and a protocol version this build does not know is
//! refused instead of misread.
//!
//! ```text
//!   audio-clock 1
//!   input 0 Input 1/2 (Komplete Audio 6 WDM Audio)
//!   progress 0.42
//!   result ppm=50.71 uncertainty=0.43 reads=5999 scatter_ms=0.29 spread_ppm=3.30
//!   error the rate was not steady across the run: ...
//! ```

use super::{AudioInput, ClockMeasurement};

/// The version this build understands. The tool announces its own on
/// the first line.
pub(crate) const PROTOCOL: u32 = 1;

#[derive(Debug, PartialEq)]
pub(crate) enum Line {
    Version(u32),
    Input(AudioInput),
    Progress(f64),
    Result(Box<ClockMeasurement>),
    Error(String),
}

/// Parse one line. `None` for anything not recognised, which a reader
/// skips: an unknown key is a newer tool saying more than this build
/// asked for, not a failure.
pub(crate) fn parse(line: &str) -> Option<Line> {
    let line = line.trim_end_matches(['\r', '\n']);
    let (key, rest) = line.split_once(' ')?;
    match key {
        "audio-clock" => rest.trim().parse().ok().map(Line::Version),
        "input" => {
            let (id, name) = rest.split_once(' ')?;
            let id = id.trim().parse().ok()?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            Some(Line::Input(AudioInput {
                id,
                name: name.to_string(),
            }))
        }
        "progress" => {
            let fraction: f64 = rest.trim().parse().ok()?;
            if fraction.is_finite() {
                Some(Line::Progress(fraction.clamp(0.0, 1.0)))
            } else {
                None
            }
        }
        "result" => parse_result(rest).map(|m| Line::Result(Box::new(m))),
        "error" => {
            let message = rest.trim();
            if message.is_empty() {
                None
            } else {
                Some(Line::Error(message.to_string()))
            }
        }
        _ => None,
    }
}

/// `ppm=50.71 uncertainty=0.43 reads=5999 scatter_ms=0.29 spread_ppm=3.30`
///
/// Every field must be present and readable. A partial result is not
/// reported as a measurement, because a missing uncertainty would be
/// read as certainty.
fn parse_result(rest: &str) -> Option<ClockMeasurement> {
    let mut ppm = None;
    let mut uncertainty = None;
    let mut reads = None;
    let mut scatter = None;
    let mut spread = None;

    for field in rest.split_whitespace() {
        let (name, value) = match field.split_once('=') {
            Some(split) => split,
            None => continue,
        };
        match name {
            "ppm" => ppm = value.parse::<f64>().ok().filter(|v| v.is_finite()),
            "uncertainty" => {
                uncertainty = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
            }
            "reads" => reads = value.parse::<usize>().ok().filter(|reads| *reads > 0),
            "scatter_ms" => {
                scatter = value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.0)
            }
            // Not a number is the tool's way of saying the run was too
            // short to cut into stretches, so it is carried through.
            "spread_ppm" => {
                spread = value
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite() || value.is_nan())
            }
            _ => {}
        }
    }

    Some(ClockMeasurement {
        device_ppm: ppm?,
        uncertainty_ppm: uncertainty?,
        reads: reads?,
        scatter_ms: scatter?,
        piece_spread_ppm: spread?,
    })
}
