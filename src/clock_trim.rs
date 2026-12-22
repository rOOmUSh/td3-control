//! Process-wide playback rate correction.
//!
//! Everything that schedules audible time does it from the monotonic
//! clock: the LIVE MIDI clock thread and the NO-LIVE audition runner
//! both turn a musical position into microseconds and wait on `Instant`.
//! That clock is a crystal like any other and its nominal frequency is
//! established once at boot, so a pattern can be arithmetically exact
//! and still not last the time it claims.
//!
//! The correction is a single value installed once at startup from
//! `TD3_CONFIG.env` and read by every scheduler, so both playback paths
//! share one rate. Zero, the default, emits the exact musical rate.
//!
//! It is held in parts per billion although the setting is written in
//! parts per million, because whole parts per million are too coarse to
//! express a measurement. One ppm is 3.6 milliseconds per hour, and a
//! correction can be pinned to a hundredth of that, so rounding
//! the setting to an integer would throw away most of what was measured.
//!
//! It is deliberately not derived. The error is only visible against
//! some other clock, and which other clock depends on what is listening,
//! so the number has to be measured on the machine it will run on.

use std::sync::atomic::{AtomicI32, Ordering};

/// Widest correction accepted, in parts per million, matching the config
/// bound. A commodity oscillator lands inside 100 ppm, so anything
/// approaching this is a typo rather than a measurement.
pub const MAX_TRIM_PPM: i32 = 1_000;

/// The same bound in the unit the correction is stored in.
pub const MAX_TRIM_PPB: i32 = MAX_TRIM_PPM * 1_000;

static TRIM_PPB: AtomicI32 = AtomicI32::new(0);

/// A corrected integer-microsecond span plus the fraction discarded by
/// the integer representation.
///
/// Event offsets use `micros`. Looping schedulers also carry
/// `remainder / divisor` from cycle to cycle so truncating one cycle
/// cannot become a permanent rate error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CorrectedMicros {
    micros: u64,
    remainder: u32,
    divisor: u32,
}

impl CorrectedMicros {
    pub(crate) fn micros(self) -> u64 {
        self.micros
    }

    pub(crate) fn remainder(self) -> u64 {
        u64::from(self.remainder)
    }

    pub(crate) fn divisor(self) -> u64 {
        u64::from(self.divisor)
    }
}

/// Install the configured correction, in parts per billion.
///
/// Out-of-range values are clamped rather than rejected: a bad number
/// must not stop playback, and the config loader has already reported it.
pub fn set_trim_ppb(ppb: i32) {
    TRIM_PPB.store(ppb.clamp(-MAX_TRIM_PPB, MAX_TRIM_PPB), Ordering::Release);
}

/// The correction currently in force, in parts per billion.
pub fn trim_ppb() -> i32 {
    TRIM_PPB.load(Ordering::Acquire)
}

/// The correction in parts per million, for display.
pub fn trim_ppm_of(ppb: i32) -> f64 {
    f64::from(ppb) / 1_000.0
}

/// The installed correction in parts per million, for display.
#[cfg(test)]
pub fn trim_ppm() -> f64 {
    f64::from(trim_ppb()) / 1_000.0
}

/// Convert a correction written in parts per million into the parts per
/// billion actually stored. Rounds to the nearest whole ppb, which is a
/// thousandth of the written unit and far finer than any measurement.
pub fn ppm_to_ppb(ppm: f64) -> i32 {
    if !ppm.is_finite() {
        return 0;
    }
    let scaled = (ppm * 1_000.0).round();
    scaled.clamp(f64::from(-MAX_TRIM_PPB), f64::from(MAX_TRIM_PPB)) as i32
}

/// Apply the installed correction to a scheduled duration in
/// microseconds.
pub fn apply(micros: u64) -> u64 {
    apply_ppb(micros, trim_ppb())
}

/// [`apply`] against an explicit correction rather than the installed
/// one. Kept separate so the arithmetic can be exercised without writing
/// process-wide state, which tests running in parallel would see.
///
/// A positive correction runs playback faster, so it shortens the
/// interval. The multiply happens before the divide, keeping the whole
/// span accurate instead of rounding every step and accumulating the
/// remainders.
///
/// `u128` because the numerator gains a factor of a billion; the inputs
/// are microsecond counts that already reach billions.
pub fn apply_ppb(micros: u64, ppb: i32) -> u64 {
    corrected_micros_ppb(micros, ppb).micros()
}

/// Return the integer and fractional parts of a corrected duration.
///
/// The fraction is expressed over the correction scale so a caller can
/// carry it across repeated spans without floating-point arithmetic.
pub(crate) fn corrected_micros_ppb(micros: u64, ppb: i32) -> CorrectedMicros {
    let scale = (1_000_000_000i64 + i64::from(ppb)).max(1) as u128;
    let numerator = u128::from(micros) * 1_000_000_000u128;
    let whole = numerator / scale;
    if whole > u128::from(u64::MAX) {
        return CorrectedMicros {
            micros: u64::MAX,
            remainder: 0,
            divisor: 1,
        };
    }
    CorrectedMicros {
        micros: whole as u64,
        remainder: (numerator % scale) as u32,
        divisor: scale as u32,
    }
}
