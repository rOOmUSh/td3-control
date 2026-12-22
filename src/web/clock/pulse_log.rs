//! Record when each MIDI clock pulse was handed to the port.
//!
//! Diagnostic only, and off unless a path is configured. It exists so a
//! long run can be taken apart afterwards: what the scheduler intended,
//! what the audio interface's clock was doing at the same moment, and
//! what the hardware actually played are three different things, and
//! only the first is visible from inside this program.
//!
//! Times are the performance counter in seconds, which is the same
//! timeline an audio capture reports its device position against. The
//! two logs therefore join on time without either knowing about the
//! other.
//!
//! What this log does not say is when the byte left the machine. It
//! records the moment the port accepted it, so USB and driver
//! buffering sit outside. That difference is the point of comparing it
//! with a recording rather than trusting it alone.
//!
//! The clock thread must never wait on a disk. Entries go to a bounded
//! channel and a writer thread does the file work; when the channel is
//! full an entry is dropped rather than queued, and the gap shows in
//! the pulse numbers because they are written out.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::thread;

use crate::error::Td3Error;

/// Bumped when a column changes meaning.
const FORMAT: u32 = 1;

/// Entries held for the writer before the clock thread starts dropping
/// them. At one entry per beat this is over an hour of backlog, which no
/// healthy writer will ever reach.
const QUEUE: usize = 8192;

/// Lines written before the file is flushed. A crash costs at most this
/// many, and the writer touches the disk rarely.
const FLUSH_EVERY: usize = 64;

static ENABLED: AtomicBool = AtomicBool::new(false);
static EVERY: AtomicU64 = AtomicU64::new(24);

/// Take the setting from the config, once at startup.
///
/// Held process wide rather than threaded through the transport, which
/// is how the playback rate correction is carried for the same reason:
/// the clock thread is several layers below anything that has read a
/// config file.
pub(crate) fn configure(enabled: bool, every: u64) {
    ENABLED.store(enabled, Ordering::Release);
    EVERY.store(every.max(1), Ordering::Release);
}

/// Open a log for a run, or nothing when the setting is off.
///
/// A diagnostic that cannot open its file says so and steps aside.
/// Playback is never held up by it.
pub(crate) fn start_if_enabled() -> Option<PulseLog> {
    if !ENABLED.load(Ordering::Acquire) {
        return None;
    }
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = std::path::PathBuf::from(format!("pulse-log-{}.tsv", started));
    match PulseLog::start(&path, EVERY.load(Ordering::Acquire)) {
        Ok(log) => {
            log::info!("clock: recording pulses to {}", path.display());
            Some(log)
        }
        Err(error) => {
            log::warn!("clock: no pulse log this run: {}", error);
            None
        }
    }
}

pub(crate) struct PulseLog {
    /// Only pulses whose number divides by this are recorded. At 24
    /// pulses per quarter note, 24 gives one entry per beat.
    every: u64,
    entries: SyncSender<Entry>,
}

struct Entry {
    pulse: u64,
    host_s: f64,
    centibpm: u32,
}

impl PulseLog {
    /// Open the log and start its writer.
    ///
    /// The header records what the numbers mean, so a file found later
    /// needs nothing else to be read.
    pub(crate) fn start(path: &Path, every: u64) -> Result<Self, Td3Error> {
        let every = every.max(1);
        let file = File::create(path).map_err(|error| {
            Td3Error::Other(format!(
                "could not create the pulse log {}: {}",
                path.display(),
                error
            ))
        })?;
        let mut out = BufWriter::new(file);
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        writeln!(out, "# td3-control pulse log {}", FORMAT)
            .and_then(|_| writeln!(out, "# started_unix\t{}", started))
            .and_then(|_| writeln!(out, "# ppqn\t24"))
            .and_then(|_| writeln!(out, "# every\t{}", every))
            .and_then(|_| writeln!(out, "pulse\thost_s\tcentibpm"))
            .map_err(|error| {
                Td3Error::Other(format!(
                    "could not write the pulse log {}: {}",
                    path.display(),
                    error
                ))
            })?;

        let (entries, receiver) = sync_channel::<Entry>(QUEUE);
        let name = path.display().to_string();
        thread::Builder::new()
            .name("td3-pulse-log".into())
            .spawn(move || {
                let mut since_flush = 0usize;
                // Ends when the clock thread drops its sender, which is
                // when the runner stops.
                for entry in receiver {
                    if writeln!(
                        out,
                        "{}\t{:.6}\t{}",
                        entry.pulse, entry.host_s, entry.centibpm
                    )
                    .is_err()
                    {
                        log::warn!("pulse log: write failed, stopping the log for {}", name);
                        return;
                    }
                    since_flush += 1;
                    if since_flush >= FLUSH_EVERY {
                        since_flush = 0;
                        let _ = out.flush();
                    }
                }
                let _ = out.flush();
            })
            .map_err(|error| {
                Td3Error::Other(format!("could not start the pulse log writer: {}", error))
            })?;

        Ok(PulseLog { every, entries })
    }

    /// Record one pulse. Called from the clock thread, so it does no
    /// work beyond a division, a counter read and a channel push, and it
    /// never blocks.
    pub(crate) fn record(&self, pulse: u64, centibpm: u32) {
        if !records(pulse, self.every) {
            return;
        }
        let entry = Entry {
            pulse,
            host_s: host_seconds(),
            centibpm,
        };
        match self.entries.try_send(entry) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {}
        }
    }
}

/// Whether this pulse is one of the ones kept.
///
/// Pulse zero is always kept, so a log always starts at a known musical
/// position rather than wherever the division first lands.
pub(crate) fn records(pulse: u64, every: u64) -> bool {
    every <= 1 || pulse.is_multiple_of(every)
}

/// Seconds on the performance counter.
///
/// The same timeline a Windows audio capture reports its device
/// position against, so a pulse log and a clock recording line up
/// without a shared anchor.
#[cfg(windows)]
fn host_seconds() -> f64 {
    use windows_sys::Win32::System::Performance::{
        QueryPerformanceCounter, QueryPerformanceFrequency,
    };
    let mut counter = 0i64;
    let mut frequency = 0i64;
    unsafe {
        if QueryPerformanceCounter(&mut counter) == 0
            || QueryPerformanceFrequency(&mut frequency) == 0
            || frequency == 0
        {
            return 0.0;
        }
    }
    counter as f64 / frequency as f64
}

/// Elsewhere the counter has no shared origin with an audio capture,
/// because none is implemented on those platforms. The log is still
/// internally consistent, so intervals inside it mean what they say.
#[cfg(not(windows))]
fn host_seconds() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64()
}
