use std::fmt;

/// Hardware family behind a MIDI session.
///
/// `Td3` covers the Behringer TD-3 and TD-3-MO, which share one SysEx
/// protocol. `DonnerB1` is the Donner B1 bass synthesizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceFamily {
    #[default]
    Td3,
    DonnerB1,
}

/// Error returned when a family label is not recognised.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown device family '{0}' (expected 'td3' or 'b1')")]
pub struct FamilyParseError(pub String);

impl DeviceFamily {
    /// Stable wire label used in JSON, CLI arguments, and the env file.
    pub const fn wire_name(self) -> &'static str {
        match self {
            Self::Td3 => "td3",
            Self::DonnerB1 => "b1",
        }
    }

    /// Human-readable product family name.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Td3 => "TD-3",
            Self::DonnerB1 => "Donner B1",
        }
    }

    /// Parse a wire label. Matching is case-insensitive and tolerant of
    /// surrounding whitespace. Accepted spellings: `td3`, `td-3`, `b1`,
    /// `donner-b1`, `donner_b1`.
    pub fn parse(text: &str) -> Result<Self, FamilyParseError> {
        let normalised = text.trim().to_ascii_lowercase();
        match normalised.as_str() {
            "td3" | "td-3" => Ok(Self::Td3),
            "b1" | "donner-b1" | "donner_b1" | "donner b1" => Ok(Self::DonnerB1),
            _ => Err(FamilyParseError(text.trim().to_owned())),
        }
    }

    /// Number of physical pattern slots addressable on the device.
    pub const fn physical_slot_count(self) -> u16 {
        match self {
            Self::Td3 => 64,
            Self::DonnerB1 => 128,
        }
    }

    /// Substring that identifies this family's USB MIDI ports on the host.
    pub const fn default_port_substring(self) -> &'static str {
        match self {
            Self::Td3 => "TD-3",
            Self::DonnerB1 => "DONNER B1",
        }
    }
}

impl fmt::Display for DeviceFamily {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.wire_name())
    }
}
