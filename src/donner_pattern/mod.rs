//! Donner B1 pattern codec.
//!
//! Layers, lowest first:
//! - `body`: the 63-byte Pattern Data body, its checksum, and 7-bit packing
//! - `image`: the 52-byte raw payload as typed cells and metadata
//! - `encode`: application `Pattern` to a B1 image
//! - `decode`: B1 image back to an application `Pattern`

mod body;
mod decode;
mod encode;
mod image;

pub use body::{PatternBody, BODY_LEN};
pub use decode::image_to_pattern;
pub use encode::pattern_to_image;
pub use image::B1Image;

#[cfg(test)]
pub use body::{checksum, RAW_PAYLOAD_LEN};
#[cfg(test)]
pub use encode::{DEFAULT_GATE_VALUE, TIE_TERMINAL_GATE_VALUE};
#[cfg(test)]
pub use image::{B1Cell, FLAG_ACCENT, FLAG_RATCHET, FLAG_REST, FLAG_SLIDE, STEP_COUNT};
