//! QRSharix's LT fountain code (LT-001, LT-002).
//!
//! Every step reproduces QRSharix's `lt-adapter.ts` bit for bit: its 32-bit
//! generator, its robust soliton distribution computed in double precision
//! with the fdlibm logarithm JavaScript engines use, and its block choice.

use std::collections::HashSet;

const TWO_POW_32: f64 = 4_294_967_296.0;

/// QRSharix's seeded 32-bit generator.
struct Prng {
    s0: u32,
    s1: u32,
}

impl Prng {
    fn new(seed: u32) -> Self {
        let s0 = if seed == 0 { 1 } else { seed };
        let s1 = (seed >> 16) ^ 0x6d2b_79f5;
        Self { s0, s1: if s1 == 0 { 1 } else { s1 } }
    }

    fn next(&mut self) -> u32 {
        let mut s1 = self.s0;
        let s0 = self.s1;
        self.s0 = s0;
        s1 ^= s1 << 23;
        s1 ^= s1 >> 17;
        s1 ^= s0;
        s1 ^= s0 >> 26;
        self.s1 = s1;
        self.s0.wrapping_add(self.s1)
    }

    fn next_float(&mut self) -> f64 {
        f64::from(self.next()) / TWO_POW_32
    }
}

/// `baseSeed ^ (symbolId * 2654435761)` as JavaScript computes it: a double
/// product, then `ToInt32` (exact below 2^53, rounded above, as in QRSharix).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn seed_of(symbol: u64) -> u32 {
    let product = symbol as f64 * 2_654_435_761.0;
    product.rem_euclid(TWO_POW_32) as u32
}

/// The robust soliton CDF for `k` blocks (c = 0.1, δ = 0.5).
fn soliton_cdf(k: usize) -> Vec<f64> {
    #[allow(clippy::cast_precision_loss)]
    let kf = k as f64;
    let (c, delta) = (0.1, 0.5);
    let s = c * kf.sqrt() * libm::log(kf / delta);
    let ks = (kf / s).round();
    let mut cdf = Vec::with_capacity(k);
    let mut total = 0.0;
    for d in 1..=k {
        #[allow(clippy::cast_precision_loss)]
        let df = d as f64;
        let rho = if d == 1 { 1.0 / kf } else { 1.0 / (df * (df - 1.0)) };
        let tau = if df <= ks - 1.0 {
            s / (kf * df)
        } else if (df - ks).abs() < f64::EPSILON {
            (s * libm::log(s / delta)) / kf
        } else {
            0.0
        };
        total += rho + tau;
        cdf.push(total);
    }
    for value in &mut cdf {
        *value /= total;
    }
    cdf
}

fn degree(cdf: &[f64], rng: &mut Prng) -> usize {
    let r = rng.next_float();
    cdf.iter().position(|&p| r < p).map_or(1, |d| d + 1)
}

/// The source blocks a symbol combines.
fn select_blocks(symbol: u64, k: usize, cdf: &[f64]) -> Vec<usize> {
    let mut rng = Prng::new(seed_of(symbol));
    let target = degree(cdf, &mut rng).min(k);
    let mut chosen = Vec::with_capacity(target);
    let mut seen = HashSet::with_capacity(target);
    let modulus = u32::try_from(k).unwrap_or(u32::MAX);
    while chosen.len() < target {
        let index = (rng.next() % modulus) as usize;
        if seen.insert(index) {
            chosen.push(index);
        }
    }
    chosen
}

fn xor_into(target: &mut [u8], source: &[u8]) {
    for (t, s) in target.iter_mut().zip(source) {
        *t ^= s;
    }
}

/// LT encoder over one message.
pub struct Encoder {
    blocks: Vec<Vec<u8>>,
    block_size: usize,
    cdf: Vec<f64>,
}

impl Encoder {
    /// Split `data` into zero-padded blocks of `block_size` bytes.
    #[must_use]
    pub fn new(data: &[u8], block_size: usize) -> Self {
        let block_size = block_size.max(1);
        let blocks: Vec<Vec<u8>> = data
            .chunks(block_size)
            .map(|chunk| {
                let mut block = chunk.to_vec();
                block.resize(block_size, 0);
                block
            })
            .collect();
        let cdf = soliton_cdf(blocks.len());
        Self { blocks, block_size, cdf }
    }

