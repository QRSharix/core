# QRShare core

[QRShare](https://qrsharix.github.io/) ([source](https://github.com/QRSharix/qrsharix.github.io))'s air-gapped transfer by
animated QR codes, in Rust: frame protocol version 3, the LT fountain code
(symbols identical to QRShare's), raw DEFLATE, SHA-256, QR rendering in byte
mode, a receiver library, and `qrshare-send`, a sender for terminals and
consoles. The QRShare web app receives what it sends, offline, on a phone.

Requirements: [QRSharix/specification](https://git.intra.local.sebastien.celles.net/QRSharix/specification) (mirrored to [GitHub](https://github.com/QRSharix/specification)).

```sh
qrshare-send report.json                 # a file
some-command | qrshare-send --text -     # standard input as text
qrshare-send --preset reliability --fps 6 report.json
```

The sender fits the QR code to the terminal (SEND-007): a Linux console at
1024x768 (128x48 cells) shows up to version 16 with the balanced preset.

## Tests

```sh
just test      # unit and recorded-vector tests
just compat    # also QRShare's TypeScript decoder on this crate's frames
```

`just compat` needs a QRShare checkout with its dependencies installed
(`QRSHARE_DIR`, default `~/git/github/s-celles/QRShare`) and `bun`.
`just vectors` regenerates `tests/vectors/qrshare.json` from QRShare.

Licence: BSD-3-Clause, as QRShare.
