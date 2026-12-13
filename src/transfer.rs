//! A transfer: content, compression, integrity and frames (DATA, SEND-001, RECV-001).

use std::fmt;

use sha2::{Digest, Sha256};

use crate::frame::{Compression, FLAG_TEXT, Frame, FrameError, overhead};
use crate::lt;
use crate::qr::Preset;

/// The block size QRSharix's sender asks for by default.
pub const DEFAULT_BLOCK_SIZE: usize = 250;

/// Why a transfer cannot be made or rebuilt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransferError {
    /// A frame does not parse.
    Frame(FrameError),
    /// The content is larger than the protocol's 32-bit sizes.
    TooLarge,
    /// The frames announce a compressed size above the caller's limit (SAFE-002).
    OverLimit(u32),
    /// The decompressed content's SHA-256 differs from the frames' (DATA-003).
    DigestMismatch,
    /// The compressed content does not inflate.
    Inflate,
    /// No room for a symbol in a QR code of this capacity.
    NoRoom,
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Frame(e) => write!(f, "{e}"),
            Self::TooLarge => write!(f, "content larger than 4 GiB"),
            Self::OverLimit(size) => write!(f, "announced compressed size {size} above the limit"),
            Self::DigestMismatch => write!(f, "SHA-256 of the rebuilt content differs"),
            Self::Inflate => write!(f, "compressed content does not inflate"),
            Self::NoRoom => write!(f, "the QR capacity leaves no room for a symbol"),
        }
    }
}

impl std::error::Error for TransferError {}

impl From<FrameError> for TransferError {
    fn from(e: FrameError) -> Self {
        Self::Frame(e)
    }
}

/// Raw DEFLATE, or the content as is when that is not smaller (DATA-001).
#[must_use]
pub fn compress(content: &[u8]) -> (Vec<u8>, Compression) {
    if content.is_empty() {
        return (Vec::new(), Compression::None);
    }
    let deflated = miniz_oxide::deflate::compress_to_vec(content, 9);
    if deflated.len() >= content.len() {
        (content.to_vec(), Compression::None)
    } else {
        (deflated, Compression::Deflate)
    }
}

/// The block size QRSharix picks (SEND-001): the requested size, at most the
/// capacity left by the frame overhead, halved under two source blocks.
#[must_use]
pub fn block_size(requested: usize, capacity: usize, filename_len: usize, compressed_len: usize) -> usize {
    let max = capacity.saturating_sub(overhead(filename_len)).max(1);
    let mut size = requested.min(max);
    if compressed_len > 0 && compressed_len < size * 2 {
        size = (compressed_len / 2).max(1);
    }
    size
}

/// The sending side of a transfer.
pub struct Sender {
    template: Frame,
    encoder: lt::Encoder,
}

impl Sender {
    /// Prepare `content` for frames that fit `preset`'s largest QR code.
    ///
    /// # Errors
    /// When the content or the name is too large for the protocol.
    pub fn new(
        content: &[u8],
        filename: &str,
        is_text: bool,
        preset: Preset,
        requested: usize,
    ) -> Result<Self, TransferError> {
        Self::with_capacity(content, filename, is_text, preset.capacity(), requested)
    }

    /// Prepare `content` for frames of at most `capacity` bytes.
    ///
    /// # Errors
    /// When the content or the name is too large for the protocol, or the capacity too small.
    pub fn with_capacity(
        content: &[u8],
        filename: &str,
        is_text: bool,
        capacity: usize,
        requested: usize,
    ) -> Result<Self, TransferError> {
        if capacity <= overhead(filename.len()) {
            return Err(TransferError::NoRoom);
        }
        let digest: [u8; 32] = Sha256::digest(content).into();
        let (compressed, compression) = compress(content);
        let size = block_size(requested, capacity, filename.len(), compressed.len());
        let template = Frame {
            flags: if is_text { FLAG_TEXT } else { 0 },
            metadata_hash: [digest[0], digest[1], digest[2], digest[3]],
            block_size: u16::try_from(size).map_err(|_| TransferError::NoRoom)?,
            compressed_size: u32::try_from(compressed.len()).map_err(|_| TransferError::TooLarge)?,
            compression,
            symbol_id: 0,
            filename: filename.to_owned(),
            file_size: u32::try_from(content.len()).map_err(|_| TransferError::TooLarge)?,
            sha256: digest,
            payload: Vec::new(),
        };
        template.to_bytes()?;
        Ok(Self { template, encoder: lt::Encoder::new(&compressed, size) })
    }

