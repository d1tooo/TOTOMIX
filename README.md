# TOTOMIX

TOTOMIX is a real-time Windows voice mixer written in Rust (`eframe`, `wasapi`, and `rtrb`). It reads your microphone and an optional second input at 48 kHz, applies audio effects and clock-drift compensation, and routes the result to your headphones or a virtual audio cable.

## Main capabilities

- **Audio routing:** Captures a mono microphone feed plus an optional AUX strip, with independent routing and volume controls for headphones and output.
- **Voice processing chain:** Includes input gain, noise gate, 3-band EQ (low, mid, high), compressor, de-esser, warmth, air, pitch shifting, echo, reverb, output gain, and a `-1 dBFS` limiter.
- **Clock drift handling:** Uses a linear resampler capped at a `0.002` correction factor to keep input and output streams aligned around a `20 ms` buffer target.
- **Presets and custom slots:** Offers 9 built-in presets alongside 3 custom slots that you can save and rename.
- **Interface and shortcuts:** Shows live dB meters, a 200-sample voice graph with a gate threshold line, optional UI sound effects, and a global `Ctrl+Shift+M` mute shortcut.

## What you need

- Windows 10 / 11 64-bit.
- Rust and Cargo (if building from source).
- A virtual audio cable such as VB-Cable (optional, for sending audio to another application via `CABLE Input`).

## Building from source

Run these commands in the project directory:

```bash
cargo check
cargo test
cargo build --release
