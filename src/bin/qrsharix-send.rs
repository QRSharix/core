//! `qrsharix-send`: show a file or a text as animated QR codes on a terminal,
//! for the QRSharix web app to receive offline (SEND-003..005).

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use qrsharix_core::qr::{self, Preset};
use qrsharix_core::{DEFAULT_BLOCK_SIZE, Sender};

const USAGE: &str =
    "Usage: qrsharix-send [--text] [--name NAME] [--preset speed|balanced|reliability] [--fps N] [--block-size N] FILE|-

Shows FILE (or standard input) as animated QR codes in QRSharix's frame
protocol v3, for the QRSharix web app to receive offline. Ctrl-C stops.";

struct Options {
    path: String,
    name: Option<String>,
    text: bool,
    preset: Preset,
    fps: u32,
    block_size: usize,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        path: String::new(),
        name: None,
        text: false,
        preset: Preset::Balanced,
        fps: 10,
        block_size: DEFAULT_BLOCK_SIZE,
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = || iter.next().cloned().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--text" => options.text = true,
            "--name" => options.name = Some(value()?),
            "--preset" => {
                options.preset = match value()?.as_str() {
                    "speed" => Preset::HighSpeed,
                    "balanced" => Preset::Balanced,
                    "reliability" => Preset::HighReliability,
                    other => return Err(format!("unknown preset {other}")),
                }
            }
            "--fps" => {
                options.fps = value()?.parse().map_err(|_| "--fps needs a number".to_owned())?;
                if !(2..=30).contains(&options.fps) {
                    return Err("--fps must be between 2 and 30".to_owned());
                }
            }
            "--block-size" => {
                options.block_size = value()?.parse().map_err(|_| "--block-size needs a number".to_owned())?;
            }
            "-h" | "--help" => return Err(String::new()),
            path if options.path.is_empty() => path.clone_into(&mut options.path),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    if options.path.is_empty() { Err("a FILE or - is needed".to_owned()) } else { Ok(options) }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn run(options: &Options) -> Result<(), String> {
    let mut content = Vec::new();
    let name = if options.path == "-" {
        std::io::stdin().read_to_end(&mut content).map_err(|e| format!("standard input: {e}"))?;
        options.name.clone().unwrap_or_default()
    } else {
        content = std::fs::read(&options.path).map_err(|e| format!("{}: {e}", options.path))?;
        options.name.clone().unwrap_or_else(|| {
            Path::new(&options.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        })
    };
    let (columns, rows) = match crossterm::terminal::size() {
        Ok((columns, rows)) if columns > 0 && rows > 0 => (columns, rows),
        _ => (80, 24),
    };
    // Three lines of text above the code.
    let version = qr::version_for_terminal(columns, rows.saturating_sub(3)).min(options.preset.max_version());
    if version < 1 {
        return Err(format!("the terminal ({columns}x{rows}) is too small for a QR code"));
    }
    let sender =
        Sender::with_capacity(&content, &name, options.text, options.preset.capacity_at(version), options.block_size)
            .map_err(|e| e.to_string())?;
    let meta = sender.metadata();
    let period = Duration::from_secs(1) / options.fps;
    let mut out = std::io::stdout().lock();
    write!(out, "\x1b[2J").map_err(|e| e.to_string())?;
    let mut index: u32 = 0;
    loop {
        let started = Instant::now();
        let bytes = sender.frame_bytes(index);
        let matrix =
            qr::render(&bytes, options.preset.ec_level(), version).ok_or("a frame does not fit its QR code")?;
        let mut screen = format!(
            "\x1b[H\x1b[0mQRSharix v3 — {} ({} bytes, {} blocks) — frame {}\x1b[K\r\nSHA-256 {}\x1b[K\r\nCtrl-C to stop\x1b[K\r\n",
            if name.is_empty() { "text" } else { &name },
            meta.file_size,
            sender.source_block_count(),
            index + 1,
            hex(&meta.sha256),
        );
        for line in qr::terminal_lines(&matrix) {
            screen.push_str(&line);
            screen.push_str("\r\n");
        }
        out.write_all(screen.as_bytes()).and_then(|()| out.flush()).map_err(|e| e.to_string())?;
        index = index.wrapping_add(1);
        std::thread::sleep(period.saturating_sub(started.elapsed()));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args).and_then(|options| run(&options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) if message.is_empty() => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("qrsharix-send: {message}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
