//! The playback rate correction, and where its value comes from.
//!
//! The clock that times playback and the audio clock that records the
//! result are separate crystals. They differ by tens of parts per
//! million, so a long take creeps against its own grid: fifty parts per
//! million is 180 ms per hour. `CLOCK_TRIM_PPM` in the config file is
//! the correction that removes it, and applying it is all this
//! application does with it.
//!
//! Obtaining the number is measurement work and lives in a separate
//! program, `clock-analyzer`, which ships beside this one where it is
//! installed. This module runs that program and reads what it reports.
//! Without it the field is set by hand, and everything else here works
//! exactly the same.

pub(crate) mod protocol;
mod tool;

#[cfg(test)]
pub(crate) use tool::finalize_measurement;
pub use tool::{inputs, measure, TOOL_NAME};

/// One selectable audio input, as the tool numbers them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioInput {
    pub id: u32,
    pub name: String,
}

/// Outcome of a completed measurement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClockMeasurement {
    /// Device rate against the playback clock, in parts per million.
    /// Negative means the device runs slower than nominal. This is also
    /// the correction to store, unchanged.
    pub device_ppm: f64,
    /// Uncertainty of `device_ppm`. Digits beyond it are noise.
    pub uncertainty_ppm: f64,
    /// Clock readings the fit used.
    pub reads: usize,
    /// Scatter of those readings around the fitted line, in
    /// milliseconds. Driver granularity, not clock instability.
    pub scatter_ms: f64,
    /// Spread of the per-stretch rates, in parts per million. Small
    /// means the rate held steady for the whole run. Not a number when
    /// the run was too short to cut into stretches.
    pub piece_spread_ppm: f64,
}

/// Shortest measurement worth offering.
pub const MIN_SECONDS: f64 = 15.0;

/// Longest measurement accepted, so a typo cannot hang the launcher.
pub const MAX_SECONDS: f64 = 900.0;

/// Shortest run whose answer is better than the value it replaces.
///
/// One minute runs on one interface spread 0.811 ppm, five minute runs
/// 0.145 ppm. The interface itself drifts 0.365 to 0.65 ppm between days,
/// so a one minute run is less accurate than an existing stored value.
///
/// This has to agree with the measuring tool's own idea of a sensible
/// run. The two are separate programs, so the number lives in both and
/// changing one means changing the other.
pub const RECOMMENDED_SECONDS: f64 = 300.0;

/// Maximum visible characters retained by the legacy MME device-name
/// field. Prefix compatibility is valid only at this truncation length.
const LEGACY_MME_NAME_CHARS: usize = 31;

/// Whether measuring is possible here, which means the tool is
/// installed beside this program.
pub fn available() -> bool {
    tool::path().is_some()
}

/// Whether a stored input name refers to the input now offered under
/// `current`.
///
/// A stored name of exactly 31 characters can be a truncation of the full
/// one, because the Windows multimedia API cuts names at that length. Such
/// a name matches any current name that starts with it.
pub fn same_input(stored: &str, current: &str) -> bool {
    let stored = stored.trim();
    let current = current.trim();
    !stored.is_empty()
        && (stored == current
            || (stored.chars().count() == LEGACY_MME_NAME_CHARS && current.starts_with(stored)))
}

/// Return the one current input identified by a stored name.
///
/// Legacy prefixes can collide, so callers must not silently choose the
/// first match. Full names also use this rule because duplicate endpoint
/// names are not a stable calibration identity.
pub(crate) fn uniquely_matching_input<'a>(
    inputs: &'a [AudioInput],
    stored: &str,
) -> Option<&'a AudioInput> {
    let mut matches = inputs
        .iter()
        .filter(|input| same_input(stored, &input.name));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
