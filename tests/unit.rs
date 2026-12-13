//! Requirement tests of the library.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_possible_truncation)]

use qrsharix_core::frame::{self, Compression, Frame, FrameError};
use qrsharix_core::qr::{self, Preset};
use qrsharix_core::transfer::{self, block_size};
use qrsharix_core::{Receiver, Sender, TransferError};

fn sample() -> Frame {
    Frame {
        flags: frame::FLAG_TEXT,
        metadata_hash: [1, 2, 3, 4],
        block_size: 5,
        compressed_size: 12,
        compression: Compression::Deflate,
        symbol_id: 7,
        filename: "é.txt".to_owned(),
        file_size: 40,
        sha256: [9; 32],
        payload: vec![1, 2, 3, 4, 5],
    }
}

/// FRAME-001: the layout, field by field.
#[test]
fn frame_layout() {
    let bytes = sample().to_bytes().unwrap();
    assert_eq!(bytes[0], 3);
    assert_eq!(bytes[1], 1);
    assert_eq!(&bytes[2..6], &[1, 2, 3, 4]);
    assert_eq!(&bytes[6..8], &3u16.to_le_bytes(), "ceil(12 / 5)");
    assert_eq!(&bytes[8..10], &5u16.to_le_bytes());
    assert_eq!(&bytes[10..14], &12u32.to_le_bytes());
    assert_eq!(bytes[14], 1);
    assert_eq!(&bytes[15..19], &7u32.to_le_bytes());
    assert_eq!(&bytes[19..23], &40u32.to_le_bytes());
    assert_eq!(&bytes[23..55], &[9; 32]);
    assert_eq!(&bytes[55..57], &6u16.to_le_bytes());
    assert_eq!(&bytes[57..63], "é.txt".as_bytes());
    assert_eq!(&bytes[63..], &[1, 2, 3, 4, 5]);
    assert_eq!(Frame::parse(&bytes).unwrap(), sample());
}

/// FRAME-003: the source block count saturates on the wire only.
#[test]
fn block_count_saturates() {
    let frame = Frame { block_size: 1, compressed_size: 70_000, ..sample() };
    assert_eq!(frame.source_block_count(), 70_000);
    assert_eq!(&frame.to_bytes().unwrap()[6..8], &[0xff, 0xff]);
}

/// FRAME-002, SAFE-001: errors, never a panic, on any prefix or garbage.
#[test]
fn malformed_frames_are_errors() {
    let bytes = sample().to_bytes().unwrap();
    assert_eq!(Frame::parse(&[]), Err(FrameError::TooShort));
    assert_eq!(Frame::parse(&[2; 80]), Err(FrameError::UnknownVersion(2)));
    assert_eq!(Frame::parse(&bytes[..40]), Err(FrameError::TooShort));
    assert_eq!(Frame::parse(&bytes[..60]), Err(FrameError::TruncatedFilename));
    let mut x: u32 = 1;
    for len in 0..300 {
        let garbage: Vec<u8> = (0..len)
            .map(|i| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                if i == 0 { 3 } else { (x >> 24) as u8 }
            })
            .collect();
        let _ = Frame::parse(&garbage);
        let _ = Receiver::new(1 << 16).add(&garbage);
    }
}

/// DATA-001: deflate only when smaller.
#[test]
fn compression_choice() {
    assert_eq!(transfer::compress(&[]).1, Compression::None);
    assert_eq!(transfer::compress(&[0; 1000]).1, Compression::Deflate);
    assert_eq!(transfer::compress(&[0x5a]).1, Compression::None);
}

/// SEND-001: QRSharix's block size rule.
#[test]
fn block_size_rule() {
    // Balanced (666 bytes) leaves 666 - 57 - 4 for the name "a.js".
    assert_eq!(block_size(250, 666, 4, 10_000), 250);
    assert_eq!(block_size(1000, 666, 4, 10_000), 605);
    assert_eq!(block_size(250, 666, 4, 300), 150);
    assert_eq!(block_size(250, 666, 4, 1), 1);
}

