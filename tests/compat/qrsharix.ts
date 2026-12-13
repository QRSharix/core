// Run from a QRSharix checkout (bun resolves "@/" there):
//   bun run tests/compat/qrsharix.ts vectors > tests/vectors/qrsharix.json
//   bun run tests/compat/qrsharix.ts decode FRAMES.json
// COMPAT-001, COMPAT-002.
import { LTFountainEncoder, LTFountainDecoder } from "@/codec/lt-adapter";
import { compress, decompress } from "@/compression/compression";
import { parseFrame, serializeFrame, PROTOCOL_VERSION, encodeFlags } from "@/protocol/frame";
import { createHash } from "node:crypto";

const hex = (b: Uint8Array) => Buffer.from(b).toString("hex");
const unhex = (s: string) => new Uint8Array(Buffer.from(s, "hex"));
const sha = (b: Uint8Array) => new Uint8Array(createHash("sha256").update(b).digest());

function pattern(n: number): Uint8Array {
  const out = new Uint8Array(n);
  let x = 12345;
  for (let i = 0; i < n; i++) {
    x = (x * 1103515245 + 12345) >>> 0;
    out[i] = x >>> 24;
  }
  return out;
}

function vectors() {
  const lt = [];
  for (const [n, blockSize] of [[500, 250], [4000, 100], [30000, 250], [7, 3]]) {
    const data = pattern(n);
    const enc = new LTFountainEncoder();
    enc.init(data, blockSize);
    const symbols = [];
    for (const id of [0, 1, 2, 3, 10, 99, 1000, 65536, 3000000, 5000000]) symbols.push([id, hex(enc.encode(id))]);
    lt.push({ data: hex(data), blockSize, symbols });
  }
  // A whole transfer as QRSharix's sender makes it (text, deflated).
  const content = new TextEncoder().encode("Ductilix hardware report\n".repeat(200));
  const c = compress(content);
  const blockSize = 120;
  const enc = new LTFountainEncoder();
  enc.init(c.data, blockSize);
  const digest = sha(content);
  const frames = [];
  for (let id = 0; id < enc.getSourceBlockCount() * 3; id++) {
    if (id % 3 === 1) continue; // dropped frames
    frames.push(hex(serializeFrame({
      version: PROTOCOL_VERSION, flags: encodeFlags({ isText: true }), metadataHash: digest.slice(0, 4),
      sourceBlockCount: enc.getSourceBlockCount(), blockSize, compressedSize: c.data.length,
      compressionId: c.algorithm, symbolId: id + 1, filename: "report.txt", fileSize: content.length,
      sha256: digest, payload: enc.encode(id),
    })));
  }
  console.log(JSON.stringify({ lt, transfer: { content: hex(content), frames } }));
}

async function decode(path: string) {
  const frames: string[] = JSON.parse(await Bun.file(path).text());
  let dec: LTFountainDecoder | null = null;
  let first: any = null;
  for (const f of frames) {
    const r = parseFrame(unhex(f));
    if (r.kind !== "data") throw new Error(`frame refused: ${r.kind}`);
    const frame = r.frame;
    if (!dec) {
      first = frame;
      dec = new LTFountainDecoder();
      dec.init(frame.compressedSize, frame.blockSize);
    }
    if (dec.addSymbol(frame.symbolId - 1, frame.payload).kind === "complete") {
      const content = decompress(dec.recover(), first.compressionId);
      if (hex(sha(content)) !== hex(first.sha256)) throw new Error("SHA-256 mismatch");
      console.log(JSON.stringify({ filename: first.filename, size: content.length, sha256: hex(sha(content)) }));
      return;
    }
  }
  throw new Error("not enough frames");
}

const [mode, arg] = process.argv.slice(2);
if (mode === "vectors") vectors();
else if (mode === "decode") await decode(arg);
else throw new Error("mode: vectors | decode FILE");
