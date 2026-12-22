//! Launcher panel that measures the playback rate correction.
//!
//! The measurement runs on its own thread so the window stays live and
//! the run can be abandoned. Progress and the result travel back through
//! a shared cell rather than a channel, because the UI only ever wants
//! the latest state, never a backlog.
//!
//! Applying writes `CLOCK_TRIM_PPM` and `CLOCK_TRIM_DEVICE` to the env
//! file. The control process reads them at startup, so the correction is
//! in force from the next launch without any further step.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

use crate::audio_clock::{self, AudioInput, ClockMeasurement, MAX_SECONDS, MIN_SECONDS};
use crate::env_writer;

/// Offered when the field is empty or unparseable.
use crate::audio_clock::RECOMMENDED_SECONDS as DEFAULT_SECONDS;

#[derive(Default)]
struct Shared {
    progress: f64,
    result: Option<Result<ClockMeasurement, String>>,
    cancel: bool,
}

pub struct CalibrationState {
    inputs: Vec<AudioInput>,
    selected: Option<u32>,
    seconds_text: String,
    shared: Arc<Mutex<Shared>>,
    running: bool,
    /// Result kept after the thread ends, so it stays on screen until
    /// applied or replaced.
    finished: Option<Result<ClockMeasurement, String>>,
    measured_device: Option<String>,
    status: Option<String>,
    saved_ppm: f64,
    saved_device: String,
}

impl CalibrationState {
    pub fn new(saved_ppm: f64, saved_device: String) -> Self {
        let inputs = audio_clock::inputs();
        let selected = pick_initial(&inputs, &saved_device);
        Self {
            inputs,
            selected,
            seconds_text: format!("{}", DEFAULT_SECONDS as u32),
            shared: Arc::new(Mutex::new(Shared::default())),
            running: false,
            finished: None,
            measured_device: None,
            status: None,
            saved_ppm,
            saved_device,
        }
    }

    fn selected_input(&self) -> Option<&AudioInput> {
        let id = self.selected?;
        self.inputs.iter().find(|input| input.id == id)
    }

    fn seconds(&self) -> f64 {
        self.seconds_text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(DEFAULT_SECONDS)
            .clamp(MIN_SECONDS, MAX_SECONDS)
    }

    fn start(&mut self) {
        let Some(input) = self.selected_input().cloned() else {
            return;
        };
        let seconds = self.seconds();
        self.seconds_text = format!("{}", seconds as u32);
        self.finished = None;
        self.status = None;
        self.measured_device = Some(input.name.clone());

        let shared = Arc::new(Mutex::new(Shared::default()));
        self.shared = Arc::clone(&shared);
        self.running = true;

        thread::Builder::new()
            .name("td3-clock-calibration".into())
            .spawn(move || {
                let progress_cell = Arc::clone(&shared);
                let outcome = audio_clock::measure(input.id, seconds, move |fraction| {
                    let Ok(mut state) = progress_cell.lock() else {
                        return false;
                    };
                    state.progress = fraction;
                    !state.cancel
                });
                if let Ok(mut state) = shared.lock() {
                    state.result = Some(outcome);
                }
            })
            .ok();
    }

    fn cancel(&mut self) {
        if let Ok(mut state) = self.shared.lock() {
            state.cancel = true;
        }
    }

    /// Move any finished result out of the shared cell. Called each
    /// frame; cheap when nothing has changed.
    fn poll(&mut self) -> f64 {
        let mut progress = 0.0;
        let mut done = None;
        if let Ok(mut state) = self.shared.lock() {
            progress = state.progress;
            done = state.result.take();
        }
        if let Some(result) = done {
            self.running = false;
            self.finished = Some(result);
        }
        progress
    }

    fn apply(&mut self, env_path: &Path, measurement: ClockMeasurement) {
        let device = self.measured_device.clone().unwrap_or_default();
        let mut updates = HashMap::new();
        updates.insert(
            "CLOCK_TRIM_PPM".to_string(),
            format!("{:.2}", measurement.device_ppm),
        );
        updates.insert("CLOCK_TRIM_DEVICE".to_string(), device.clone());

        match env_writer::apply_updates(env_path, &updates) {
            Ok(()) => {
                self.saved_ppm = measurement.device_ppm;
                self.saved_device = device;
                self.finished = None;
                self.status = Some(format!(
                    "Saved {:+.2} ppm. It takes effect on the next start.",
                    measurement.device_ppm
                ));
            }
            Err(err) => {
                self.status = Some(format!("Could not write the config: {}", err));
            }
        }
    }
}

/// Prefer the input the stored trim was measured on, so re-measuring the
/// same rig needs no thought. Otherwise take the first real input.
fn pick_initial(inputs: &[AudioInput], saved_device: &str) -> Option<u32> {
    if !saved_device.is_empty() {
        if let Some(found) = audio_clock::uniquely_matching_input(inputs, saved_device) {
            return Some(found.id);
        }
    }
    inputs.first().map(|input| input.id)
}

