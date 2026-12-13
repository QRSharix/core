//! QRSharix's core in Rust: air-gapped transfer by animated QR codes with an
//! LT fountain code, wire-compatible with the QRSharix web app (frame protocol
//! version 3). See the specification repository for the requirements.

pub mod frame;
pub mod lt;
pub mod qr;
pub mod transfer;

pub use frame::{Compression, Frame, FrameError, PROTOCOL_VERSION};
pub use qr::{Matrix, Preset};
pub use transfer::{DEFAULT_BLOCK_SIZE, Received, Receiver, Sender, TransferError};
