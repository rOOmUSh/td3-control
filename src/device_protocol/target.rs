use std::fmt;

use super::family::DeviceFamily;
use crate::config::PatternAddress;

/// Number of pattern blocks in Donner B1 bank 0.
pub const B1_BLOCK_COUNT: u16 = 128;
/// Lowest human-readable Donner B1 slot number.
pub const B1_SLOT_MIN: u16 = 1;
/// Highest human-readable Donner B1 slot number.
pub const B1_SLOT_MAX: u16 = B1_BLOCK_COUNT;

/// Family-specific pattern address.
///
/// `Td3` carries the existing group, pattern, and side tuple. `DonnerB1`
/// carries a zero-based block in bank 0. A target is only meaningful for the
/// family it was built for; callers must check `family()` against the active
/// session before sending anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceTarget {
    Td3(PatternAddress),
    DonnerB1 { block: u8 },
}

/// Error returned when a target cannot be built or does not belong to the
/// active device family.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TargetError {
    #[error("invalid Donner B1 slot {slot} (expected 1..=128)")]
    B1SlotOutOfRange { slot: u32 },
    #[error("invalid Donner B1 block {block} (expected 0..=127)")]
    B1BlockOutOfRange { block: u32 },
    #[error("invalid Donner B1 bank {bank} (only bank 0 is supported)")]
    B1BankUnsupported { bank: u32 },
    #[error("invalid TD-3 address: group={patgroup}, slot={slot}, side={side} (expected group 0..=3, slot 0..=7, side 0..=1)")]
    Td3AddressOutOfRange { patgroup: u8, slot: u8, side: u8 },
    #[error("pattern target is for {target} but the connected device family is {session}")]
    FamilyMismatch {
        target: DeviceFamily,
        session: DeviceFamily,
    },
}

impl DeviceTarget {
    /// Build a validated TD-3 target from the zero-based tuple.
    pub fn td3(patgroup: u8, slot: u8, side: u8) -> Result<Self, TargetError> {
        if patgroup > 3 || slot > 7 || side > 1 {
            return Err(TargetError::Td3AddressOutOfRange {
                patgroup,
                slot,
                side,
            });
        }
        Ok(Self::Td3(PatternAddress {
            patgroup,
            slot,
            side,
        }))
    }

    /// Build a Donner B1 target from a zero-based block in bank 0.
    pub fn b1_block(bank: u32, block: u32) -> Result<Self, TargetError> {
        if bank != 0 {
            return Err(TargetError::B1BankUnsupported { bank });
        }
        if block >= u32::from(B1_BLOCK_COUNT) {
            return Err(TargetError::B1BlockOutOfRange { block });
        }
        Ok(Self::DonnerB1 { block: block as u8 })
    }

    /// Build a Donner B1 target from a human-readable slot number 1..=128.
    pub fn b1_slot(slot: u32) -> Result<Self, TargetError> {
        if slot < u32::from(B1_SLOT_MIN) || slot > u32::from(B1_SLOT_MAX) {
            return Err(TargetError::B1SlotOutOfRange { slot });
        }
        Self::b1_block(0, slot - 1)
    }

    /// Family this target addresses.
    pub const fn family(&self) -> DeviceFamily {
        match self {
            Self::Td3(_) => DeviceFamily::Td3,
            Self::DonnerB1 { .. } => DeviceFamily::DonnerB1,
        }
    }

    /// Reject a target that does not belong to `session` family.
    pub fn require_family(&self, session: DeviceFamily) -> Result<(), TargetError> {
        if self.family() == session {
            Ok(())
        } else {
            Err(TargetError::FamilyMismatch {
                target: self.family(),
                session,
            })
        }
    }

    /// Human-readable label: `G1-P1A` for TD-3, `B1-042` for a Donner B1 slot.
    pub fn label(&self) -> String {
        match self {
            Self::Td3(address) => address.label(),
            Self::DonnerB1 { block } => format!("B1-{:03}", u16::from(*block) + 1),
        }
    }

    /// Human-readable Donner B1 slot number, `None` for TD-3 targets.
    #[cfg(test)]
    pub const fn b1_slot_number(&self) -> Option<u16> {
        match self {
            Self::Td3(_) => None,
            Self::DonnerB1 { block } => Some(*block as u16 + 1),
        }
    }
}

impl fmt::Display for DeviceTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label())
    }
}
