//! QR rendering in byte mode (SEND-002, SEND-004, SEND-006).

use qrcode::bits::Bits;
use qrcode::{Color, EcLevel, QrCode, Version};

/// QRSharix's encoding presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Preset {
    /// Correction L, up to version 25.
    HighSpeed,
    /// Correction M, up to version 20 (QRSharix's default).
    #[default]
    Balanced,
    /// Correction Q, up to version 15.
    HighReliability,
}

/// Byte-mode capacity per version (ISO 18004 table 7), as QRSharix's table.
const CAPACITY_L: [usize; 41] = [
    0, 17, 32, 53, 78, 106, 134, 154, 192, 230, 271, 321, 367, 425, 458, 520, 586, 644, 718, 792, 858, 929, 1003, 1091,
    1171, 1273, 1367, 1465, 1528, 1628, 1732, 1840, 1952, 2068, 2188, 2303, 2431, 2563, 2699, 2809, 2953,
];
const CAPACITY_M: [usize; 41] = [
    0, 14, 26, 42, 62, 84, 106, 122, 152, 180, 213, 251, 287, 331, 362, 412, 450, 504, 560, 624, 666, 711, 779, 857,
    911, 997, 1059, 1125, 1190, 1264, 1370, 1452, 1538, 1628, 1722, 1809, 1911, 1989, 2099, 2213, 2331,
];
const CAPACITY_Q: [usize; 41] = [
    0, 11, 20, 32, 46, 60, 74, 86, 108, 130, 151, 177, 203, 241, 258, 292, 322, 364, 394, 442, 482, 509, 565, 611, 661,
    715, 751, 805, 868, 908, 982, 1030, 1112, 1168, 1228, 1283, 1351, 1423, 1499, 1579, 1663,
];

impl Preset {
    /// The error correction level.
    #[must_use]
    pub fn ec_level(self) -> EcLevel {
        match self {
            Self::HighSpeed => EcLevel::L,
            Self::Balanced => EcLevel::M,
            Self::HighReliability => EcLevel::Q,
        }
    }

    /// The largest version.
    #[must_use]
    pub fn max_version(self) -> i16 {
        match self {
            Self::HighSpeed => 25,
            Self::Balanced => 20,
            Self::HighReliability => 15,
        }
    }

    /// The byte capacity of a version at this preset's correction.
    #[must_use]
    pub fn capacity_at(self, version: i16) -> usize {
        let table = match self {
            Self::HighSpeed => &CAPACITY_L,
            Self::Balanced => &CAPACITY_M,
            Self::HighReliability => &CAPACITY_Q,
        };
        usize::try_from(version).ok().and_then(|v| table.get(v)).copied().unwrap_or(0)
    }

    /// The byte capacity of the largest version.
    #[must_use]
    pub fn capacity(self) -> usize {
        self.capacity_at(self.max_version())
    }
}

/// A rendered QR code: dark modules, row by row, without quiet zone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Matrix {
    /// Modules per side.
    pub width: usize,
    /// `true` for a dark module.
    pub modules: Vec<bool>,
}

impl Matrix {
    /// Whether the module at (`x`, `y`) is dark; outside is light (quiet zone).
    #[must_use]
    pub fn dark(&self, x: isize, y: isize) -> bool {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else { return false };
        x < self.width && y < self.width && self.modules[y * self.width + x]
    }
}

/// Render `data` in byte mode at the smallest version up to `max_version` that holds it.
#[must_use]
pub fn render(data: &[u8], ec: EcLevel, max_version: i16) -> Option<Matrix> {
    (1..=max_version.clamp(1, 40)).find_map(|v| {
        let version = Version::Normal(v);
        let mut bits = Bits::new(version);
        bits.push_byte_data(data).ok()?;
        bits.push_terminator(ec).ok()?;
        let code = QrCode::with_bits(bits, ec).ok()?;
        let width = code.width();
        let modules = code.to_colors().into_iter().map(|c| c == Color::Dark).collect();
        Some(Matrix { width, modules })
    })
}

/// Lines of text drawing `matrix` with half blocks, black on white whatever
/// the terminal's colours, with a quiet zone of four modules (SEND-004).
#[must_use]
pub fn terminal_lines(matrix: &Matrix) -> Vec<String> {
    const QUIET: isize = 4;
    let side = isize::try_from(matrix.width).unwrap_or(0) + 2 * QUIET;
    let mut lines = Vec::new();
    let mut y = -QUIET;
    while y < side - QUIET {
        let mut line = String::new();
        for x in -QUIET..side - QUIET {
            let top = matrix.dark(x, y);
            let bottom = y + 1 < side - QUIET && matrix.dark(x, y + 1);
            // Foreground paints the top half, background the bottom half.
            line.push_str(if top { "\x1b[30m" } else { "\x1b[97m" });
            line.push_str(if bottom { "\x1b[40m" } else { "\x1b[107m" });
            line.push('▀');
        }
        line.push_str("\x1b[0m");
        lines.push(line);
        y += 2;
    }
    lines
}

/// The largest version whose code, with its quiet zone, fits `columns` by
/// `rows` terminal cells drawn with half blocks.
#[must_use]
pub fn version_for_terminal(columns: u16, rows: u16) -> i16 {
    let side = i32::from(columns).min(2 * i32::from(rows));
    let modules = side - 8;
    i16::try_from(((modules - 17) / 4).clamp(0, 40)).unwrap_or(0)
}
