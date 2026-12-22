//! Typed metadata for the `TD3_CONFIG.env` keys exposed through the web
//! Settings UI.
//!
//! The table in `FIELDS` is the single source of truth for:
//!
//! - which keys the SETTINGS page lets the user edit
//! - what type / range / option-set each key accepts
//! - which Settings section each key belongs to
//! - what user-readable description is shown beside the input
//!
//! The ranges here are deliberately tighter than the loader ranges in
//! `app_env.rs`. The loader stays permissive for backward-compatibility
//! with hand-edited files; the UI refuses to *write* anything outside
//! the stricter ranges.

use crate::error::Td3Error;

/// A single editable config key.
pub struct FieldMeta {
    pub key: &'static str,
    pub section_id: &'static str,
    pub kind: FieldKind,
    pub description: &'static str,
}

/// Runtime type of a config field.
pub enum FieldKind {
    /// Non-empty text.
    String,
    /// Signed integer clamped to `[min, max]`.
    Integer { min: i64, max: i64 },
    /// Signed decimal clamped to `[min, max]`. Bounds are whole numbers;
    /// the value between them need not be. Used where the useful
    /// resolution is finer than one unit.
    Decimal { min: i64, max: i64 },
    /// Accepts `0/1/true/false/yes/no` (case-insensitive for load;
    /// the UI always sends `0` or `1`).
    Bool,
    /// Must match one of `options` (case-insensitive).
    Enum { options: &'static [&'static str] },
    /// A scale id from `config/scales-config.json` (or the embedded scales-defaults.json
    /// fallback). Validated as a non-empty string server-side; the UI enforces the
    /// dropdown choice.
    ScaleId,
}

/// A sidebar section group in the SETTINGS → CONFIG navigation.
pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
}

pub const SECTIONS: &[Section] = &[
    Section {
        id: "midi_device",
        title: "MIDI & DEVICE",
    },
    Section {
        id: "web_server",
        title: "WEB SERVER",
    },
    Section {
        id: "sequencer",
        title: "SEQUENCER DEFAULTS",
    },
    Section {
        id: "randomizer",
        title: "RANDOMIZER",
    },
    Section {
        id: "progression",
        title: "PROGRESSION",
    },
    Section {
        id: "library",
        title: "BANK & LIBRARY",
    },
    Section {
        id: "midi_export",
        title: "MIDI EXPORT",
    },
    Section {
        id: "pattern_export",
        title: "PATTERN EXPORT",
    },
    Section {
        id: "remote_sync",
        title: "REMOTE SYNC",
    },
];

/// Fields that only apply while another key holds a particular value.
///
/// Entries are `(field, depends on, required value)`. The Settings UI hides a
/// field whose condition is unmet, so the delay is shown either as a note
/// value or as a millisecond count, never both. Kept beside `FIELDS` rather
/// than on `FieldMeta` so the forty existing entries stay untouched.
pub const VISIBILITY: &[(&str, &str, &str)] = &[
    (
        "REMOTE_SYNC_START_DELAY_DIVISION",
        "REMOTE_SYNC_START_DELAY_MODE",
        "musical",
    ),
    (
        "REMOTE_SYNC_START_DELAY_MS",
        "REMOTE_SYNC_START_DELAY_MODE",
        "ms",
    ),
];

/// The key and value `field` depends on, if it has such a condition.
pub fn visibility_for(field: &str) -> Option<(&'static str, &'static str)> {
    VISIBILITY
        .iter()
        .find(|(key, _, _)| *key == field)
        .map(|(_, depends_on, equals)| (*depends_on, *equals))
}

