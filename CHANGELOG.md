# Changelog

## [Unreleased]

### Changed

- The project is QRSharix (owner decision of 2026-12-13): the crate is
  `qrsharix-core`, the sender `qrsharix-send`, the app checkout for the
  compatibility test `QRSHARIX_APP_DIR`.

### Added

- Frame protocol v3 (FRAME-001..003), the LT fountain code with symbols
  identical to QRSharix's (LT-001, LT-002), raw DEFLATE and SHA-256
  (DATA-001..003), QRSharix's block size rule (SEND-001), byte-mode QR
  rendering for the three presets (SEND-002, SEND-006), the receiver library
  with a size limit (RECV-001, SAFE-002), and `qrsharix-send`, a terminal
  sender fitting the code to the terminal (SEND-003..005, SEND-007).
- Compatibility tests: recorded QRSharix LT symbols and frames, and
  QRSharix's TypeScript decoder rebuilding this crate's frames with half of
  them dropped (COMPAT-001, COMPAT-002).