/// DATA-002, DATA-003, RECV-001: round trip with drops and repeats, then a
/// tampered transfer refused.
#[test]
fn round_trip_and_digest() {
    let content = b"{\"device\": \"8086:a7a0\", \"result\": \"limited\"}\n".repeat(80);
    let sender = Sender::new(&content, "report.json", false, Preset::Balanced, 100).unwrap();
    assert_eq!(&sender.metadata().metadata_hash, &sender.metadata().sha256[..4]);
    let mut receiver = Receiver::new(1 << 20);
    let mut got = None;
    for i in (0..1000).filter(|i| i % 3 != 0) {
        assert_eq!(receiver.add(&sender.frame_bytes(0)).unwrap(), None, "repeat");
        if let Some(r) = receiver.add(&sender.frame_bytes(i)).unwrap() {
            got = Some(r);
            break;
        }
    }
    assert_eq!(got.unwrap().content, content);

    let mut receiver = Receiver::new(1 << 20);
    let mut result = Ok(None);
    for i in 0..1000 {
        let mut frame = sender.frame(i);
        frame.sha256[0] ^= 1;
        result = receiver.add(&frame.to_bytes().unwrap());
        if !matches!(result, Ok(None)) {
            break;
        }
    }
    assert_eq!(result, Err(TransferError::DigestMismatch));
}

/// SAFE-002: a transfer announcing more than the limit is refused.
#[test]
fn receiver_limit() {
    let sender = Sender::new(&[7; 5000], "", false, Preset::Balanced, 250).unwrap();
    let compressed = sender.metadata().compressed_size;
    assert_eq!(Receiver::new(compressed - 1).add(&sender.frame_bytes(0)), Err(TransferError::OverLimit(compressed)));
}

/// SEND-002: a frame at full capacity fits the preset's largest version, in
/// byte mode, and an independent decoder reads the same bytes back.
#[test]
fn qr_byte_mode_round_trip() {
    for preset in [Preset::HighSpeed, Preset::Balanced, Preset::HighReliability] {
        let mut x: u32 = 7;
        let content: Vec<u8> = (0..50_000)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 24) as u8
            })
            .collect();
        let sender = Sender::new(&content, "x.bin", false, preset, 10_000).unwrap();
        let bytes = sender.frame_bytes(3);
        assert_eq!(bytes.len(), preset.capacity());
        let matrix = qr::render(&bytes, preset.ec_level(), preset.max_version()).unwrap();
        assert_eq!(matrix.width, 17 + 4 * usize::try_from(preset.max_version()).unwrap());
        let scale = 4;
        let side = (matrix.width + 8) * scale;
        let image = image::GrayImage::from_fn(u32::try_from(side).unwrap(), u32::try_from(side).unwrap(), |x, y| {
            let m = |v: u32| isize::try_from(v as usize / scale).unwrap() - 4;
            image::Luma([if matrix.dark(m(x), m(y)) { 0 } else { 255 }])
        });
        let mut prepared = rqrr::PreparedImage::prepare(image);
        let grids = prepared.detect_grids();
        assert_eq!(grids.len(), 1);
        let mut decoded = Vec::new();
        grids[0].decode_to(&mut decoded).unwrap();
        assert_eq!(decoded, bytes, "{preset:?}");
    }
}

/// SEND-004: the terminal drawing has the quiet zone and half the rows.
#[test]
fn terminal_drawing() {
    let matrix = qr::render(b"QRSharix", Preset::Balanced.ec_level(), 1).unwrap();
    let lines = qr::terminal_lines(&matrix);
    assert_eq!(lines.len(), (21 + 8usize).div_ceil(2));
    assert_eq!(lines[0].matches('▀').count(), 29);
    assert_eq!(qr::version_for_terminal(128, 53), 20);
    assert_eq!(qr::version_for_terminal(128, 45), 16);
    assert_eq!(qr::version_for_terminal(80, 22), 4);
}
