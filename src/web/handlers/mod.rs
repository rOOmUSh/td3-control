//! API route handlers.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::rejection::JsonRejection;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::error::Td3Error;
use crate::formats;
use crate::midi_session::{establish_midi_session, DeviceClockSource, MidiSessionConfig};
use crate::td3_protocol;

use super::api_types::*;
use super::clock;
use super::config_storage;
use super::midi_channel::channel_status;
use super::state::{
    AppState, AuditionState, ClockState, ConfigState, MidiSession, MidiState, PlaybackState,
};
use super::user_config::{KeyboardConfig, ProgressionConfig, ScalesConfig, UserConfigFile};
use crate::midi_io::SysexSender;

// ---------------------------------------------------------------------------
// Error type for handlers
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    Conflict(String),
    Coded {
        status: StatusCode,
        code: &'static str,
        message: String,
    },
    Internal(String),
    NotFound(String),
    Midi(Td3Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message, code) = match &self {
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg.clone(), None),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, msg.clone(), None),
            AppError::Coded {
                status,
                code,
                message,
            } => (*status, message.clone(), Some((*code).to_string())),
            AppError::Internal(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg.clone(), None),
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg.clone(), None),
            AppError::Midi(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string(), None),
        };
        (
            status,
            Json(ErrorBody {
                error: message,
                code,
            }),
        )
            .into_response()
    }
}

impl From<Td3Error> for AppError {
    fn from(err: Td3Error) -> Self {
        AppError::Midi(err)
    }
}

pub(crate) fn json_payload<T>(
    payload: Result<Json<T>, JsonRejection>,
    name: &'static str,
) -> Result<T, AppError> {
    payload.map(|Json(req)| req).map_err(|err| {
        let mut message = String::from("invalid ");
        message.push_str(name);
        message.push_str(" JSON: ");
        message.push_str(&err.to_string());
        AppError::BadRequest(message)
    })
}

mod audition;
mod b1_live;
mod config;

pub(crate) use b1_live::prepare_b1_live;
mod connect;
mod device_control;
mod pattern;
mod scratch;
mod transport;

pub use audition::*;
pub use config::*;
pub use connect::*;
pub use device_control::*;
pub use pattern::*;
pub use scratch::*;
pub(crate) use transport::*;
