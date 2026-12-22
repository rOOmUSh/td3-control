//! Device-specific MIDI clock geometry for LIVE playback.
//!
//! The application tempo is the logical BPM the user sees. A profile says
//! how many physical `0xF8` pulses one pattern cell consumes on the device
//! and at what ratio to the logical tempo the wire clock must run so a
//! cell lasts the intended fraction of a beat.
//!
//! TD-3: a straight cell is 6 pulses and a triplet cell is 8 pulses, both
//! at the logical tempo; the device applies its own triplet division.
//! Donner B1: every cell is 6 pulses. A straight cell runs at the logical
//! tempo. A triplet cell must last one third of a beat, so the wire clock
//! runs at three quarters of the logical tempo: 6 pulses at 3/4 tempo take
//! 1/3 beat of logical time.

use crate::device_protocol::DeviceFamily;

use super::runner::PPQN;

/// Wire tempo as a fraction of the logical tempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockRatio {
    pub numerator: u64,
    pub denominator: u64,
}

impl ClockRatio {
    /// Wire tempo equals logical tempo.
    pub const UNITY: Self = Self {
        numerator: 1,
        denominator: 1,
    };
    /// Wire tempo is three quarters of logical tempo.
    pub const THREE_QUARTERS: Self = Self {
        numerator: 3,
        denominator: 4,
    };
}

/// Clock geometry for one device family and one straight/triplet choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockProfile {
    pub family: DeviceFamily,
    pub triplet: bool,
}

impl ClockProfile {
    pub const fn new(family: DeviceFamily, triplet: bool) -> Self {
        Self { family, triplet }
    }

    pub const fn td3(triplet: bool) -> Self {
        Self::new(DeviceFamily::Td3, triplet)
    }

    pub const fn b1(triplet: bool) -> Self {
        Self::new(DeviceFamily::DonnerB1, triplet)
    }

    /// Physical pulses one pattern cell consumes on the device.
    pub const fn pulses_per_step(&self) -> u64 {
        match (self.family, self.triplet) {
            (DeviceFamily::Td3, false) => (PPQN / 4) as u64,
            (DeviceFamily::Td3, true) => (PPQN / 3) as u64,
            (DeviceFamily::DonnerB1, _) => (PPQN / 4) as u64,
        }
    }

    /// Wire tempo relative to the logical tempo.
    pub const fn ratio(&self) -> ClockRatio {
        match (self.family, self.triplet) {
            (DeviceFamily::DonnerB1, true) => ClockRatio::THREE_QUARTERS,
            _ => ClockRatio::UNITY,
        }
    }

    /// Physical pulses in one pattern cycle of `active_steps` cells.
    pub const fn wrap_pulses(&self, active_steps: u8) -> u64 {
        let steps = if active_steps == 0 { 1 } else { active_steps };
        steps as u64 * self.pulses_per_step()
    }
}

impl Default for ClockProfile {
    fn default() -> Self {
        Self::td3(false)
    }
}

/// Exact microsecond offset of `pulses` wire pulses at logical `centibpm`
/// under `ratio`.
///
/// One wire pulse lasts `250_000_000 / (centibpm * num / den)` micro-
/// seconds. Multiplying by the denominator before dividing keeps the
/// arithmetic in integers and rounds the whole span once:
/// `pulses * 250_000_000 * den / (centibpm * num)`.
/// At unity ratio this equals `pulse_offset_micros`.
pub(crate) fn ratio_pulse_offset_micros(pulses: u64, centibpm: u32, ratio: ClockRatio) -> u64 {
    let centibpm = u64::from(centibpm.max(1));
    let numerator = ratio.numerator.max(1);
    let denominator = ratio.denominator.max(1);
    let scaled = pulses
        .saturating_mul(250_000_000u64)
        .saturating_mul(denominator);
    scaled / centibpm.saturating_mul(numerator)
}

/// Wire tick period in microseconds at logical `centibpm` under `ratio`.
pub(crate) fn ratio_tick_period_micros(centibpm: u32, ratio: ClockRatio) -> u64 {
    ratio_pulse_offset_micros(1, centibpm, ratio)
}
