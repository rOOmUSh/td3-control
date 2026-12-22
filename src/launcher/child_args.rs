//! Child process argument construction for launcher-started control sessions.

use crate::device_protocol::DeviceFamily;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum LauncherMidiChoice {
    #[default]
    EnvDefault,
    ExactPair {
        input: String,
        output: String,
    },
}

impl LauncherMidiChoice {
    pub fn exact_pair(input: impl Into<String>, output: impl Into<String>) -> Self {
        Self::ExactPair {
            input: input.into(),
            output: output.into(),
        }
    }
}

/// Device family and scratch selection made in the launcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherDeviceChoice {
    pub family: DeviceFamily,
    /// TD-3 scratch label, for example `G1-P1A`. Always passed so the
    /// TD-3 default stays configured even for a B1 session.
    pub scratch: String,
    /// Donner B1 scratch slot, 1..=128. Passed only for a B1 session.
    pub b1_slot: u16,
}

impl LauncherDeviceChoice {
    #[cfg(test)]
    pub fn td3(scratch: impl Into<String>) -> Self {
        Self {
            family: DeviceFamily::Td3,
            scratch: scratch.into(),
            b1_slot: 128,
        }
    }

    /// Label of the scratch target the child will use.
    pub fn scratch_label(&self) -> String {
        match self.family {
            DeviceFamily::Td3 => self.scratch.clone(),
            DeviceFamily::DonnerB1 => format!("B1-{:03}", self.b1_slot),
        }
    }
}

/// Arguments for `td3-control control`. A TD-3 choice produces the same
/// arguments as before the family option existed; a B1 choice adds
/// `--device-family b1 --b1-scratch-slot N`.
pub fn build_control_args(
    device: &LauncherDeviceChoice,
    midi: &LauncherMidiChoice,
    web_port: u16,
) -> Vec<String> {
    let mut args = vec![
        "control".to_string(),
        "--scratch-pattern".to_string(),
        device.scratch.clone(),
        "--port".to_string(),
        web_port.to_string(),
    ];

    if device.family == DeviceFamily::DonnerB1 {
        args.push("--device-family".to_string());
        args.push(DeviceFamily::DonnerB1.wire_name().to_string());
        args.push("--b1-scratch-slot".to_string());
        args.push(device.b1_slot.to_string());
    }

    if let LauncherMidiChoice::ExactPair { input, output } = midi {
        args.push("--midi-in".to_string());
        args.push(input.clone());
        args.push("--midi-out".to_string());
        args.push(output.clone());
        args.push("--strict-device-name".to_string());
    }

    args
}