pub const FIELDS: &[FieldMeta] = &[
    // --- MIDI & DEVICE ---
    FieldMeta {
        key: "MIDI_DEVICE_FAMILY",
        section_id: "midi_device",
        kind: FieldKind::Enum {
            options: &["td3", "b1"],
        },
        description: "Hardware family behind the MIDI ports: td3 (Behringer TD-3 / TD-3-MO) or b1 (Donner B1). Selects the SysEx protocol, pattern codec, slot addressing, and capabilities.",
    },
    FieldMeta {
        key: "MIDI_PORT_SUBSTRING",
        section_id: "midi_device",
        kind: FieldKind::String,
        description: "Substring used to identify the device MIDI input/output ports. The TD-3 reports TD-3, the Donner B1 reports DONNER B1.",
    },
    FieldMeta {
        key: "MIDI_STRICT_NAME_MATCH",
        section_id: "midi_device",
        kind: FieldKind::Bool,
        description: "If 1, requires an exact case-sensitive match for MIDI port names.",
    },
    FieldMeta {
        key: "MIDI_TIMEOUT_MS",
        section_id: "midi_device",
        kind: FieldKind::Integer { min: 100, max: 60_000 },
        description: "Timeout in milliseconds for MIDI SysEx request/response cycles.",
    },
    FieldMeta {
        key: "MIDI_RETRIES",
        section_id: "midi_device",
        kind: FieldKind::Integer { min: 0, max: 10 },
        description: "Retries on a failed MIDI probe or pattern download. Uploads are never retried.",
    },
    FieldMeta {
        key: "MIDI_DEVICE_CHANNEL",
        section_id: "midi_device",
        kind: FieldKind::Integer { min: 1, max: 16 },
        description: "MIDI channel (1-16) the TD-3 listens on. Used by NO-LIVE audition and note preview. LIVE playback is channel-independent.",
    },
    FieldMeta {
        key: "CLOCK_TRIM_PPM",
        section_id: "midi_device",
        kind: FieldKind::Decimal { min: -1000, max: 1000 },
        description: "Playback rate correction in parts per million, positive to run faster. 0 emits the exact musical rate. Fractions are honoured: 50.73 is a different setting from 51, and one whole ppm is 3.6 milliseconds per hour. The clock that times playback and the audio clock that records it are separate crystals, so a recording drifts against its own grid even when the timing is arithmetically perfect. This one global correction targets the audio interface it was measured against.",
    },
    FieldMeta {
        key: "CLOCK_TRIM_DEVICE",
        section_id: "midi_device",
        kind: FieldKind::String,
        description: "Advisory name of the audio input CLOCK_TRIM_PPM was measured against. It helps the launcher spot a changed interface but does not gate the global correction. Set by the launcher; leave as is when editing the trim by hand.",
    },
    FieldMeta {
        key: "CLOCK_PULSE_LOG",
        section_id: "midi_device",
        kind: FieldKind::Bool,
        description: "Diagnostic. Records when the LIVE clock handed each pulse to the MIDI port, into pulse-log-<start time>.tsv beside the program. Times are the performance counter, the same timeline an audio measurement uses, so the two files line up. It records when the port accepted the byte, not when the byte left the machine, which is why it is compared with a recording rather than trusted alone. The clock thread only pushes to a queue; the file is written by another thread and playback is unaffected.",
    },
    FieldMeta {
        key: "CLOCK_PULSE_LOG_EVERY",
        section_id: "midi_device",
        kind: FieldKind::Integer { min: 1, max: 10_000 },
        description: "How many pulses pass between recorded entries when CLOCK_PULSE_LOG is on. There are 24 pulses to a quarter note, so 24 records one entry per beat and 96 one per bar. Every pulse at 120 BPM is 48 entries a second, which is four million a day.",
    },

    // --- WEB SERVER ---
    FieldMeta {
        key: "WEB_PORT",
        section_id: "web_server",
        kind: FieldKind::Integer { min: 1, max: 65_535 },
        description: "The TCP port the web server will listen on.",
    },
    FieldMeta {
        key: "WEB_BIND",
        section_id: "web_server",
        kind: FieldKind::String,
        description: "Server bind address. 127.0.0.1 = local only, 0.0.0.0 = network reachable.",
    },
    FieldMeta {
        key: "UI_SCRATCH_PATTERN",
        section_id: "web_server",
        kind: FieldKind::String,
        description: "Scratch pattern slot, e.g. G1-P2A (Group 1-4, Pattern 1-8, Side A/B). WILL BE OVERWRITTEN during operation.",
    },
    FieldMeta {
        key: "UI_B1_SCRATCH_SLOT",
        section_id: "web_server",
        kind: FieldKind::Integer { min: 1, max: 128 },
        description: "Donner B1 scratch slot (1-128), used when MIDI_DEVICE_FAMILY is b1. WILL BE OVERWRITTEN during operation.",
    },
    FieldMeta {
        key: "UI_AUTO_CONNECT_TO_MIDI",
        section_id: "web_server",
        kind: FieldKind::Bool,
        description: "If 1, auto-connect to the TD-3 on page load.",
    },
    FieldMeta {
        key: "UI_AUTO_SET_LIVE_UPDATE",
        section_id: "web_server",
        kind: FieldKind::Bool,
        description: "If 1, every sequencer edit is sent immediately to the TD-3 scratch pattern.",
    },

    // --- SEQUENCER DEFAULTS ---
    FieldMeta {
        key: "UI_DEFAULT_BPM",
        section_id: "sequencer",
        kind: FieldKind::Integer { min: 20, max: 300 },
        description: "Initial BPM for the web UI transport and preview features.",
    },
    FieldMeta {
        key: "UI_DEFAULT_TRIPLET",
        section_id: "sequencer",
        kind: FieldKind::Bool,
        description: "Default state of the Triplet timing mode.",
    },
    FieldMeta {
        key: "UI_MAX_BANK_HISTORY_SIZE",
        section_id: "sequencer",
        kind: FieldKind::Integer { min: 1, max: 100_000 },
        description: "Maximum number of patterns the Bank History sidebar holds before discarding the oldest.",
    },

    // --- RANDOMIZER ---
    FieldMeta {
        key: "UI_RAND_DEFAULT_ROOT",
        section_id: "randomizer",
        kind: FieldKind::Integer { min: 0, max: 11 },
        description: "Default root note index (0=C, 1=C#, ..., 11=B).",
    },
    FieldMeta {
        key: "UI_RAND_DEFAULT_SCALE",
        section_id: "randomizer",
        kind: FieldKind::ScaleId,
        description: "Default scale name. Must match an id in config/scales-config.json (or scales-defaults.json) after normalization.",
    },
    FieldMeta {
        key: "UI_RAND_NOTE_PERCENT",
        section_id: "randomizer",
        kind: FieldKind::Integer { min: 0, max: 100 },
        description: "Default percentage of steps that will be active (note density).",
    },
    FieldMeta {
        key: "UI_RAND_SLIDE_PERCENT",
        section_id: "randomizer",
        kind: FieldKind::Integer { min: 0, max: 100 },
        description: "Default percentage of active steps that get a slide flag.",
    },
    FieldMeta {
        key: "UI_RAND_ACC_PERCENT",
        section_id: "randomizer",
        kind: FieldKind::Integer { min: 0, max: 100 },
        description: "Default percentage of active steps that get an accent flag.",
    },
    FieldMeta {
        key: "UI_RAND_UD_PERCENT",
        section_id: "randomizer",
        kind: FieldKind::Integer { min: 0, max: 100 },
        description: "Default percentage of steps that carry an UP/DOWN transpose flag. UP and DOWN are mutually exclusive; the randomizer picks one 50/50 per chosen step.",
    },

    // --- PROGRESSION ---
    FieldMeta {
        key: "PROGRESSION_NEXT_PATTERN_SAVE_STEP",
        section_id: "progression",
        kind: FieldKind::Integer { min: 0, max: 16 },
        description: "Step in the progression logic that triggers a pattern save to the local library.",
    },

    // --- BANK & LIBRARY ---
    FieldMeta {
        key: "LIBRARY_DATABASE_PATH",
        section_id: "library",
        kind: FieldKind::String,
        description: "Path to the SQLite file where the pattern library is stored.",
    },
    FieldMeta {
        key: "BACKUP_DIR_PATH",
        section_id: "library",
        kind: FieldKind::String,
        description: "Directory for temporary device backups created before UI sessions or bulk bank imports.",
    },
    FieldMeta {
        key: "PATTERN_SIDECAR_DIR",
        section_id: "library",
        kind: FieldKind::String,
        description: "Directory where per-pattern .syx sidecars are stored for duplicate detection.",
    },

    // --- MIDI EXPORT ---
    FieldMeta {
        key: "MIDI_EXPORT_CHANNEL",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: 1, max: 16 },
        description: "Default MIDI channel (1-16) for exported .mid files.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_PPQN",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: 24, max: 3840 },
        description: "Ticks Per Quarter Note resolution for exported MIDI files.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_OCTAVE_OFFSET",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: -60, max: 60 },
        description: "Semitone offset applied to notes during MIDI export.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_NORMAL_VELOCITY",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: 0, max: 127 },
        description: "MIDI velocity used for standard (non-accented) notes.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_ACCENT_VELOCITY",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: 0, max: 127 },
        description: "MIDI velocity used for accented notes.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_SLIDE_MODE",
        section_id: "midi_export",
        kind: FieldKind::Enum { options: &["td3", "generic", "none"] },
        description: "How slides are rendered in MIDI: td3 (overlapping notes), generic, or none.",
    },
    FieldMeta {
        key: "MIDI_EXPORT_LOOP_COUNT",
        section_id: "midi_export",
        kind: FieldKind::Integer { min: 1, max: 256 },
        description: "Default number of times the pattern loops in a single exported MIDI file.",
    },

    // --- PATTERN EXPORT ---
    FieldMeta {
        key: "UI_PATTERN_EXPORT_NAME_PROMPT",
        section_id: "pattern_export",
        kind: FieldKind::Bool,
        description: "If 1, asks for a pattern-set name before exporting patterns from the Main page.",
    },
    FieldMeta {
        key: "UI_PATTERN_EXPORT_BATCH_DELAY_MS",
        section_id: "pattern_export",
        kind: FieldKind::Integer { min: 0, max: 60_000 },
        description: "Pause in milliseconds between browser download batches of 10 patterns. Set to 0 to disable the pause.",
    },
    // --- REMOTE SYNC ---
    FieldMeta {
        key: "REMOTE_SYNC_START_DELAY_MODE",
        section_id: "remote_sync",
        kind: FieldKind::Enum {
            options: &["musical", "ms"],
        },
        description: "How the shared start instant is chosen with REMOTE sync on: musical picks a note value at the current tempo, ms uses a flat millisecond lead.",
    },
    FieldMeta {
        key: "REMOTE_SYNC_START_DELAY_DIVISION",
        section_id: "remote_sync",
        kind: FieldKind::Enum {
            options: &["1/8", "1/4", "1/2", "1bar", "2bars", "4bars"],
        },
        description: "Note value the start is scheduled ahead by in musical mode. 1bar is the previous fixed behaviour, which is 2 seconds at 120 BPM.",
    },
    FieldMeta {
        key: "REMOTE_SYNC_START_DELAY_MS",
        section_id: "remote_sync",
        kind: FieldKind::Integer { min: 0, max: 60000 },
        description: "Flat lead in milliseconds in ms mode. Measured delivery between two servers on one machine is about 3 ms, so this only has to cover the link plus a margin.",
    },
];

