//! Compatibility with QRShare's TypeScript implementation (COMPAT-001, COMPAT-002).
//! The vectors were produced by `tests/compat/qrshare.ts vectors` from QRShare.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_possible_truncation)]

use qrshare_core::{Receiver, Sender, lt};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/qrshare.json")).unwrap()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

/// LT-001, COMPAT-002: the same symbols as QRShare's encoder.
#[test]
fn lt_symbols_equal_qrshare() {
    for case in vectors()["lt"].as_array().unwrap() {
        let data = unhex(case["data"].as_str().unwrap());
        let block_size = usize::try_from(case["blockSize"].as_u64().unwrap()).unwrap();
        let encoder = lt::Encoder::new(&data, block_size);
        for pair in case["symbols"].as_array().unwrap() {
            let id = pair[0].as_u64().unwrap();
            assert_eq!(
                hex(&encoder.encode(id)),
                pair[1].as_str().unwrap(),
                "{} bytes, block {block_size}, symbol {id}",
                data.len()
            );
        }
    }
}

/// RECV-001, COMPAT-002: frames made by QRShare, a third dropped, rebuild.
#[test]
fn receiver_rebuilds_qrshare_frames() {
    let v = vectors();
    let content = unhex(v["transfer"]["content"].as_str().unwrap());
    let mut receiver = Receiver::new(1 << 20);
    let mut rebuilt = None;
    for frame in v["transfer"]["frames"].as_array().unwrap() {
        if let Some(r) = receiver.add(&unhex(frame.as_str().unwrap())).unwrap() {
            rebuilt = Some(r);
            break;
        }
    }
    let got = rebuilt.expect("not rebuilt");
    assert_eq!(got.content, content);
    assert_eq!(got.filename, "report.txt");
    assert!(got.is_text);
}

/// The frames `qrshare.ts decode` reads: every other one dropped.
fn rust_frames(content: &[u8]) -> Vec<String> {
    let sender = Sender::new(content, "hardware.json", false, qrshare_core::Preset::Balanced, 250).unwrap();
    let k = u32::try_from(sender.source_block_count()).unwrap();
    (0..k * 4).filter(|i| i % 2 == 0).map(|i| hex(&sender.frame_bytes(i))).collect()
}

/// COMPAT-001: QRShare's TypeScript decoder rebuilds the library's frames.
/// Runs where `QRSHARE_DIR` names a QRShare checkout with its dependencies
/// installed and `bun` is on the PATH; skipped otherwise.
#[test]
fn qrshare_decodes_rust_frames() {
    let Ok(dir) = std::env::var("QRSHARE_DIR") else {
        eprintln!("QRSHARE_DIR unset: skipped");
        return;
    };
    let content: Vec<u8> = (0..20_000u32).map(|i| u8::try_from((i * 7919) % 251).unwrap()).collect();
    let scratch = std::path::Path::new(&dir).join(".qrshare-core-compat");
    std::fs::create_dir_all(&scratch).unwrap();
    let frames = scratch.join("frames.json");
    std::fs::write(&frames, serde_json::to_string(&rust_frames(&content)).unwrap()).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/compat/qrshare.ts"), scratch.join("qrshare.ts")).unwrap();
    let output = std::process::Command::new("bun")
        .current_dir(&dir)
        .args(["run", ".qrshare-core-compat/qrshare.ts", "decode"])
        .arg(&frames)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&scratch).unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let digest = sha2_hex(&content);
    assert_eq!(report["sha256"], digest);
    assert_eq!(report["filename"], "hardware.json");
}

fn sha2_hex(content: &[u8]) -> String {
    use sha2::Digest;
    hex(&sha2::Sha256::digest(content))
}
