use super::*;

pub(crate) fn validate_group(patgroup: u8) -> Result<u8, AppError> {
    if !(1..=4).contains(&patgroup) {
        return Err(AppError::BadRequest(format!(
            "patgroup must be 1-4, got {}",
            patgroup
        )));
    }
    Ok(patgroup - 1)
}

pub(crate) fn validate_pattern(pattern: u8, side: &str) -> Result<(u8, u8), AppError> {
    if !(1..=8).contains(&pattern) {
        return Err(AppError::BadRequest(format!(
            "pattern must be 1-8, got {}",
            pattern
        )));
    }
    let side = match side.to_uppercase().as_str() {
        "A" => 0u8,
        "B" => 1u8,
        _ => {
            return Err(AppError::BadRequest(format!(
                "side must be A or B, got '{}'",
                side
            )));
        }
    };
    Ok((pattern - 1, side))
}

/// Resolve the request address for the connected family.
///
/// TD-3: `patgroup`, `pattern`, and `side` are all required and validated
/// with the existing rules; `b1_slot` must be absent. Donner B1: `b1_slot`
/// is required and must be 1..=128; the TD-3 fields must be absent. A
/// request carrying the other family's address is rejected before any
/// MIDI traffic.
pub(crate) fn resolve_target(
    family: crate::device_protocol::DeviceFamily,
    patgroup: Option<u8>,
    pattern: Option<u8>,
    side: Option<&str>,
    b1_slot: Option<u16>,
) -> Result<crate::device_protocol::DeviceTarget, AppError> {
    use crate::device_protocol::{DeviceFamily, DeviceTarget};
    match family {
        DeviceFamily::Td3 => {
            if b1_slot.is_some() {
                return Err(AppError::BadRequest(
                    "b1_slot is not a TD-3 address; use patgroup, pattern, and side".into(),
                ));
            }
            let (Some(patgroup), Some(pattern), Some(side)) = (patgroup, pattern, side) else {
                return Err(AppError::BadRequest(
                    "TD-3 address needs patgroup, pattern, and side".into(),
                ));
            };
            let patgroup = validate_group(patgroup)?;
            let (slot, side) = validate_pattern(pattern, side)?;
            DeviceTarget::td3(patgroup, slot, side).map_err(|e| AppError::BadRequest(e.to_string()))
        }
        DeviceFamily::DonnerB1 => {
            if patgroup.is_some() || pattern.is_some() || side.is_some() {
                return Err(AppError::BadRequest(
                    "patgroup, pattern, and side are TD-3 addresses; a Donner B1 session needs b1_slot"
                        .into(),
                ));
            }
            let Some(slot) = b1_slot else {
                return Err(AppError::BadRequest(
                    "Donner B1 address needs b1_slot (1-128)".into(),
                ));
            };
            DeviceTarget::b1_slot(u32::from(slot)).map_err(|e| AppError::BadRequest(e.to_string()))
        }
    }
}

pub(crate) fn pattern_to_web(pattern: &crate::pattern::Pattern) -> WebPattern {
    WebPattern::from_pattern(pattern)
}

pub(crate) fn web_to_pattern(web: &WebPattern) -> Result<crate::pattern::Pattern, AppError> {
    web.to_pattern()
        .map_err(|err| AppError::BadRequest(err.to_string()))
}
