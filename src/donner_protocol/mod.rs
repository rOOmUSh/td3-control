//! Donner B1 SysEx protocol layer.
//!
//! Owns the B1 frame shape, the message builders and parsers, and the
//! request/response exchanges used by session, backup, and transfer code.
//! No B1 protocol byte is interpreted outside this module tree.

mod error;
mod exchange;
mod frame;
mod messages;
mod session;
mod settings;
mod transfer;

pub use error::DonnerError;
pub use frame::build_frame;
pub use messages::{
    pattern_data_frame, ClockSourceValue, FirmwareVersion, MultiTriggerValue, CMD_SETTINGS_RESPONSE,
};
pub use session::{probe_b1, B1DeviceInfo};
pub use settings::{SettingsSnapshot, SETTINGS_DATA_LEN};
pub use transfer::{
    read_pattern_body, read_settings, set_clock_source, set_multi_trigger, write_pattern_verified,
    WriteOutcome,
};

#[cfg(test)]
pub use frame::{parse_frame, B1_PREFIX};
#[cfg(test)]
pub use messages::{
    clock_source_write, multi_trigger_write, parse_pattern_data, parse_version_response,
    parse_write_ack, pattern_read_request, settings_read_request, version_request,
};
#[cfg(test)]
pub use settings::parse_settings_response;