    /// The number of source blocks.
    #[must_use]
    pub fn source_block_count(&self) -> usize {
        self.blocks.len()
    }

    /// The symbol of index `symbol` (from 0; the frame's identifier is `symbol + 1`).
    #[must_use]
    pub fn encode(&self, symbol: u64) -> Vec<u8> {
        let mut out = vec![0; self.block_size];
        if self.blocks.is_empty() {
            return out;
        }
        for index in select_blocks(symbol, self.blocks.len(), &self.cdf) {
            xor_into(&mut out, &self.blocks[index]);
        }
        out
    }
}

/// Progress of a decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Source blocks recovered.
    pub recovered: usize,
    /// Source blocks in the message.
    pub needed: usize,
}

impl Progress {
    /// Whether every block is recovered.
    #[must_use]
    pub fn complete(self) -> bool {
        self.recovered == self.needed
    }
}

/// LT decoder by peeling (LT-002).
pub struct Decoder {
    message_len: usize,
    block_size: usize,
    cdf: Vec<f64>,
    decoded: Vec<Option<Vec<u8>>>,
    recovered: usize,
    pending: Vec<(Vec<u8>, HashSet<usize>)>,
}

impl Decoder {
    /// A decoder for a message of `message_len` bytes in blocks of `block_size`.
    #[must_use]
    pub fn new(message_len: usize, block_size: usize) -> Self {
        let block_size = block_size.max(1);
        let k = message_len.div_ceil(block_size);
        Self { message_len, block_size, cdf: soliton_cdf(k), decoded: vec![None; k], recovered: 0, pending: Vec::new() }
    }

    /// The current progress.
    #[must_use]
    pub fn progress(&self) -> Progress {
        Progress { recovered: self.recovered, needed: self.decoded.len() }
    }

    /// Add the symbol of index `symbol` (from 0); a symbol of another size is ignored.
    pub fn add(&mut self, symbol: u64, data: &[u8]) -> Progress {
        let k = self.decoded.len();
        if self.progress().complete() || data.len() != self.block_size || k == 0 {
            return self.progress();
        }
        let mut data = data.to_vec();
        let mut blocks: HashSet<usize> = select_blocks(symbol, k, &self.cdf).into_iter().collect();
        blocks.retain(|&index| match &self.decoded[index] {
            Some(block) => {
                xor_into(&mut data, block);
                false
            }
            None => true,
        });
        match blocks.len() {
            0 => {}
            1 => {
                if let Some(&index) = blocks.iter().next() {
                    self.resolve(index, data);
                }
            }
            _ => self.pending.push((data, blocks)),
        }
        self.progress()
    }

    fn resolve(&mut self, first: usize, data: Vec<u8>) {
        let mut queue = vec![(first, data)];
        while let Some((index, block)) = queue.pop() {
            if self.decoded[index].is_some() {
                continue;
            }
            let mut still = Vec::with_capacity(self.pending.len());
            for (mut symbol, mut blocks) in std::mem::take(&mut self.pending) {
                if blocks.remove(&index) {
                    xor_into(&mut symbol, &block);
                }
                match blocks.len() {
                    0 => {}
                    1 => {
                        if let Some(&next) = blocks.iter().next() {
                            queue.push((next, symbol));
                        }
                    }
                    _ => still.push((symbol, blocks)),
                }
            }
            self.pending = still;
            self.decoded[index] = Some(block);
            self.recovered += 1;
        }
    }

    /// The message, once complete.
    #[must_use]
    pub fn message(&self) -> Option<Vec<u8>> {
        if !self.progress().complete() {
            return None;
        }
        let mut out = Vec::with_capacity(self.message_len);
        for block in self.decoded.iter().flatten() {
            out.extend_from_slice(block);
        }
        out.truncate(self.message_len);
        Some(out)
    }
}
