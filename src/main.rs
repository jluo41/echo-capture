//! EchoCapture — capture macOS system audio to a WAV for the Echo Meeting plugin.
//!
//! Mode A (this file): record system audio → out.wav until Ctrl-C.
//!   cargo run --release -- out.wav
//!
//! Mode B (next): stream PCM over ws://localhost for live transcription in Echo.

#[cfg(target_os = "macos")]
mod speaker;
#[cfg(target_os = "macos")]
mod ws;

#[cfg(target_os = "macos")]
fn main() -> anyhow::Result<()> {
    use ringbuf::traits::Consumer;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let args: Vec<String> = std::env::args().collect();

    // Mode B: `echo-capture --ws [PORT]`  -> stream over ws://127.0.0.1:PORT
    if let Some(i) = args.iter().position(|a| a == "--ws") {
        let port: u16 = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(9123);
        return ws::run_server(port);
    }

    let out_path = std::env::args().nth(1).unwrap_or_else(|| "out.wav".to_string());
    // Optional 2nd arg: auto-stop after N seconds (else run until Ctrl-C).
    let max_secs: Option<u64> = std::env::args().nth(2).and_then(|s| s.parse().ok());

    let tap = speaker::SystemTap::new()?;
    let sr = tap.sample_rate();
    eprintln!("echo-capture: tapping system audio @ {sr} Hz → {out_path}");
    eprintln!("echo-capture: press Ctrl-C to stop and finalize the file.");

    // `capture` MUST stay alive for the whole recording (dropping it stops the tap).
    let (capture, mut consumer) = tap.start()?;

    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: capture.sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&out_path, spec)?;

    let running = Arc::new(AtomicBool::new(true));
    {
        let running = running.clone();
        ctrlc::set_handler(move || running.store(false, Ordering::SeqCst))?;
    }

    let start = std::time::Instant::now();
    let mut buf = [0.0f32; 4096];
    while running.load(Ordering::SeqCst) {
        if let Some(limit) = max_secs {
            if start.elapsed().as_secs() >= limit {
                break;
            }
        }
        let n = consumer.pop_slice(&mut buf);
        if n == 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        for &s in &buf[..n] {
            let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
            writer.write_sample(v)?;
        }
    }

    writer.finalize()?;
    eprintln!("echo-capture: saved {out_path}");
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("echo-capture currently supports macOS only (CoreAudio process tap).");
}
