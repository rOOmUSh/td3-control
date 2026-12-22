use std::fs;
use std::io;
use std::path::Path;

use crate::device_protocol::DeviceFamily;
use crate::error::Td3Error;
use crate::formats::mid::MidiSlideMode;

use super::parse::parse_env;
use super::template::{write_template, DEFAULT_TEMPLATE};

/// Fully resolved runtime config. Every field is typed and validated at load.
#[derive(Debug, Clone)]
pub struct AppEnv {
    /// Hardware family behind the configured MIDI ports.
    pub midi_device_family: DeviceFamily,
    pub midi_port_substring: String,
    pub midi_strict_name_match: bool,
    pub midi_timeout_ms: u64,
    pub midi_retries: u32,
    pub midi_device_channel: u8,

    /// Rate correction applied to every scheduled time, in parts per
    /// million, positive to run faster. Zero emits the exact musical
    /// rate.
    ///
    /// The performance counter that times playback and the audio clock
    /// that records it are separate oscillators, so a recording drifts
    /// against its own grid even when the arithmetic is exact. The value
    /// is measured against one audio interface and belongs to that
    /// interface: on any other it is wrong, usually by more than the
    /// error it was correcting.
    pub clock_trim_ppb: i32,
    /// Audio input the trim was measured against, so a changed interface
    /// can be reported rather than silently trusted. Empty when the trim
    /// was set by hand or never measured.
    pub clock_trim_device: String,
    /// Whether the LIVE clock records when each pulse was handed to the
    /// port. Diagnostic, off by default, and it never changes what is
    /// sent or when.
    pub clock_pulse_log: bool,
    /// Only pulses whose number divides by this are recorded. At 24
    /// pulses per quarter note, 24 gives one entry per beat.
    pub clock_pulse_log_every: u64,

    pub web_port: u16,
    pub web_bind: String,
    pub ui_scratch_pattern: String,
    /// Donner B1 scratch slot, human number 1..=128.
    pub ui_b1_scratch_slot: u16,
    pub ui_auto_connect_to_midi: bool,
    pub ui_auto_set_live_update: bool,

    pub ui_default_bpm: u32,
    pub ui_default_triplet: bool,
    pub ui_max_bank_history_size: u32,
    pub ui_pattern_export_name_prompt: bool,
    pub ui_pattern_export_batch_delay_ms: u32,
    /// How the shared start instant is chosen with REMOTE sync on:
    /// `musical` for a note value at the current tempo, `ms` for a flat lead.
    pub remote_sync_start_delay_mode: String,
    /// Note value used in `musical` mode: 1/8, 1/4, 1/2, 1bar, 2bars, 4bars.
    pub remote_sync_start_delay_division: String,
    /// Flat lead in milliseconds used in `ms` mode.
    pub remote_sync_start_delay_ms: u32,

    pub ui_rand_default_root: u8,
    pub ui_rand_default_scale: String,
    pub ui_rand_note_percent: u8,
    pub ui_rand_slide_percent: u8,
    pub ui_rand_acc_percent: u8,
    pub ui_rand_ud_percent: u8,

    pub progression_next_pattern_save_step: u32,

    pub library_database_path: String,
    pub backup_dir_path: String,
    pub pattern_sidecar_dir: String,

    pub midi_export_channel: u8,
    pub midi_export_ppqn: u16,
    pub midi_export_octave_offset: i8,
    pub midi_export_normal_velocity: u8,
    pub midi_export_accent_velocity: u8,
    pub midi_export_slide_mode: MidiSlideMode,
    pub midi_export_loop_count: u32,
}

impl AppEnv {
    /// Load `AppEnv` from `path`.
    ///
    /// If the file does not exist, the bundled template is written to that path
    /// and the template values are used.
    pub fn load_or_create(path: &Path) -> Result<(AppEnv, bool), Td3Error> {
        let safe_path = crate::path_safety::require_safe_user_path(path)?;
        match fs::read_to_string(&safe_path) {
            Ok(user_content) => {
                let env = parse_env(&user_content, Some(DEFAULT_TEMPLATE))?;
                Ok((env, false))
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                write_template(&safe_path)?;
                let env = parse_env(DEFAULT_TEMPLATE, None)?;
                Ok((env, true))
            }
            Err(err) => Err(Td3Error::Io(err)),
        }
    }

    /// Build the in-memory defaults from the bundled template.
    #[allow(dead_code)]
    pub fn from_template() -> Result<AppEnv, Td3Error> {
        parse_env(DEFAULT_TEMPLATE, None)
    }

    /// Build from explicit config text, so a test can vary one key
    /// without writing a file. Production always loads the file or the
    /// bundled template.
    #[cfg(test)]
    pub(crate) fn from_str(content: &str) -> Result<AppEnv, Td3Error> {
        parse_env(content, None)
    }
}