/// Whether the stored trim was measured on an input that is no longer
/// the selected one, which makes it the wrong number for this rig.
fn device_changed(state: &CalibrationState) -> bool {
    if state.saved_ppm == 0.0 || state.saved_device.is_empty() {
        return false;
    }
    match (
        state.selected_input(),
        audio_clock::uniquely_matching_input(&state.inputs, &state.saved_device),
    ) {
        (Some(selected), Some(saved)) => selected.id != saved.id,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

pub fn render(ui: &mut eframe::egui::Ui, state: &mut CalibrationState, env_path: &Path) {
    use eframe::egui;

    ui.collapsing("Playback timing calibration", |ui| {
        ui.label(
            egui::RichText::new(
                "The clock that times playback and the audio clock that records it are \
                 separate crystals, so a long take creeps against its own grid. Measuring \
                 the difference lets playback match this interface.",
            )
            .small(),
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Calibrate once per audio interface change.")
                .strong()
                .color(egui::Color32::from_rgb(160, 90, 0)),
        );
        ui.add_space(6.0);

        if !audio_clock::available() {
            ui.colored_label(
                egui::Color32::from_rgb(160, 90, 0),
                format!(
                    "{} is not installed beside this program, so nothing can be measured here. \
                     CLOCK_TRIM_PPM can still be set by hand in the config file.",
                    audio_clock::TOOL_NAME
                ),
            );
            return;
        }
        if state.inputs.is_empty() {
            ui.colored_label(
                egui::Color32::from_rgb(160, 90, 0),
                "No audio inputs found. Connect the interface the TD-3 is recorded through.",
            );
            return;
        }

        let progress = state.poll();

        ui.horizontal(|ui| {
            ui.label("Audio input:");
            let selected_label = state
                .selected_input()
                .map(|input| input.name.clone())
                .unwrap_or_else(|| "select".to_string());
            egui::ComboBox::from_id_salt("clock-trim-input")
                .selected_text(selected_label)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for input in &state.inputs {
                        ui.selectable_value(&mut state.selected, Some(input.id), &input.name);
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("Seconds:");
            ui.add_enabled(
                !state.running,
                egui::TextEdit::singleline(&mut state.seconds_text).desired_width(60.0),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{:.0} to {:.0}. Below {:.0} a run scatters more than a stored value drifts, \
                     so it makes a good one worse.",
                    MIN_SECONDS, MAX_SECONDS, DEFAULT_SECONDS
                ))
                .small(),
            );
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if state.running {
                if ui.button("Cancel").clicked() {
                    state.cancel();
                }
                ui.add(egui::ProgressBar::new(progress as f32).desired_width(220.0));
            } else {
                let can_measure = state.selected_input().is_some();
                if ui
                    .add_enabled(can_measure, egui::Button::new("Measure"))
                    .clicked()
                {
                    state.start();
                }
                ui.label(
                    egui::RichText::new(if state.saved_device.is_empty() {
                        format!("stored: {:+.2} ppm", state.saved_ppm)
                    } else {
                        format!(
                            "stored: {:+.2} ppm, measured on {}",
                            state.saved_ppm, state.saved_device
                        )
                    })
                    .small(),
                );
            }
        });

        if device_changed(state) {
            ui.colored_label(
                egui::Color32::from_rgb(160, 90, 0),
                "The stored value was measured on a different input. Measure again.",
            );
        }

        if let Some(result) = state.finished.clone() {
            ui.add_space(6.0);
            match result {
                Ok(measurement) => {
                    ui.label(format!(
                        "This input runs {:+.2} ppm against the playback clock (+/- {:.2}).",
                        measurement.device_ppm, measurement.uncertainty_ppm
                    ));
                    ui.label(
                        egui::RichText::new(if measurement.piece_spread_ppm.is_finite() {
                            format!(
                                "{} reads, scatter {:.2} ms, the run's own stretches spread \
                                 {:.2} ppm",
                                measurement.reads,
                                measurement.scatter_ms,
                                measurement.piece_spread_ppm
                            )
                        } else {
                            format!(
                                "{} reads, scatter {:.2} ms, too short to check for steadiness",
                                measurement.reads, measurement.scatter_ms
                            )
                        })
                        .small(),
                    );
                    if measurement.uncertainty_ppm > measurement.device_ppm.abs() {
                        ui.colored_label(
                            egui::Color32::from_rgb(160, 90, 0),
                            "The result is smaller than its own uncertainty. Measure for longer, \
                             or leave the trim at 0.",
                        );
                    }
                    if ui
                        .button(format!("Apply {:+.2} ppm", measurement.device_ppm))
                        .clicked()
                    {
                        state.apply(env_path, measurement);
                    }
                }
                Err(message) => {
                    ui.colored_label(egui::Color32::from_rgb(204, 41, 54), message);
                }
            }
        }

        if let Some(status) = &state.status {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(status).strong());
        }
    });
}
