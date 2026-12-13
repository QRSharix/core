//! QRSharix's frame protocol, version 3 (FRAME-001..003).

use std::fmt;

/// The protocol version this library speaks (COMPAT-003).
pub const PROTOCOL_VERSION: u8 = 3;
/// Flag bit 0: the content is text.
pub const FLAG_TEXT: u8 = 0x01;
/// Flag bit 1: the symbols are Wirehair's (QRSharix's audio transport only).
pub const FLAG_WIREHAIR: u8 = 0x02;
/// Size of the base header.
pub const BASE_HEADER_SIZE: usize = 19;
/// Size of the metadata section without the file name.
pub const METADATA_FIXED_SIZE: usize = 38;

/// How the content was compressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compression {
    /// Sent as is (identifier 0).
    None,
    /// Raw DEFLATE (identifier 1).
    Deflate,
}

impl Compression {
    /// The identifier on the wire.
    #[must_use]
    pub fn id(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Deflate => 1,
        }
    }

    fn from_id(id: u8) -> Result<Self, FrameError> {
        match id {
            0 => Ok(Self::None),
            1 => Ok(Self::Deflate),
            other => Err(FrameError::UnknownCompression(other)),
        }
    }
}

/// One frame: a fountain symbol and the transfer's metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Flag bits ([`FLAG_TEXT`], [`FLAG_WIREHAIR`]).
    pub flags: u8,
    /// The first 4 bytes of the content's SHA-256.
    pub metadata_hash: [u8; 4],
    /// The fountain symbol size.
    pub block_size: u16,
    /// The size of the (possibly) compressed content.
    pub compressed_size: u32,
    /// The compression of the content.
    pub compression: Compression,
    /// The symbol identifier, from 1.
    pub symbol_id: u32,
    /// The file name, possibly empty.
    pub filename: String,
    /// The content's size.
    pub file_size: u32,
    /// The content's SHA-256.
    pub sha256: [u8; 32],
    /// The fountain symbol.
    pub payload: Vec<u8>,
}

/// Why a byte string is not a frame (FRAME-002).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    /// Shorter than the fixed part.
    TooShort,
    /// Another protocol version.
    UnknownVersion(u8),
    /// Truncated within the file name.
    TruncatedFilename,
    /// The file name is not UTF-8.
    InvalidFilename,
    /// An unknown compression identifier.
    UnknownCompression(u8),
    /// The file name does not fit the 16-bit length field.
    FilenameTooLong,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(f, "frame too short"),
            Self::UnknownVersion(v) => write!(f, "unknown protocol version {v}"),
            Self::TruncatedFilename => write!(f, "frame truncated at the file name"),
            Self::InvalidFilename => write!(f, "file name is not UTF-8"),
            Self::UnknownCompression(c) => write!(f, "unknown compression identifier {c}"),
            Self::FilenameTooLong => write!(f, "file name longer than 65535 bytes"),
        }
    }
}

impl std::error::Error for FrameError {}

/// The bytes of a frame other than its symbol, for a file name of this length.
#[must_use]
pub fn overhead(filename_len: usize) -> usize {
    BASE_HEADER_SIZE + METADATA_FIXED_SIZE + filename_len
}

impl Frame {
    /// The exact number of source blocks (FRAME-003).
    #[must_use]
    pub fn source_block_count(&self) -> u32 {
        if self.block_size == 0 { 0 } else { self.compressed_size.div_ceil(u32::from(self.block_size)) }
    }

    /// Serialise the frame (FRAME-001).
    ///
    /// # Errors
    /// When the file name is longer than 65535 bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, FrameError> {
        let name = self.filename.as_bytes();
        let name_len = u16::try_from(name.len()).map_err(|_| FrameError::FilenameTooLong)?;
        let count = u16::try_from(self.source_block_count()).unwrap_or(u16::MAX);
        let mut out = Vec::with_capacity(overhead(name.len()) + self.payload.len());
        out.push(PROTOCOL_VERSION);
        out.push(self.flags);
        out.extend_from_slice(&self.metadata_hash);
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&self.block_size.to_le_bytes());
        out.extend_from_slice(&self.compressed_size.to_le_bytes());
        out.push(self.compression.id());
        out.extend_from_slice(&self.symbol_id.to_le_bytes());
        out.extend_from_slice(&self.file_size.to_le_bytes());
        out.extend_from_slice(&self.sha256);
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Parse a frame (FRAME-001, FRAME-002); never panics.
    ///
    /// # Errors
    /// When the bytes are not a version 3 frame.
    pub fn parse(data: &[u8]) -> Result<Self, FrameError> {
        let version = *data.first().ok_or(FrameError::TooShort)?;
        if version != PROTOCOL_VERSION {
            return Err(FrameError::UnknownVersion(version));
        }
        if data.len() < BASE_HEADER_SIZE + METADATA_FIXED_SIZE {
            return Err(FrameError::TooShort);
        }
        let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        let name_len = usize::from(u16_at(55));
        let name_end = 57 + name_len;
        let name = data.get(57..name_end).ok_or(FrameError::TruncatedFilename)?;
        let mut metadata_hash = [0; 4];
        metadata_hash.copy_from_slice(&data[2..6]);
        let mut sha256 = [0; 32];
        sha256.copy_from_slice(&data[23..55]);
        Ok(Self {
            flags: data[1],
            metadata_hash,
            block_size: u16_at(8),
            compressed_size: u32_at(10),
            compression: Compression::from_id(data[14])?,
            symbol_id: u32_at(15),
            filename: String::from_utf8(name.to_vec()).map_err(|_| FrameError::InvalidFilename)?,
            file_size: u32_at(19),
            sha256,
            payload: data[name_end..].to_vec(),
        })
    }
}
