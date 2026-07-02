//! Mode B — stream captured system audio over ws://127.0.0.1:PORT.
//!
//! The CoreAudio tap produces 48 kHz mono f32. We resample to 16 kHz mono
//! s16le (what Azure / Whisper want) and broadcast raw little-endian PCM as
//! binary WebSocket frames. The Echo plugin connects as a client and feeds the
//! frames into its Azure push-stream.

use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use ringbuf::traits::Consumer;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message;

pub const TARGET_RATE: u32 = 16_000;

pub fn run_server(port: u16) -> Result<()> {
    let tap = crate::speaker::SystemTap::new()?;
    let src_rate = tap.sample_rate();
    let (capture, mut consumer) = tap.start()?;
    let _capture = capture; // keep the tap alive for the program's lifetime

    let ratio = (src_rate / TARGET_RATE).max(1) as usize; // 48k -> 16k = 3
    eprintln!(
        "echo-capture: streaming system audio {src_rate}->{TARGET_RATE}Hz (mono s16le) on ws://127.0.0.1:{port}"
    );
    eprintln!("echo-capture: waiting for the Echo plugin to connect…  (Ctrl-C to stop)");

    let (tx, _rx0) = broadcast::channel::<Vec<u8>>(128);

    // Drain thread: ring buffer f32@src -> i16@16k bytes -> broadcast.
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0.0f32; 4096];
            let mut acc: Vec<f32> = Vec::with_capacity(8192);
            loop {
                let n = consumer.pop_slice(&mut buf);
                if n == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                }
                acc.extend_from_slice(&buf[..n]);
                let groups = acc.len() / ratio;
                if groups == 0 {
                    continue;
                }
                let mut out = Vec::with_capacity(groups * 2);
                for g in 0..groups {
                    let mut s = 0.0f32;
                    for k in 0..ratio {
                        s += acc[g * ratio + k];
                    }
                    let v = (s / ratio as f32).clamp(-1.0, 1.0) * i16::MAX as f32;
                    out.extend_from_slice(&(v as i16).to_le_bytes());
                }
                acc.drain(0..groups * ratio);
                let _ = tx.send(out); // dropped if no subscribers — fine
            }
        });
    }

    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
        loop {
            let (stream, addr) = listener.accept().await?;
            let rx = tx.subscribe();
            tokio::spawn(handle_client(stream, rx));
            eprintln!("echo-capture: client connected ({addr})");
        }
        #[allow(unreachable_code)]
        Ok::<(), anyhow::Error>(())
    })
}

async fn handle_client(stream: tokio::net::TcpStream, mut rx: broadcast::Receiver<Vec<u8>>) {
    let Ok(ws) = tokio_tungstenite::accept_async(stream).await else {
        return;
    };
    let (mut sink, mut read) = ws.split();
    loop {
        tokio::select! {
            frame = rx.recv() => match frame {
                Ok(bytes) => {
                    if sink.send(Message::Binary(bytes.into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            },
            incoming = read.next() => match incoming {
                Some(Ok(_)) => {}      // ignore client messages
                _ => break,            // closed / error
            },
        }
    }
}
