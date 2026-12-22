//! Run the measuring tool and read what it reports.
//!
//! The tool is a separate program that ships beside this one. It is not
//! part of this build and not required by it: without it the correction
//! is set by hand in the config file, which is all this application
//! needs to apply one.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use super::protocol::{self, Line, PROTOCOL};
use super::{AudioInput, ClockMeasurement, MAX_SECONDS, MIN_SECONDS};

/// Executable looked for beside this one.
#[cfg(windows)]
pub const TOOL_NAME: &str = "clock-analyzer.exe";
#[cfg(not(windows))]
pub const TOOL_NAME: &str = "clock-analyzer";

/// Where the tool is, if it is installed.
pub fn path() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.join(TOOL_NAME);
    beside.is_file().then_some(beside)
}

fn missing() -> String {
    format!(
        "{} was not found beside this program. Install it to measure, or set CLOCK_TRIM_PPM by \
         hand in the config file.",
        TOOL_NAME
    )
}

/// Start the tool, with its output captured and its input closed so it
/// can never wait on a console that is not there.
fn spawn(arguments: &[String]) -> Result<Child, String> {
    let tool = path().ok_or_else(missing)?;
    Command::new(&tool)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("could not start {}: {}", TOOL_NAME, error))
}

/// Kill the child and reap it, so no process is left behind when a run
/// is abandoned or its output stops making sense.
fn stop(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn inputs() -> Vec<AudioInput> {
    let Ok(mut child) = spawn(&["--list".into(), "--porcelain".into()]) else {
        return Vec::new();
    };
    let Some(stdout) = child.stdout.take() else {
        stop(child);
        return Vec::new();
    };

    let mut found = Vec::new();
    let mut agreed = false;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else {
            stop(child);
            return Vec::new();
        };
        match protocol::parse(&line) {
            Some(Line::Version(version)) => {
                if version != PROTOCOL {
                    break;
                }
                agreed = true;
            }
            Some(Line::Input(input)) if agreed => found.push(input),
            _ => {}
        }
    }
    match child.wait() {
        Ok(status) if status.success() && agreed => found,
        _ => Vec::new(),
    }
}

pub fn measure<F>(device: u32, seconds: f64, mut progress: F) -> Result<ClockMeasurement, String>
where
    F: FnMut(f64) -> bool,
{
    if !seconds.is_finite() || !(MIN_SECONDS..=MAX_SECONDS).contains(&seconds) {
        return Err(format!(
            "measurement length must be between {:.0} and {:.0} seconds",
            MIN_SECONDS, MAX_SECONDS
        ));
    }
    let mut child = spawn(&[
        "--device".into(),
        device.to_string(),
        "--seconds".into(),
        format!("{:.0}", seconds),
        "--porcelain".into(),
    ])?;
    let Some(stdout) = child.stdout.take() else {
        stop(child);
        return Err(format!("{} produced no output", TOOL_NAME));
    };

    let mut agreed = false;
    let mut outcome: Option<Result<ClockMeasurement, String>> = None;

    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                stop(child);
                return Err(format!("could not read {} output: {}", TOOL_NAME, error));
            }
        };
        match protocol::parse(&line) {
            Some(Line::Version(version)) => {
                if version != PROTOCOL {
                    stop(child);
                    return Err(format!(
                        "{} speaks version {} and this build understands {}. Install the matching \
                         version, or set CLOCK_TRIM_PPM by hand.",
                        TOOL_NAME, version, PROTOCOL
                    ));
                }
                agreed = true;
            }
            // Nothing is believed before the tool has named a version
            // this build knows how to read.
            _ if !agreed => {}
            Some(Line::Progress(fraction)) => {
                if !progress(fraction) {
                    stop(child);
                    return Err("measurement cancelled".to_string());
                }
            }
            Some(Line::Result(measurement)) => {
                if outcome.is_some() {
                    stop(child);
                    return Err(format!("{} reported more than one outcome", TOOL_NAME));
                }
                outcome = Some(Ok(*measurement));
            }
            Some(Line::Error(message)) => {
                if outcome.is_some() {
                    stop(child);
                    return Err(format!("{} reported more than one outcome", TOOL_NAME));
                }
                outcome = Some(Err(message));
            }
            _ => {}
        }
    }

    let status = child
        .wait()
        .map(|code| (code.success(), code.to_string()))
        .map_err(|error| format!("could not wait for {}: {}", TOOL_NAME, error));
    finalize_measurement(outcome, status)
}

pub(crate) fn finalize_measurement(
    outcome: Option<Result<ClockMeasurement, String>>,
    status: Result<(bool, String), String>,
) -> Result<ClockMeasurement, String> {
    match status {
        Err(error) => Err(error),
        Ok((false, display)) => match outcome {
            Some(Err(message)) => Err(message),
            _ => Err(format!(
                "{} failed after reporting output ({})",
                TOOL_NAME, display
            )),
        },
        Ok((true, _)) => {
            outcome.unwrap_or_else(|| Err(format!("{} stopped without a result", TOOL_NAME)))
        }
    }
}
