# EchoCapture

A tiny macOS helper that captures **system audio** (the far end of a Teams/Zoom
call, anything playing through your speakers) using the native **CoreAudio
process tap** (macOS 14.4+) — the one thing the Echo Meeting Obsidian plugin
cannot do from a browser sandbox.

It captures *everything playing*, regardless of which app or output device — **no
BlackHole, no Multi-Output, no routing tricks**. (This is the same mechanism
anarlog uses.)

## Modes

- **Stream** — `echo-capture --ws [PORT]`: serve system audio over
  `ws://127.0.0.1:PORT` (default `9123`) for the Echo Meeting plugin to
  transcribe live.
- **Record** — `echo-capture out.wav [SECONDS]`: write system audio to a WAV
  file until Ctrl-C, or for a fixed number of seconds.

## Requirements

- **macOS 14.4+** (the process-tap API does not exist on earlier versions).
- **Rust** via [rustup](https://rustup.rs); the toolchain version is pinned in
  `rust-toolchain.toml` and installs itself on first build.

## Build

```bash
git clone https://github.com/jluo41/echo-capture.git ~/Desktop/EchoCapture
cd ~/Desktop/EchoCapture
cargo build --release   # first build compiles cidre — a few minutes
./pack.sh               # wraps the binary into a signed EchoCapture.app
```

`pack.sh` produces `EchoCapture.app` with the `Info.plist` and the audio-input
entitlement, ad-hoc signed. Use the binary **inside the app bundle**:

```
EchoCapture.app/Contents/MacOS/echo-capture
```

That is the path the Echo Meeting plugin expects. The bare
`target/release/echo-capture` may be refused the audio tap by macOS.

## Use with Echo Meeting

In Obsidian → **Settings → Echo Meeting**:

- **System audio via EchoCapture** → on
- **Auto-start EchoCapture** → on — the plugin launches the helper when a
  recording starts and kills it on stop, so there is nothing to run by hand
- **EchoCapture path** → blank if you cloned to `~/Desktop/EchoCapture`;
  otherwise the absolute path to the binary inside the app bundle

To run it yourself instead (auto-start off):

```bash
./EchoCapture.app/Contents/MacOS/echo-capture --ws 9123
```

## Test it without the plugin

```bash
./EchoCapture.app/Contents/MacOS/echo-capture ~/Desktop/test.wav 10
# play any audio for 10 seconds → test.wav should contain it
```

## Things to watch

- **Permission.** The first run triggers a macOS **audio-recording** prompt —
  allow it. If you dismissed it, enable it under System Settings → Privacy &
  Security (Screen & System Audio Recording). A silent WAV or a transcript with
  no 🔊 lines usually means the permission is missing.
- **Rebuilding re-signs the app.** After `cargo build` + `./pack.sh`, macOS may
  ask for the permission again.
- **Ad-hoc signature.** The app is signed for local use only. Copying the
  `.app` to another Mac may be blocked by Gatekeeper; build it on that machine.
- **Port in use.** Only one instance can bind a port. If a previous helper is
  still running, the new one exits; `pkill echo-capture` clears it.
- **It captures everything playing**, including music and notification sounds,
  not only the meeting app.
- **Local only.** The server binds `127.0.0.1` and has no authentication; any
  local process can connect and receive the audio.

## Stream format

Raw PCM as binary WebSocket frames: **16 kHz, mono, signed 16-bit
little-endian**. The tap runs at the device rate (typically 48 kHz) and is
downsampled by averaging. There is no handshake; messages from the client are
ignored, and every connected client receives the same stream.

```
EchoCapture (system audio) ──ws://127.0.0.1:9123──▶ Echo plugin ──▶ Azure Speech ──▶ note
                                                       + mic (its own stream)
```

## Layout

- `src/speaker.rs` — the CoreAudio process tap (adapted from anarlog's `audio-actual`).
- `src/main.rs` — argument handling and the WAV recorder.
- `src/ws.rs` — the WebSocket streaming server.
- `macos/` — `Info.plist` and entitlements used by `pack.sh`.
- depends on `cidre` 0.15 (Apple framework bindings), `hound`, `ringbuf`, `tokio-tungstenite`.

## Related

- **[Echo Meeting](https://github.com/jluo41/echo-meeting)** — the Obsidian plugin this helper feeds.

## License
[MIT](LICENSE) © Junjie Luo