/// Look up the metadata for a known key. Returns `None` for unknown keys.
pub fn find(key: &str) -> Option<&'static FieldMeta> {
    FIELDS.iter().find(|f| f.key == key)
}

/// Validate a raw string value against its key's metadata.
///
/// Unknown keys are rejected - the write endpoint must never persist a key
/// that the Settings UI did not declare as editable.
pub fn validate_value(key: &str, raw: &str) -> Result<(), Td3Error> {
    let meta = find(key).ok_or_else(|| cli_err(format!("unknown config key '{}'", key)))?;
    match &meta.kind {
        FieldKind::String => validate_non_empty(key, raw)?,
        FieldKind::Integer { min, max } => validate_integer(key, raw, *min, *max)?,
        FieldKind::Decimal { min, max } => validate_decimal(key, raw, *min, *max)?,
        FieldKind::Bool => validate_bool(key, raw)?,
        FieldKind::Enum { options } => validate_enum(key, raw, options)?,
        FieldKind::ScaleId => validate_non_empty(key, raw)?,
    }
    // Per-key custom validators on top of the base type check.
    if key == "UI_SCRATCH_PATTERN" {
        crate::config::parse_pattern_address(raw)
            .map_err(|e| cli_err(format!("'{}': {}", key, e)))?;
    }
    Ok(())
}

