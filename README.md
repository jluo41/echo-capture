# EchoCapture

A tiny macOS helper that captures **system audio** (the far end of a Teams/Zoom
call, anything playing through your speakers) using the native **CoreAudio
process tap** (macOS 14.4+) — the one thing the Echo Meeting Obsidian plugin
cannot do from a browser sandbox.

It captures *everything playing*, regardless of which app or output device — **no
BlackHole, no Multi-Output, no routing tricks**. (This is the same mechanism
anarlog uses.)

## Status
- **Mode A (now):** record system audio → a `.wav` file.
- **Mode B (next):** stream PCM over `ws://localhost` so Echo transcribes it live
  and mixes it with your mic.

## Build & run
```bash
cd ~/Desktop/EchoCapture
cargo build --release          # first build downloads + compiles cidre (a few min)
./target/release/echo-capture out.wav
# …play a Teams call / YouTube video, then press Ctrl-C
# → out.wav should contain the SYSTEM audio (the other side of the call)
```

First run will trigger a macOS **audio-recording permission** prompt — allow it.
(If the tap is denied from a terminal binary, we package this as a signed `.app`.)

## How it connects to Echo (the plan)
```
EchoCapture (system audio) ──ws://localhost──▶ Echo plugin
                                                 + mic (getUserMedia)
                                                 → mix → Azure → note
```
Echo already has the dual-source mixing + Azure push-stream; Mode B just makes
EchoCapture the "system source" instead of BlackHole.

## Layout
- `src/speaker.rs` — the CoreAudio process tap (adapted from anarlog's `audio-actual`).
- `src/main.rs` — Mode A recorder (tap → wav).
- depends on `cidre` 0.15 (Apple framework bindings), `hound`, `ringbuf`.

## Related
- **[Echo Meeting](https://github.com/jluo41/echo-meeting)** — the Obsidian plugin this helper feeds.

## License
[MIT](LICENSE) © Junjie Luo
