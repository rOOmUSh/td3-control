//! Pure startup state decisions for the launcher.

use super::child_args::LauncherMidiChoice;
use super::device_options::{self, ConfigPortSelection};
use super::midi_probe::{self, PortListing};
use super::web_port::WebPortStatus;

pub(crate) fn load_port_listing() -> (PortListing, Option<String>) {
    match midi_probe::list_ports() {
        Ok(ports) => (ports, None),
        Err(error) => (PortListing::default(), Some(error)),
    }
}

pub(crate) fn configured_selection_message(
    input: &ConfigPortSelection,
    output: &ConfigPortSelection,
) -> Option<String> {
    let mut messages = Vec::new();
    if let Some(message) = input.message("input") {
        messages.push(message);
    }
    if let Some(message) = output.message("output") {
        messages.push(message);
    }
    if messages.is_empty() {
        None
    } else {
        Some(messages.join(" | "))
    }
}

pub(crate) fn current_midi_choice(
    ports: &PortListing,
    selected_input: &Option<String>,
    selected_output: &Option<String>,
) -> Result<LauncherMidiChoice, String> {
    match (selected_input, selected_output) {
        (None, None) => Ok(LauncherMidiChoice::EnvDefault),
        (Some(input), Some(output)) => {
            if !device_options::exact_name_present(&ports.inputs, input) {
                return Err(format!("selected MIDI input is not available: {}", input));
            }
            if !device_options::exact_name_present(&ports.outputs, output) {
                return Err(format!("selected MIDI output is not available: {}", output));
            }
            Ok(LauncherMidiChoice::exact_pair(
                input.clone(),
                output.clone(),
            ))
        }
        (Some(_), None) => Err("select a MIDI output port or use TD3_CONFIG.env".to_string()),
        (None, Some(_)) => Err("select a MIDI input port or use TD3_CONFIG.env".to_string()),
    }
}

pub(crate) fn can_start(
    web_port_status: &WebPortStatus,
    selected_input: &Option<String>,
    selected_output: &Option<String>,
) -> bool {
    web_port_status.is_available()
        && matches!(
            (selected_input, selected_output),
            (None, None) | (Some(_), Some(_))
        )
}

/// Port pair to use when the configured substring matches nothing but the
/// family's default port name does: exactly one input and one output whose
/// names contain the family default (case-insensitive). `None` when the
/// configured substring already matches, or when the family default is
/// absent or ambiguous. The pair is a session-only exact choice.
pub(crate) fn family_port_fallback(
    ports: &PortListing,
    configured_substring: &str,
    strict: bool,
    family: crate::device_protocol::DeviceFamily,
) -> Option<(String, String)> {
    let configured_matches = |names: &[String]| {
        names
            .iter()
            .any(|name| midi_probe::matches(name, configured_substring, strict))
    };
    if configured_matches(&ports.inputs) && configured_matches(&ports.outputs) {
        return None;
    }
    let default = family.default_port_substring();
    let single = |names: &[String]| -> Option<String> {
        let matches: Vec<&String> = names
            .iter()
            .filter(|name| midi_probe::matches(name, default, false))
            .collect();
        match matches.as_slice() {
            [only] => Some((*only).clone()),
            _ => None,
        }
    };
    Some((single(&ports.inputs)?, single(&ports.outputs)?))
}

/// Family whose default port name appears in `port_name`, if any.
pub(crate) fn family_of_port(port_name: &str) -> Option<crate::device_protocol::DeviceFamily> {
    use crate::device_protocol::DeviceFamily;
    [DeviceFamily::Td3, DeviceFamily::DonnerB1]
        .into_iter()
        .find(|family| midi_probe::matches(port_name, family.default_port_substring(), false))
}

/// The single compatible device present on the host: exactly one family
/// has ports, with exactly one input and one output. `None` when no family
/// or more than one family is present, or when a present family has
/// several ports of one direction (the user must choose).
pub(crate) fn detect_single_family(
    ports: &PortListing,
) -> Option<(crate::device_protocol::DeviceFamily, String, String)> {
    use crate::device_protocol::DeviceFamily;
    let mut found = None;
    for family in [DeviceFamily::Td3, DeviceFamily::DonnerB1] {
        let default = family.default_port_substring();
        let inputs: Vec<&String> = ports
            .inputs
            .iter()
            .filter(|name| midi_probe::matches(name, default, false))
            .collect();
        let outputs: Vec<&String> = ports
            .outputs
            .iter()
            .filter(|name| midi_probe::matches(name, default, false))
            .collect();
        if inputs.is_empty() && outputs.is_empty() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        match (inputs.as_slice(), outputs.as_slice()) {
            ([input], [output]) => found = Some((family, (*input).clone(), (*output).clone())),
            _ => return None,
        }
    }
    found
}

/// Port in `other_ports` that belongs to the same device as `name`: the
/// same exact name when present, otherwise the only port of the same
/// family. `None` when no unique partner exists.
pub(crate) fn partner_port(name: &str, other_ports: &[String]) -> Option<String> {
    if other_ports.iter().any(|candidate| candidate == name) {
        return Some(name.to_string());
    }
    let family = family_of_port(name)?;
    let matches: Vec<&String> = other_ports
        .iter()
        .filter(|candidate| midi_probe::matches(candidate, family.default_port_substring(), false))
        .collect();
    match matches.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

pub(crate) fn midi_selection_is_session_only(
    input: &Option<String>,
    output: &Option<String>,
) -> bool {
    match (input, output) {
        (Some(input), Some(output)) => input != output,
        _ => false,
    }
}