fn validate_non_empty(key: &str, raw: &str) -> Result<(), Td3Error> {
    if raw.trim().is_empty() {
        return Err(cli_err(format!("'{}' cannot be empty", key)));
    }
    Ok(())
}

fn validate_decimal(key: &str, raw: &str, min: i64, max: i64) -> Result<(), Td3Error> {
    let parsed: f64 = raw.trim().parse().map_err(|_| {
        cli_err(format!(
            "'{}' must be a number in {}..={}, got '{}'",
            key, min, max, raw
        ))
    })?;
    if !parsed.is_finite() {
        return Err(cli_err(format!("'{}' must be a finite number", key)));
    }
    if parsed < min as f64 || parsed > max as f64 {
        return Err(cli_err(format!(
            "'{}' = {} out of range (expected {}..={})",
            key, parsed, min, max
        )));
    }
    Ok(())
}

fn validate_integer(key: &str, raw: &str, min: i64, max: i64) -> Result<(), Td3Error> {
    let parsed: i64 = raw.trim().parse().map_err(|_| {
        cli_err(format!(
            "'{}' must be an integer in {}..={}, got '{}'",
            key, min, max, raw
        ))
    })?;
    if parsed < min || parsed > max {
        return Err(cli_err(format!(
            "'{}' = {} out of range (expected {}..={})",
            key, parsed, min, max
        )));
    }
    Ok(())
}

fn validate_bool(key: &str, raw: &str) -> Result<(), Td3Error> {
    match raw.trim() {
        "0" | "1" | "true" | "false" | "TRUE" | "FALSE" | "yes" | "no" | "YES" | "NO" => Ok(()),
        other => Err(cli_err(format!(
            "'{}' must be 0/1 or true/false, got '{}'",
            key, other
        ))),
    }
}

fn validate_enum(key: &str, raw: &str, options: &[&str]) -> Result<(), Td3Error> {
    let v = raw.trim();
    if options.iter().any(|o| o.eq_ignore_ascii_case(v)) {
        Ok(())
    } else {
        Err(cli_err(format!(
            "'{}' must be one of {:?}, got '{}'",
            key, options, raw
        )))
    }
}

fn cli_err(msg: String) -> Td3Error {
    Td3Error::CliError(msg)
}