    /// The frame of index `index` (from 0; its symbol identifier is `index + 1`).
    #[must_use]
    pub fn frame(&self, index: u32) -> Frame {
        Frame {
            symbol_id: index.wrapping_add(1).max(1),
            payload: self.encoder.encode(u64::from(index)),
            ..self.template.clone()
        }
    }

    /// The serialised frame of index `index`.
    #[must_use]
    pub fn frame_bytes(&self, index: u32) -> Vec<u8> {
        // The name's length was checked in `with_capacity`.
        self.frame(index).to_bytes().unwrap_or_default()
    }

    /// The transfer's metadata, as every frame carries it.
    #[must_use]
    pub fn metadata(&self) -> &Frame {
        &self.template
    }

    /// The number of source blocks.
    #[must_use]
    pub fn source_block_count(&self) -> usize {
        self.encoder.source_block_count()
    }
}

/// A rebuilt transfer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    /// The content.
    pub content: Vec<u8>,
    /// The file name.
    pub filename: String,
    /// Whether the content is text.
    pub is_text: bool,
}

/// The receiving side of a transfer (RECV-001).
pub struct Receiver {
    limit: u32,
    first: Option<Frame>,
    decoder: Option<lt::Decoder>,
    seen: std::collections::HashSet<u32>,
}

impl Receiver {
    /// A receiver refusing transfers above `limit` compressed bytes (SAFE-002).
    #[must_use]
    pub fn new(limit: u32) -> Self {
        Self { limit, first: None, decoder: None, seen: std::collections::HashSet::new() }
    }

    /// Add a frame's bytes; frames of another transfer and repeats are ignored.
    /// Returns the content once rebuilt and verified.
    ///
    /// # Errors
    /// When the frame does not parse, the first frame is over the limit, or the
    /// rebuilt content does not verify.
    pub fn add(&mut self, bytes: &[u8]) -> Result<Option<Received>, TransferError> {
        let frame = Frame::parse(bytes)?;
        if frame.flags & crate::frame::FLAG_WIREHAIR != 0 || frame.symbol_id == 0 {
            return Ok(None);
        }
        if self.first.is_none() {
            if frame.compressed_size > self.limit {
                return Err(TransferError::OverLimit(frame.compressed_size));
            }
            self.decoder = Some(lt::Decoder::new(frame.compressed_size as usize, usize::from(frame.block_size)));
            self.first = Some(Frame { payload: Vec::new(), ..frame.clone() });
        }
        let Some(first) = &self.first else { return Ok(None) };
        if frame.metadata_hash != first.metadata_hash || !self.seen.insert(frame.symbol_id) {
            return Ok(None);
        }
        let Some(decoder) = self.decoder.as_mut() else { return Ok(None) };
        if !decoder.add(u64::from(frame.symbol_id - 1), &frame.payload).complete() {
            return Ok(None);
        }
        let compressed = decoder.message().unwrap_or_default();
        let content = match first.compression {
            Compression::None => compressed,
            Compression::Deflate => {
                miniz_oxide::inflate::decompress_to_vec_with_limit(&compressed, first.file_size as usize)
                    .map_err(|_| TransferError::Inflate)?
            }
        };
        let digest: [u8; 32] = Sha256::digest(&content).into();
        if digest != first.sha256 {
            return Err(TransferError::DigestMismatch);
        }
        Ok(Some(Received { content, filename: first.filename.clone(), is_text: first.flags & FLAG_TEXT != 0 }))
    }

    /// Recovered and needed source blocks, once a frame was accepted.
    #[must_use]
    pub fn progress(&self) -> Option<lt::Progress> {
        self.decoder.as_ref().map(lt::Decoder::progress)
    }
}
