//! Device family selection and typed pattern targets.
//!
//! The application exposes one set of pattern, transport, and audition
//! operations. This module names the hardware family behind a session and
//! the family-specific pattern address those operations act on.

mod family;
mod target;

pub use family::DeviceFamily;
pub use target::{DeviceTarget, TargetError, B1_BLOCK_COUNT};
