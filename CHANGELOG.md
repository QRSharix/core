# Changelog

## [Unreleased]

### Added

- Frame protocol v3 (FRAME-001..003), the LT fountain code with symbols
  identical to QRShare's (LT-001, LT-002), raw DEFLATE and SHA-256
  (DATA-001..003), QRShare's block size rule (SEND-001), byte-mode QR
  rendering for the three presets (SEND-002, SEND-006), the receiver library
  with a size limit (RECV-001, SAFE-002), and `qrshare-send`, a terminal
  sender fitting the code to the terminal (SEND-003..005, SEND-007).
- Compatibility tests: recorded QRShare LT symbols and frames, and
  QRShare's TypeScript decoder rebuilding this crate's frames with half of
  them dropped (COMPAT-001, COMPAT-002).
